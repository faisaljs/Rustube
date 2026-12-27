use crate::error::{ExtractError, Result};
use serde_json::{Value, json};
use std::time::Duration;

const INNERTUBE_BASE: &str = "https://www.youtube.com/youtubei/v1/player";

#[derive(Debug, Clone)]
pub struct ClientConfig {
    pub name: &'static str,
    pub version: &'static str,
    pub api_key: &'static str,
    pub user_agent: &'static str,
    pub context: Value,
}

pub fn clients() -> Vec<ClientConfig> {
    vec![
        ClientConfig {
            name: "ANDROID_VR",
            version: "1.60.19",
            api_key: "AIzaSyA8eiZmM1FaDVjRy-df2KTyQ_vz_yYM39w",
            user_agent: "com.google.android.apps.youtube.vr.oculus/1.60.19 (Linux; U; Android 12; GB) gzip",
            context: json!({
                "client": {
                    "clientName": "ANDROID_VR",
                    "clientVersion": "1.60.19",
                    "deviceMake": "Oculus",
                    "deviceModel": "Quest 3",
                    "androidSdkVersion": 32,
                    "osName": "Android",
                    "osVersion": "12",
                    "hl": "en",
                    "gl": "US"
                }
            }),
        },
        ClientConfig {
            name: "IOS",
            version: "19.45.4",
            api_key: "AIzaSyB-63vPrdThhKuerbB2N_l7Kwwcxj6yUAc",
            user_agent: "com.google.ios.youtube/19.45.4 (iPhone16,2; U; CPU iOS 18_1_0 like Mac OS X;)",
            context: json!({
                "client": {
                    "clientName": "IOS",
                    "clientVersion": "19.45.4",
                    "deviceMake": "Apple",
                    "deviceModel": "iPhone16,2",
                    "osName": "iPhone",
                    "osVersion": "18.1.0.22B83",
                    "hl": "en",
                    "gl": "US"
                }
            }),
        },
        ClientConfig {
            name: "TVHTML5_SIMPLY_EMBEDDED_PLAYER",
            version: "2.0",
            api_key: "AIzaSyAO_FJ2SlqU8Q4STEHLGCilw_Y9_11qcW8",
            user_agent: "Mozilla/5.0 (SMART-TV; Linux; Tizen 7.0) AppleWebKit/537.36 (KHTML, like Gecko) SamsungBrowser/5.0 Chrome/106.0.0.0 TV Safari/537.36",
            context: json!({
                "client": {
                    "clientName": "TVHTML5_SIMPLY_EMBEDDED_PLAYER",
                    "clientVersion": "2.0",
                    "hl": "en",
                    "gl": "US"
                },
                "thirdParty": {
                    "embedUrl": "https://www.youtube.com/"
                }
            }),
        },
        ClientConfig {
            name: "WEB",
            version: "2.20241126.01.00",
            api_key: "AIzaSyAO_FJ2SlqU8Q4STEHLGCilw_Y9_11qcW8",
            user_agent: "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36",
            context: json!({
                "client": {
                    "clientName": "WEB",
                    "clientVersion": "2.20241126.01.00",
                    "hl": "en",
                    "gl": "US"
                }
            }),
        },
    ]
}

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

pub async fn player_request(
    http: &reqwest::Client,
    client: &ClientConfig,
    video_id: &str,
) -> Result<Value> {
    let url = format!(
        "{}?key={}&prettyPrint=false",
        INNERTUBE_BASE, client.api_key
    );
    let body = json!({
        "context": client.context,
        "videoId": video_id,
        "contentCheckOk": true,
        "racyCheckOk": true
    });

    let resp = http
        .post(&url)
        .header("User-Agent", client.user_agent)
        .header("X-YouTube-Client-Name", client_name_num(client.name))
        .header("X-YouTube-Client-Version", client.version)
        .header("Content-Type", "application/json")
        .header("Accept", "application/json")
        .header("Origin", "https://www.youtube.com")
        .json(&body)
        .send()
        .await?;

    let status = resp.status();
    let text = resp.text().await?;
    if !status.is_success() {
        return Err(ExtractError::Api(format!(
            "client {} returned {} — body: {}",
            client.name,
            status,
            text.chars().take(200).collect::<String>()
        )));
    }

    let parsed: Value = serde_json::from_str(&text)?;
    Ok(parsed)
}

fn client_name_num(name: &str) -> &'static str {
    match name {
        "WEB" => "1",
        "ANDROID" => "3",
        "IOS" => "5",
        "TVHTML5" => "7",
        "ANDROID_VR" => "28",
        "WEB_EMBEDDED_PLAYER" => "56",
        "TVHTML5_SIMPLY_EMBEDDED_PLAYER" => "85",
        _ => "1",
    }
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
