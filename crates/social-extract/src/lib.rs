//! Resolve public post URLs on-device. Keep media responses streaming and metadata bounded.
pub mod hls;
mod html;
mod sites;

use anyhow::{Context, Result, bail, ensure};
use reqwest::{Client, Response, Url, header};
use std::time::Duration;

const AGENT: &str = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/133.0.0.0 Safari/537.36";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Video,
    Audio,
    Image,
    Direct,
}

pub struct Asset {
    pub url: Url,
    pub kind: Kind,
    pub response: Option<Response>,
}
pub struct Post {
    pub title: String,
    pub assets: Vec<Asset>,
}

pub fn host_is(url: &Url, domain: &str) -> bool {
    url.host_str()
        .is_some_and(|h| h == domain || h.strip_suffix(domain).is_some_and(|p| p.ends_with('.')))
}
pub fn platform(url: &Url) -> &'static str {
    for (name, domains) in [
        (
            "YouTube",
            &["youtube.com", "youtu.be", "youtube-nocookie.com"][..],
        ),
        ("Instagram", &["instagram.com", "instagr.am"]),
        ("Facebook", &["facebook.com", "fb.watch", "fb.com"]),
        ("Threads", &["threads.net", "threads.com"]),
        ("TikTok", &["tiktok.com"]),
        ("X", &["twitter.com", "x.com"]),
        ("Bluesky", &["bsky.app"]),
        ("Reddit", &["reddit.com", "redd.it"]),
        ("Pinterest", &["pinterest.com", "pin.it"]),
        ("Telegram", &["t.me", "telegram.me"]),
        ("Vimeo", &["vimeo.com"]),
        ("Tumblr", &["tumblr.com"]),
        ("Mastodon", &["mastodon.social"]),
        ("Dailymotion", &["dailymotion.com", "dai.ly"]),
    ] {
        if domains.iter().any(|d| host_is(url, d)) {
            return name;
        }
    }
    if sites::mastodon_id(url).is_some() {
        "Mastodon"
    } else {
        "Web"
    }
}
pub fn validate(url: &Url) -> Result<()> {
    ensure!(
        url.scheme() == "https"
            && url.host_str().is_some()
            && url.username().is_empty()
            && url.password().is_none(),
        "Use a public HTTPS link."
    );
    Ok(())
}
impl Post {
    fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            assets: vec![],
        }
    }
    fn add(&mut self, base: &Url, raw: &str, kind: Kind) {
        let Ok(url) = base.join(&raw.trim().replace("&amp;", "&")) else {
            return;
        };
        if raw.trim().is_empty()
            || validate(&url).is_err()
            || url == *base
            || self.assets.len() >= 50
            || self.assets.iter().any(|a| a.url == url)
        {
            return;
        }
        self.assets.push(Asset {
            url,
            kind,
            response: None,
        });
    }
    fn check(self) -> Result<Self> {
        ensure!(
            !self.assets.is_empty(),
            "No public media found. The post may require sign-in or use an unsupported format."
        );
        Ok(self)
    }
}
pub async fn request(http: &Client, url: &Url, source: Option<&Url>) -> Result<Response> {
    validate(url)?;
    let mut req = http.get(url.clone()).header(header::USER_AGENT, AGENT);
    if let Some(page) = source {
        req = req.header(
            header::REFERER,
            format!("{}/", page.origin().ascii_serialization()),
        );
    }
    let res = req
        .send()
        .await
        .map_err(reqwest::Error::without_url)
        .context("Cannot reach the media server.")?;
    match res.status().as_u16() {
        200 => Ok(res),
        401 | 403 => {
            bail!("This site refused public access. Try a public post or a direct media link.")
        }
        404 | 410 => bail!("This post is unavailable or the link expired."),
        429 => bail!("Too many requests. Try again later."),
        code => bail!("The media server returned HTTP {code}."),
    }
}
pub fn mime(res: &Response) -> &str {
    res.headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
}
pub async fn read(mut res: Response, limit: usize) -> Result<Vec<u8>> {
    let mut data = Vec::new();
    while let Some(chunk) = res.chunk().await.map_err(reqwest::Error::without_url)? {
        ensure!(data.len() + chunk.len() <= limit, "Post data is too large.");
        data.extend_from_slice(&chunk);
    }
    Ok(data)
}
pub async fn resolve(http: &Client, url: &Url) -> Result<Post> {
    validate(url)?;
    tokio::time::timeout(Duration::from_secs(30), resolve_inner(http, url))
        .await
        .context("The site took too long to return the post.")?
}
async fn resolve_inner(http: &Client, url: &Url) -> Result<Post> {
    if let Some(post) = sites::public_post(http, url).await? {
        return post.check();
    }
    let response = request(http, url, None).await?;
    let base = response.url().clone();
    if !matches!(mime(&response), "text/html" | "application/xhtml+xml") {
        let filename = base
            .path_segments()
            .and_then(|mut s| s.next_back())
            .unwrap_or("Media");
        return Ok(Post {
            title: filename.rsplit_once('.').map_or(filename, |s| s.0).into(),
            assets: vec![Asset {
                url: base,
                kind: Kind::Direct,
                response: Some(response),
            }],
        });
    }
    if base != *url
        && let Some(post) = sites::public_post(http, &base).await?
    {
        return post.check();
    }
    let bytes = read(response, 10 << 20).await?;
    let mut post = html::parse(&base, &String::from_utf8_lossy(&bytes));
    if platform(&base) == "Instagram"
        && post.assets.is_empty()
        && let Some(mut parts) = base.path_segments()
        && let (Some(kind @ ("p" | "reel" | "tv")), Some(code)) = (parts.next(), parts.next())
        && sites::id(code)
    {
        let embed = base.join(&format!("/{kind}/{code}/embed/"))?;
        let bytes = read(request(http, &embed, None).await?, 6 << 20).await?;
        post = html::parse(&embed, &String::from_utf8_lossy(&bytes));
    }
    post.check()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    #[ignore = "requires internet"]
    async fn bluesky_photo() {
        let http = youtube_extract::client::transfer_client().unwrap();
        let url = Url::parse("https://bsky.app/profile/bsky.app/post/3n4xmoj7k2c26").unwrap();
        let post = resolve(&http, &url).await.unwrap();
        assert_eq!(post.assets[0].kind, Kind::Image);
        let media = request(&http, &post.assets[0].url, Some(&url))
            .await
            .unwrap();
        assert!(mime(&media).starts_with("image/"));
        let bytes = read(media, 10 << 20).await.unwrap();
        assert!(bytes.len() > 1024);
    }
}
