use crate::{Result, VideoInfo, client, formats};
use reqwest::Client;

pub async fn streams(http: &Client, id: &str) -> Result<VideoInfo> {
    let player = client::player_request(http, id).await?;
    formats::parse_video_info(id, &player)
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
        for url in [
            "file:///etc/passwd",
            "https://youtube.com/watch?v=bad",
            "https://example.org/video.mp4",
            "https://youtube.com:password@example.org/watch?v=abcdefghijk",
            "https://www.youtube.com/playlist?list=abcdefghijk",
            "https://example.org/?url=https://youtu.be/abcdefghijk",
        ] {
            assert!(client::extract_video_id(url).is_err(), "{url}");
        }
    }

    #[test]
    fn shared_text_only_queues_unique_youtube_videos() {
        let batch = client::VideoLinks::parse(
            "Watch this https://music.youtube.com/watch?list=x&v=abcdefghijk
             https://youtu.be/abcdefghijk?si=abc https://example.org/file.mp4
             (https://youtube.com/shorts/0123456789A).",
        );
        assert_eq!(
            batch.links,
            [
                "https://youtu.be/abcdefghijk",
                "https://youtu.be/0123456789A"
            ]
        );
        assert!(batch.skipped);
        assert!(
            client::VideoLinks::parse("https://example.org/watch?v=abcdefghijk")
                .links
                .is_empty()
        );
        let many = (0..51)
            .map(|n| format!("https://youtu.be/{n:011}"))
            .collect::<Vec<_>>()
            .join(" ");
        let batch = client::VideoLinks::parse(&many);
        assert_eq!(batch.links.len(), 50);
        assert!(batch.skipped);
    }

    #[test]
    fn selects_available_formats() {
        let mut data = json!({"playabilityStatus":{"status":"OK"}, "videoDetails":{"title":"Test"},
            "streamingData":{"formats":[{"itag":18,"url":"https://example.org/1","height":360},
                {"itag":22,"height":720},{"itag":18,"url":"https://example.org/dup"}],
            "adaptiveFormats":[{"itag":140,"mimeType":"audio/mp4","url":"https://example.org/2","contentLength":"123"},
                {"itag":137,"mimeType":"video/mp4","height":1280,"width":720,"url":"https://example.org/3"}]}});
        let info = formats::parse_video_info("abcdefghijk", &data).unwrap();
        assert_eq!(
            info.formats.iter().map(|f| f.itag).collect::<Vec<_>>(),
            vec![18, 140, 137]
        );
        assert_eq!(info.formats[1].content_length, Some(123));
        assert_eq!(info.formats[2].resolution(), Some(720));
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
