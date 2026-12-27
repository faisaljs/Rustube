use crate::{ExtractError, Format, Result, VideoInfo, client, formats};
use reqwest::{Client, Url};

pub async fn extract(input: &str) -> Result<VideoInfo> {
    let http = client::default_http_client()?;
    let video_id = match client::extract_video_id(input) {
        Ok(id) => id,
        Err(_) => return direct(&http, input.trim()).await,
    };
    let last = match streams(&http, &video_id).await {
        Ok(info) => return Ok(info),
        Err(err) => err,
    };
    // Public metadata can still be displayed when no downloadable source exists.
    let response = http
        .get(format!("https://www.youtube.com/oembed?url=https%3A%2F%2Fwww.youtube.com%2Fwatch%3Fv%3D{video_id}&format=json"))
        .send()
        .await?;
    if !response.status().is_success() {
        return Err(last);
    }
    let meta: serde_json::Value = response.json().await?;
    Ok(VideoInfo {
        id: video_id,
        title: meta["title"].as_str().ok_or(last)?.into(),
        author: meta["author_name"].as_str().unwrap_or_default().into(),
        thumbnail: meta["thumbnail_url"].as_str().unwrap_or_default().into(),
        duration_seconds: None,
        formats: vec![],
    })
}

/// Only return actual media. The desktop preview can fall back to oEmbed separately.
pub async fn streams(http: &Client, id: &str) -> Result<VideoInfo> {
    let player = client::player_request(http, id).await?;
    let mut info = formats::parse_video_info(id, &player)?;
    sort_formats(&mut info.formats);
    Ok(info)
}

fn sort_formats(formats: &mut [Format]) {
    use std::cmp::Reverse;
    formats.sort_by_key(|f| {
        (
            !(f.has_video && f.has_audio),
            Reverse(f.height.unwrap_or(0)),
            Reverse(f.bitrate.unwrap_or(0)),
            f.itag,
        )
    });
}

fn media_url(input: &str) -> Result<Url> {
    let invalid = || ExtractError::InvalidUrl("Use a YouTube link or an HTTPS media file.".into());
    let url = Url::parse(input).map_err(|_| invalid())?;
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

async fn direct(http: &Client, input: &str) -> Result<VideoInfo> {
    let url = media_url(input)?;
    // Read only response headers. Some media hosts reject HEAD.
    let res = http.get(url.clone()).send().await?.error_for_status()?;
    let mime = res
        .headers()
        .get("content-type")
        .and_then(|h| h.to_str().ok())
        .unwrap_or("")
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    let audio = mime.starts_with("audio/");
    if (!audio && !mime.starts_with("video/")) || mime.contains("mpegurl") {
        return Err(ExtractError::Api(
            "This link does not point to a video or audio file.".into(),
        ));
    }
    let title = url
        .path_segments()
        .and_then(|mut segments| segments.next_back())
        .filter(|s| !s.is_empty())
        .unwrap_or("Media");
    Ok(VideoInfo {
        id: "direct".into(),
        title: title
            .rsplit_once('.')
            .map_or(title, |(stem, _)| stem)
            .replace("%20", " "),
        author: url.host_str().unwrap_or_default().into(),
        duration_seconds: None,
        thumbnail: String::new(),
        formats: vec![Format {
            itag: 0,
            mime_type: mime,
            quality_label: Some("Original".into()),
            width: None,
            height: None,
            fps: None,
            bitrate: None,
            content_length: res.content_length(),
            has_video: !audio,
            has_audio: audio,
            url: Some(url.to_string()),
        }],
    })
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
        let mut info = formats::parse_video_info("abcdefghijk", &data).unwrap();
        sort_formats(&mut info.formats);
        assert_eq!(
            info.formats.iter().map(|f| f.itag).collect::<Vec<_>>(),
            vec![18, 137, 140]
        );
        assert_eq!(info.formats[2].content_length, Some(123));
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
    let info = extract("https://interactive-examples.mdn.mozilla.net/media/cc0-videos/flower.mp4")
        .await
        .unwrap();
    assert_eq!(info.formats[0].mime_type, "video/mp4");
    let res = client::default_http_client()
        .unwrap()
        .get(info.formats[0].url.as_ref().unwrap())
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .bytes()
        .await
        .unwrap();
    assert_eq!(&res[4..8], b"ftyp");
    assert_eq!(info.formats[0].content_length, Some(res.len() as u64));
}
