use crate::error::{ExtractError, Result};
use serde_json::{Value, json};
use std::time::Duration;

const INNERTUBE_BASE: &str = "https://www.youtube.com/youtubei/v1/player";

// Use a single anonymous player session for the watch page and its streams.
pub const PLAYER_AGENT: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 15_7_3) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15";
const PLAYER_VERSION: &str = "1.02";

pub fn default_http_client() -> Result<reqwest::Client> {
    http_builder()?
        .timeout(Duration::from_secs(12))
        .build()
        .map_err(Into::into)
}

/// Transfers may take minutes, so enforce an idle timeout instead of a total deadline.
pub fn transfer_client() -> Result<reqwest::Client> {
    http_builder()?
        .read_timeout(Duration::from_secs(30))
        .build()
        .map_err(Into::into)
}

fn http_builder() -> Result<reqwest::ClientBuilder> {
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
        .connect_timeout(Duration::from_secs(6)))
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

pub fn extract_video_id(input: &str) -> Result<String> {
    let trimmed = input.trim();
    if is_valid_id(trimmed) {
        return Ok(trimmed.to_string());
    }

    let no_scheme = trimmed
        .trim_start_matches("https://")
        .trim_start_matches("http://");

    let (host, rest) = match no_scheme.split_once('/') {
        Some((h, r)) => (h, r),
        None => (no_scheme, ""),
    };

    let host_only = host.split(':').next().unwrap_or(host).to_ascii_lowercase();

    if matches!(host_only.as_str(), "youtu.be" | "www.youtu.be") {
        let id = rest
            .split(|c| c == '?' || c == '/' || c == '#')
            .next()
            .unwrap_or("");
        if is_valid_id(id) {
            return Ok(id.to_string());
        }
    }

    let is_youtube_host = host_only == "youtube.com"
        || host_only.ends_with(".youtube.com")
        || host_only == "youtube-nocookie.com"
        || host_only.ends_with(".youtube-nocookie.com");

    if is_youtube_host {
        if let Some((_, q)) = rest.split_once('?') {
            for pair in q.split('&') {
                if let Some(v) = pair.strip_prefix("v=") {
                    let id = v.split('#').next().unwrap_or(v);
                    if is_valid_id(id) {
                        return Ok(id.to_string());
                    }
                }
            }
        }

        for prefix in ["shorts/", "embed/", "live/", "v/"] {
            if let Some(after) = rest.strip_prefix(prefix) {
                let id = after
                    .split(|c| c == '?' || c == '/' || c == '#')
                    .next()
                    .unwrap_or("");
                if is_valid_id(id) {
                    return Ok(id.to_string());
                }
            }
        }
    }

    Err(ExtractError::InvalidUrl(input.to_string()))
}

fn is_valid_id(s: &str) -> bool {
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
