use crate::error::{ExtractError, Result};
use serde_json::{Value, json};
use std::time::Duration;

const INNERTUBE_BASE: &str = "https://www.youtube.com/youtubei/v1/player";

// Use a single anonymous player session for the watch page and its streams.
pub const PLAYER_AGENT: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 15_7_3) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15";
const PLAYER_VERSION: &str = "1.02";

/// Transfers may take minutes, so enforce an idle timeout instead of a total deadline.
pub fn transfer_client() -> Result<reqwest::Client> {
    // Use the bundled trust store on Android without relying on JVM initialization.
    let roots = rustls::RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let tls = rustls::ClientConfig::builder_with_provider(std::sync::Arc::new(
        rustls::crypto::aws_lc_rs::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .map_err(|e| ExtractError::Api(e.to_string()))?
    .with_root_certificates(roots)
    .with_no_client_auth();
    Ok(reqwest::Client::builder()
        .tls_backend_preconfigured(tls)
        .https_only(true)
        .connect_timeout(Duration::from_secs(6))
        .read_timeout(Duration::from_secs(30))
        .build()?)
}

fn visitor_from_page(page: &[u8]) -> Option<String> {
    // A watch page can include several config blocks and JavaScript after the JSON.
    let text = String::from_utf8_lossy(page);
    text.split("ytcfg.set(").skip(1).find_map(|block| {
        let config = serde_json::Deserializer::from_str(block)
            .into_iter::<Value>()
            .next()?
            .ok()?;
        config
            .get("VISITOR_DATA")
            .and_then(Value::as_str)
            .or_else(|| {
                config
                    .pointer("/INNERTUBE_CONTEXT/client/visitorData")?
                    .as_str()
            })
            .filter(|s| !s.is_empty() && s.len() <= 4096)
            .map(str::to_owned)
    })
}

async fn watch_visitor(http: &reqwest::Client, id: &str) -> Result<String> {
    let mut response = http
        .get(format!("https://www.youtube.com/watch?v={id}"))
        .header("User-Agent", PLAYER_AGENT)
        .send()
        .await?
        .error_for_status()?;
    let mut bytes = Vec::new();
    // Bound parsing work even if the watch page arrives in many tiny chunks.
    let mut next_parse = 8192;
    const PAGE_LIMIT: usize = 2 * 1024 * 1024;
    while let Some(chunk) = response.chunk().await? {
        bytes.extend_from_slice(&chunk[..chunk.len().min(PAGE_LIMIT - bytes.len())]);
        if bytes.len() >= next_parse {
            if let Some(visitor) = visitor_from_page(&bytes) {
                return Ok(visitor);
            }
            next_parse = bytes.len() * 2;
        }
        if bytes.len() == PAGE_LIMIT {
            break;
        }
    }
    visitor_from_page(&bytes)
        .ok_or_else(|| ExtractError::Api("YouTube did not provide a public watch session.".into()))
}

pub async fn player_request(http: &reqwest::Client, video_id: &str) -> Result<Value> {
    if !is_valid_id(video_id) {
        return Err(ExtractError::NoVideoId);
    }
    let visitor = watch_visitor(http, video_id).await?;
    let body = json!({
        "context":{"client":{
            "clientName":"VISIONOS", "clientVersion":PLAYER_VERSION,
            "deviceMake":"Apple","deviceModel":"RealityDevice17,1",
            "userAgent":PLAYER_AGENT,"osName":"visionOS","osVersion":"26.5.23O471"
        }},
        "videoId":video_id
    });
    let player: Value = http
        .post(format!("{INNERTUBE_BASE}?prettyPrint=false"))
        .header("Origin", "https://www.youtube.com")
        .header("User-Agent", PLAYER_AGENT)
        .header("X-Goog-Visitor-Id", visitor)
        .header("X-YouTube-Client-Name", "101")
        .header("X-YouTube-Client-Version", PLAYER_VERSION)
        .json(&body)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    if player
        .pointer("/videoDetails/videoId")
        .and_then(Value::as_str)
        .is_some_and(|id| id != video_id)
    {
        return Err(ExtractError::Api(
            "The player returned a different video.".into(),
        ));
    }
    Ok(player)
}

fn youtube_url(input: &str) -> Result<reqwest::Url> {
    let invalid = || ExtractError::InvalidUrl("Use a YouTube video or Shorts link.".into());
    if input.len() > 8192 || input.contains(char::is_whitespace) {
        return Err(invalid());
    }
    let url = if input.contains("://") {
        reqwest::Url::parse(input)
    } else {
        reqwest::Url::parse(&format!("https://{input}"))
    }
    .map_err(|_| invalid())?;
    if !matches!(url.scheme(), "http" | "https")
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
    {
        return Err(invalid());
    }
    if !matches!(
        url.host_str(),
        Some(
            "youtu.be"
                | "www.youtu.be"
                | "youtube.com"
                | "www.youtube.com"
                | "m.youtube.com"
                | "music.youtube.com"
                | "youtube-nocookie.com"
                | "www.youtube-nocookie.com"
        )
    ) {
        return Err(invalid());
    }
    Ok(url)
}

pub fn extract_video_id(input: &str) -> Result<String> {
    let input = input.trim();
    if is_valid_id(input) {
        return Ok(input.to_owned());
    }
    video_id(&youtube_url(input)?)
        .ok_or_else(|| ExtractError::InvalidUrl("Use a YouTube video or Shorts link.".into()))
}

fn video_id(url: &reqwest::Url) -> Option<String> {
    let path = url.path().trim_end_matches('/');
    let id = match url.host_str()? {
        "youtu.be" | "www.youtu.be" => path.strip_prefix('/'),
        _ if path == "/watch" => {
            return url
                .query_pairs()
                .find(|(key, value)| key == "v" && is_valid_id(value))
                .map(|(_, id)| id.into_owned());
        }
        _ => ["/shorts/", "/embed/", "/live/", "/v/"]
            .into_iter()
            .find_map(|prefix| path.strip_prefix(prefix)),
    };
    id.filter(|id| is_valid_id(id)).map(str::to_owned)
}

pub fn canonical_link(input: &str) -> Result<String> {
    extract_video_id(input).map(|id| format!("https://youtu.be/{id}"))
}

#[derive(Default)]
pub struct VideoLinks {
    pub links: Vec<String>,
    pub playlist: Option<String>,
    pub explicit_playlist: bool,
    /// Video paired with the list parameter on shared watch links.
    pub playlist_video: Option<String>,
    pub skipped: bool,
}

impl VideoLinks {
    /// Ignore surrounding share text. A bare ID is only meaningful on its own.
    pub fn parse(text: &str) -> Self {
        let mut result = Self::default();
        let text = text.trim();
        if is_valid_id(text) {
            result.links.push(format!("https://youtu.be/{text}"));
            return result;
        }
        for token in text.split_whitespace() {
            let raw = token.trim_matches([
                '(', ')', '[', ']', '<', '>', '"', '\'', ',', ';', '.', '!', '。',
            ]);
            if !raw.contains('/') {
                continue;
            }
            let Ok(url) = youtube_url(&raw.replace("&amp;", "&")) else {
                result.skipped = true;
                continue;
            };
            let video = video_id(&url);
            let explicit = video.is_none()
                && matches!(
                    url.path().trim_end_matches('/'),
                    "/playlist" | "/embed/videoseries" | "/watch"
                )
                && !matches!(url.host_str(), Some("youtu.be" | "www.youtu.be"));
            if (explicit || video.is_some())
                && let Some((_, id)) = url
                    .query_pairs()
                    .find(|(key, id)| key == "list" && crate::playlist::valid_id(id))
            {
                if result.playlist.as_deref().is_some_and(|prev| prev != id) {
                    result.skipped = true;
                } else {
                    result.playlist_video = result.playlist_video.or_else(|| video.clone());
                    result.playlist = Some(id.into_owned());
                    result.explicit_playlist |= explicit;
                }
                if explicit {
                    continue;
                }
            }
            let Some(id) = video else {
                result.skipped = true;
                continue;
            };
            let link = format!("https://youtu.be/{id}");
            if !result.links.contains(&link) {
                if result.links.len() == 50 {
                    result.skipped = true;
                } else {
                    result.links.push(link);
                }
            }
        }
        result
    }
}

pub(crate) fn is_valid_id(s: &str) -> bool {
    s.len() == 11
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

#[cfg(test)]
mod tests {
    use super::visitor_from_page;

    #[test]
    fn watch_page_config() {
        let page=br#"<script>ytcfg.set({"other":true});ytcfg.set({"INNERTUBE_CONTEXT":{"client":{"visitorData":"public-session"}}});</script>"#;
        assert_eq!(visitor_from_page(page).as_deref(), Some("public-session"));
        assert_eq!(
            visitor_from_page(br#"ytcfg.set({"VISITOR_DATA":"id"});more()"#).as_deref(),
            Some("id")
        );
        assert_eq!(
            visitor_from_page(br#"ytcfg.set({"VISITOR_DATA":"unfinished"#),
            None
        );
    }
}
