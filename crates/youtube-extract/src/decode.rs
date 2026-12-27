use crate::{Result, VideoInfo, client, formats};
use reqwest::Client;

pub async fn streams(http: &Client, id: &str) -> Result<VideoInfo> {
    let player = client::player_request(http, id).await?;
    formats::parse_video_info(id, &player)
}

pub fn media_url(input: &str) -> Result<reqwest::Url> {
    let invalid =
        || crate::ExtractError::InvalidUrl("Use a YouTube link or an HTTPS media file.".into());
    let url = reqwest::Url::parse(input).map_err(|_| invalid())?;
    if url.scheme() != "https"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.host_str().is_none_or(|host| {
            ["youtube.com", "youtu.be", "youtube-nocookie.com"]
                .iter()
                .any(|d| host == *d || host.ends_with(&format!(".{d}")))
        })
    {
        return Err(invalid());
    }
    Ok(url)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn links() {
        for url in [
            "https://youtu.be/abcdefghijk?t=2",
            "youtube.com/shorts/abcdefghijk",
            "https://m.youtube.com/watch?v=abcdefghijk&list=x",
            "abcdefghijk",
        ] {
            assert_eq!(client::extract_video_id(url).unwrap(), "abcdefghijk");
        }
        assert!(client::extract_video_id("https://notyoutube.com/watch?v=abcdefghijk").is_err());
        assert!(media_url("file:///etc/passwd").is_err());
        assert!(media_url("https://youtube.com/watch?v=bad").is_err());
        assert!(media_url("https://example.org/video.mp4").is_ok());
    }

    #[test]
    fn selects_available_formats() {
        let mut data = json!({"playabilityStatus":{"status":"OK"}, "videoDetails":{"title":"Test"},
            "streamingData":{"formats":[{"itag":18,"url":"https://example.org/1","height":360},
                {"itag":22,"height":720},{"itag":18,"url":"https://example.org/dup"}],
            "adaptiveFormats":[{"itag":140,"mimeType":"audio/mp4","url":"https://example.org/2","contentLength":"123"},
                {"itag":137,"mimeType":"video/mp4","height":1080,"url":"https://example.org/3"}]}});
        let info = formats::parse_video_info("abcdefghijk", &data).unwrap();
        assert_eq!(
            info.formats.iter().map(|f| f.itag).collect::<Vec<_>>(),
            vec![18, 140, 137]
        );
        assert_eq!(info.formats[1].content_length, Some(123));
        data["playabilityStatus"]["status"] = json!("ERROR");
        assert!(formats::parse_video_info("abcdefghijk", &data).is_err());
    }

    #[tokio::test]
    #[ignore = "requires internet"]
    async fn public_metadata() {
        let http = client::transfer_client().unwrap();
        let info = streams(&http, "jNQXAC9IVRw").await.unwrap();
        assert!(!info.title.is_empty());
        println!("{} ({} formats)", info.title, info.formats.len());
        for kind in ["audio/mp4", "video/mp4"] {
            let track = info
                .formats
                .iter()
                .find(|f| f.mime_type.starts_with(kind))
                .expect("missing MP4 track");
            let mut bytes = Vec::new();
            let count = crate::transfer::copy_track(&http, track, &mut bytes, |_| {})
                .await
                .unwrap();
            assert_eq!(&bytes[4..8], b"ftyp");
            assert_eq!(track.content_length, Some(count));
            println!("{kind} received {count} bytes");
        }
    }
}

#[tokio::test]
#[ignore = "requires internet"]
async fn public_media() {
    let url = media_url("https://interactive-examples.mdn.mozilla.net/media/cc0-videos/flower.mp4")
        .unwrap();
    let res = client::transfer_client()
        .unwrap()
        .get(url)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();
    let len = res.content_length();
    let bytes = res.bytes().await.unwrap();
    assert_eq!(&bytes[4..8], b"ftyp");
    assert_eq!(len, Some(bytes.len() as u64));
}
