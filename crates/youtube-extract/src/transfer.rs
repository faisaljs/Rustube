//! Streaming transfers for the HTTPS media URLs returned by the public player.
use crate::{ExtractError, Format, Result, client::PLAYER_AGENT};
use reqwest::{Client, StatusCode, header};
use std::{io::Write, time::Duration};

// Exercise multiple ranges even on the small spoken clip in the live test.
const BLOCK: u64 = if cfg!(test) {
    128 * 1024
} else {
    4 * 1024 * 1024
};

fn body_range(value: &str) -> Option<(u64, u64, u64)> {
    let (range, size) = value.strip_prefix("bytes ")?.split_once('/')?;
    let (start, end) = range.split_once('-')?;
    Some((start.parse().ok()?, end.parse().ok()?, size.parse().ok()?))
}

/// Deliver each byte once. A retry starts exactly after the last successful write.
pub async fn copy_track(
    http: &Client,
    track: &Format,
    mut out: impl Write,
    mut progress: impl FnMut(u64),
) -> Result<u64> {
    let url = track.url.as_deref().ok_or(ExtractError::NoFormats)?;
    let mut total = track.content_length.filter(|&size| size > 0);
    let mut offset = 0u64;
    let mut retries = 0;
    loop {
        let end = total.unwrap_or(u64::MAX).min(offset.saturating_add(BLOCK)) - 1;
        let result = async {
            let mut resp = http
                .get(url)
                .header(header::USER_AGENT, PLAYER_AGENT)
                .header(header::ACCEPT_ENCODING, "identity")
                .header(header::RANGE, format!("bytes={offset}-{end}"))
                .send()
                .await?
                .error_for_status()?;
            let stop = match resp.status() {
                StatusCode::PARTIAL_CONTENT => {
                    let (start, last, size) = resp
                        .headers()
                        .get(header::CONTENT_RANGE)
                        .and_then(|h| h.to_str().ok())
                        .and_then(body_range)
                        .ok_or_else(|| ExtractError::Api("Missing byte range.".into()))?;
                    if start != offset
                        || last < start
                        || last > end
                        || last >= size
                        || total.is_some_and(|n| n != size)
                    {
                        return Err(ExtractError::Api("Inconsistent media range.".into()));
                    }
                    total = Some(size);
                    last + 1
                }
                StatusCode::OK if offset == 0 => {
                    total = total.or_else(|| resp.content_length());
                    total.ok_or_else(|| ExtractError::Api("Unknown stream size.".into()))?
                }
                _ => {
                    return Err(ExtractError::Api(
                        "Server did not honor the media range.".into(),
                    ));
                }
            };
            let mime = resp
                .headers()
                .get(header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .unwrap_or("");
            let expected = if track.has_video { "video/" } else { "audio/" };
            if !mime.starts_with(expected) && !mime.starts_with("application/octet-stream") {
                return Err(ExtractError::Api("Expected a media response.".into()));
            }
            while let Some(chunk) = resp.chunk().await? {
                if chunk.len() as u64 > stop - offset {
                    return Err(ExtractError::Api("Unexpected media length.".into()));
                }
                out.write_all(&chunk)?;
                offset += chunk.len() as u64;
                progress(offset);
            }
            if offset != stop || offset == 0 {
                return Err(ExtractError::Api("Incomplete track.".into()));
            }
            Ok(())
        }
        .await;
        match result {
            Ok(()) if Some(offset) == total => return Ok(offset),
            Ok(()) => retries = 0,
            Err(ExtractError::Http(e))
                if retries < 2
                    && Some(offset) != total
                    && e.status().is_none_or(|s| s.is_server_error()) =>
            {
                retries += 1;
                tokio::time::sleep(Duration::from_millis(250 * retries)).await;
            }
            Err(ExtractError::Http(e)) => return Err(ExtractError::Http(e.without_url())),
            Err(e) => return Err(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::body_range;

    #[test]
    fn parses_only_explicit_byte_ranges() {
        assert_eq!(body_range("bytes 1024-2047/4096"), Some((1024, 2047, 4096)));
        for bad in ["bytes */4096", "bytes 0-3/*", "bytes 0-4/", "items 0-3/4"] {
            assert_eq!(body_range(bad), None);
        }
    }
}
