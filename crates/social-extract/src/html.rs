use super::*;
use scraper::{Html, Selector};
use serde_json::Value;

fn embedded(s: &str, name: &str) -> Option<Value> {
    let (_, after) = s.split_once(&format!("\"{name}\""))?;
    let raw = after.trim_start().strip_prefix(':')?;
    serde_json::Deserializer::from_str(raw)
        .into_iter::<Value>()
        .next()?
        .ok()
}
fn content(post: &mut Post, url: &Url, v: &Value) {
    if let Some(array) = v.as_array() {
        for item in array {
            content(post, url, item)
        }
        return;
    }
    if let Some(graph) = v.get("@graph") {
        content(post, url, graph)
    }
    let kind = match v["@type"].as_str() {
        Some("VideoObject") => Kind::Video,
        Some("AudioObject") => Kind::Audio,
        Some("ImageObject") => Kind::Image,
        _ => {
            for key in ["video", "audio", "associatedMedia", "mainEntity"] {
                if let Some(item) = v.get(key) {
                    content(post, url, item)
                }
            }
            return;
        }
    };
    if let Some(src) = v["contentUrl"].as_str() {
        post.add(url, src, kind)
    }
}
fn instagram(post: &mut Post, url: &Url, v: &Value) {
    if let Some(items) = v["carousel_media"].as_array() {
        for item in items {
            instagram(post, url, item)
        }
        return;
    }
    if let Some(items) = v["edge_sidecar_to_children"]["edges"].as_array() {
        for item in items {
            instagram(post, url, &item["node"])
        }
        return;
    }
    if let Some(src) = v["video_url"]
        .as_str()
        .or_else(|| v.pointer("/video_versions/0/url")?.as_str())
    {
        post.add(url, src, Kind::Video)
    } else if v["is_video"] != true
        && v["media_type"] != 2
        && let Some(src) = v["display_url"]
            .as_str()
            .or_else(|| v.pointer("/image_versions2/candidates/0/url")?.as_str())
    {
        post.add(url, src, Kind::Image)
    }
}
fn site_script(post: &mut Post, url: &Url, site: &str, script: &str) {
    match site {
        "Instagram" | "Threads" => {
            for key in ["xdt_shortcode_media", "shortcode_media", "carousel_media"] {
                if let Some(data) = embedded(script, key) {
                    if key == "carousel_media" {
                        if let Some(items) = data.as_array() {
                            for item in items {
                                instagram(post, url, item)
                            }
                        }
                    } else {
                        instagram(post, url, &data)
                    }
                    if !post.assets.is_empty() {
                        return;
                    }
                }
            }
            if let Some(variants) = embedded(script, "video_versions")
                && let Some(src) = variants.pointer("/0/url").and_then(Value::as_str)
            {
                post.add(url, src, Kind::Video);
            }
        }
        "TikTok" => {
            if let Ok(data) = serde_json::from_str::<Value>(script)
                && let Some(item) =
                    data.pointer("/__DEFAULT_SCOPE__/webapp.video-detail/itemInfo/itemStruct")
            {
                if let Some(images) = item.pointer("/imagePost/images").and_then(Value::as_array) {
                    for image in images {
                        if let Some(src) =
                            image.pointer("/imageURL/urlList/0").and_then(Value::as_str)
                        {
                            post.add(url, src, Kind::Image)
                        }
                    }
                } else if let Some(src) = item.pointer("/video/playAddr").and_then(Value::as_str) {
                    post.add(url, src, Kind::Video)
                }
            }
        }
        "Facebook" => {
            for key in [
                "browser_native_hd_url",
                "browser_native_sd_url",
                "playable_url_quality_hd",
                "playable_url",
            ] {
                if let Some(Value::String(src)) = embedded(script, key) {
                    post.add(url, &src, Kind::Video);
                    break;
                }
            }
        }
        _ => (),
    }
}
pub fn parse(url: &Url, body: &str) -> Post {
    let site = platform(url);
    let doc = Html::parse_document(body);
    let select = |selector| Selector::parse(selector).unwrap();
    let meta = |name: &str| {
        doc.select(&select("meta[content]")).find_map(|m| {
            if m.attr("property")
                .or_else(|| m.attr("name"))?
                .eq_ignore_ascii_case(name)
            {
                m.attr("content")
            } else {
                None
            }
        })
    };
    let title = meta("og:title")
        .map(str::to_owned)
        .or_else(|| {
            doc.select(&select("title"))
                .next()
                .map(|t| t.text().collect())
        })
        .unwrap_or_else(|| site.into());
    let mut p = Post::new(title);
    if site == "Telegram" {
        let media = select(concat!(
            ".tgme_widget_message_video_player video[src],",
            ".tgme_widget_message_voice_player audio[src],",
            ".tgme_widget_message_photo_wrap[style],",
            ".tgme_widget_message_document_wrap[href]"
        ));
        for el in doc.select(&media) {
            if let Some(src) = el.attr("src") {
                let kind = if el.value().name() == "video" {
                    Kind::Video
                } else {
                    Kind::Audio
                };
                p.add(url, src, kind);
            } else if let Some((_, s)) = el.attr("style").and_then(|s| s.split_once("url("))
                && let Some((src, _)) = s.split_once(')')
            {
                p.add(url, src.trim_matches(['\'', '"']), Kind::Image);
            } else if let Some(src) = el.attr("href")
                && src.starts_with("https://cdn")
            {
                p.add(url, src, Kind::Direct);
            }
        }
        if !p.assets.is_empty() {
            return p;
        }
    }
    if site == "Reddit"
        && let Some(root) = doc.select(&select("shreddit-post")).next()
    {
        if root.attr("post-type") == Some("image")
            && let Some(src) = root.attr("content-href")
        {
            p.add(url, src, Kind::Image);
        }
        for el in root.select(&select("shreddit-gallery img[src]")) {
            if let Some(src) = el.attr("src") {
                p.add(url, src, Kind::Image);
            }
        }
        if let Some(src) = root
            .select(&select("shreddit-player[src]"))
            .find_map(|el| el.attr("src"))
        {
            p.add(url, src, Kind::Video);
        }
        if !p.assets.is_empty() {
            return p;
        }
    }
    for s in doc.select(&select("script")) {
        let Some(data) = s.text().next() else {
            continue;
        };
        if s.attr("type") == Some("application/ld+json") {
            if let Ok(v) = serde_json::from_str(data) {
                content(&mut p, url, &v)
            }
        } else if matches!(site, "TikTok" | "Instagram" | "Facebook" | "Threads") {
            let mut specific = Post::new(&p.title);
            site_script(&mut specific, url, site, data);
            if !specific.assets.is_empty() {
                return specific;
            }
        }
    }
    if p.assets.iter().any(|a| a.kind != Kind::Image) {
        p.assets.retain(|a| a.kind != Kind::Image);
        return p;
    }
    for key in [
        "og:video:secure_url",
        "og:video:url",
        "og:video",
        "twitter:player:stream",
        "og:audio:secure_url",
        "og:audio",
    ] {
        if let Some(src) = meta(key)
            && !src.contains("/embed/")
            && !src.contains("/plugins/video")
        {
            p.add(
                url,
                src,
                if key.contains("audio") {
                    Kind::Audio
                } else {
                    Kind::Video
                },
            );
            if p.assets.iter().any(|a| a.kind != Kind::Image) {
                p.assets.retain(|a| a.kind != Kind::Image);
                return p;
            }
        }
    }
    for el in doc.select(&select("video,audio")) {
        let src = el.attr("src").or_else(|| {
            el.select(&select("source[src]"))
                .find_map(|e| e.attr("src"))
        });
        if let Some(src) = src {
            p.add(
                url,
                src,
                if el.value().name() == "audio" {
                    Kind::Audio
                } else {
                    Kind::Video
                },
            );
            if !p.assets.is_empty() {
                return p;
            }
        }
    }
    // OG images on video pages are usually posters, and on login pages often a logo.
    if p.assets.is_empty()
        && !matches!(
            site,
            "TikTok" | "X" | "Telegram" | "Bluesky" | "Vimeo" | "Dailymotion"
        )
        && !url.path().starts_with("/reel/")
        && !url.path().contains("/videos/")
        && !meta("og:type").unwrap_or_default().starts_with("video")
        && (matches!(
            meta("og:type"),
            Some(
                "article"
                    | "image"
                    | "photo"
                    | "pinterestapp:pin"
                    | "instapp:photo"
                    | "tumblr-feed:photo"
            )
        ) || (site == "Instagram"
            && url.path().starts_with("/p/")
            && meta("og:description").is_some())
            || (site == "Pinterest" && url.path().starts_with("/pin/")))
        && let Some(src) = meta("og:image:secure_url").or_else(|| meta("og:image"))
    {
        p.add(url, src, Kind::Image);
    }
    p
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn public_html() {
        let url = Url::parse("https://example.com/post").unwrap();
        let page = r#"<meta content="a &amp; b" property="og:title"><meta property="og:video" content="/v.mp4?x=1&amp;y=2">"#;
        let post = parse(&url, page);
        assert_eq!(post.title, "a & b");
        assert_eq!(
            post.assets[0].url.as_str(),
            "https://example.com/v.mp4?x=1&y=2"
        );
        assert!(
            parse(&url, r#"<meta property="og:image" content="/logo">"#)
                .assets
                .is_empty()
        );
        assert!(
            parse(&url, r#"<video src="http://example.com/plain"></video>"#)
                .assets
                .is_empty()
        );
        let page = r#"<script type="application/ld+json">{"@type":"VideoObject","contentUrl":"/file.mp4"}</script>"#;
        assert_eq!(parse(&url, page).assets[0].kind, Kind::Video);
    }
    #[test]
    fn social_cards() {
        for (host, body, n) in [
            (
                "instagram.com",
                r#"<script>{"xdt_shortcode_media":{"edge_sidecar_to_children":{"edges":[{"node":{"display_url":"/one"}},{"node":{"video_url":"/two"}}]}}}</script>"#,
                2,
            ),
            (
                "www.tiktok.com",
                r#"<script>{"__DEFAULT_SCOPE__":{"webapp.video-detail":{"itemInfo":{"itemStruct":{"video":{"playAddr":"https://cdn.example/video"}}}}}}</script>"#,
                1,
            ),
            (
                "facebook.com",
                r#"<script>{"browser_native_hd_url":"https:\/\/cdn.example\/v"}</script>"#,
                1,
            ),
            (
                "t.me",
                r#"<a class="tgme_widget_message_photo_wrap" style="background-image:url('https://cdn.example/p')"></a>"#,
                1,
            ),
        ] {
            let url = Url::parse(&format!("https://{host}/post")).unwrap();
            assert_eq!(parse(&url, body).assets.len(), n, "{host}");
        }
    }
}
