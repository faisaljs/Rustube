//! Assemble unencrypted, finite HLS tracks. FFmpeg sees local media only.
use super::*;
use std::{fs::File, io::Write, path::Path};
enum Playlist {
    Master { video: Url, audio: Option<Url> },
    Track(Vec<Url>),
}
fn attr<'a>(mut attrs: &'a str, name: &str) -> Option<&'a str> {
    while let Some((key, rest)) = attrs.split_once('=') {
        let (value, next) = if let Some(quoted) = rest.strip_prefix('"') {
            let (value, tail) = quoted.split_once('"')?;
            (value, tail.trim_start_matches(','))
        } else {
            rest.split_once(',').unwrap_or((rest, ""))
        };
        if key.trim() == name {
            return Some(value);
        }
        attrs = next;
    }
    None
}
fn parse(base: &Url, body: &str) -> Result<Playlist> {
    ensure!(
        body.trim_start().starts_with("#EXTM3U"),
        "Invalid HLS playlist."
    );
    let mut variants = vec![];
    let mut audio = vec![];
    let mut lines = body.lines().map(str::trim).filter(|s| !s.is_empty());
    let mut segments = vec![];
    let mut ended = false;
    while let Some(line) = lines.next() {
        if let Some(info) = line.strip_prefix("#EXT-X-STREAM-INF:") {
            let source = lines
                .next()
                .filter(|s| !s.starts_with('#'))
                .context("Missing video variant.")?;
            variants.push((
                attr(info, "BANDWIDTH")
                    .and_then(|s| s.parse::<u64>().ok())
                    .unwrap_or(0),
                base.join(source)?,
                attr(info, "AUDIO"),
            ));
        } else if let Some(info) = line.strip_prefix("#EXT-X-MEDIA:") {
            if attr(info, "TYPE") == Some("AUDIO")
                && let Some(uri) = attr(info, "URI")
            {
                audio.push((
                    attr(info, "GROUP-ID"),
                    attr(info, "DEFAULT") == Some("YES"),
                    base.join(uri)?,
                ));
            }
        } else if line.starts_with("#EXT-X-KEY:") || line.starts_with("#EXT-X-SESSION-KEY:") {
            ensure!(
                line.ends_with("METHOD=NONE"),
                "Encrypted media is unsupported."
            );
        } else if line.starts_with("#EXT-X-BYTERANGE") || line.starts_with("#EXT-X-DISCONTINUITY") {
            bail!("This HLS layout is unsupported.");
        } else if let Some(info) = line.strip_prefix("#EXT-X-MAP:") {
            ensure!(
                attr(info, "BYTERANGE").is_none() && segments.is_empty(),
                "Unsupported HLS initialization."
            );
            segments.push(base.join(attr(info, "URI").context("Missing HLS initialization.")?)?);
        } else if line == "#EXT-X-ENDLIST" {
            ended = true
        } else if !line.starts_with('#') {
            ensure!(segments.len() < 20000, "Too many media segments.");
            segments.push(base.join(line)?);
        }
    }
    if let Some((_, video, group)) = variants.into_iter().max_by_key(|entry| entry.0) {
        let audio = audio
            .into_iter()
            .filter(|a| group.is_some() && a.0 == group)
            .max_by_key(|a| a.1)
            .map(|a| a.2);
        return Ok(Playlist::Master { video, audio });
    }
    ensure!(
        ended && !segments.is_empty(),
        "Live or incomplete streams are unsupported."
    );
    Ok(Playlist::Track(segments))
}
async fn playlist(res: Response) -> Result<Playlist> {
    let base = res.url().clone();
    let bytes = read(res, 4 << 20).await?;
    parse(&base, std::str::from_utf8(&bytes)?)
}
async fn track(http: &Client, url: &Url, source: &Url) -> Result<Vec<Url>> {
    match playlist(request(http, url, Some(source)).await?).await? {
        Playlist::Track(items) => Ok(items),
        _ => bail!("Nested HLS variants are unsupported."),
    }
}
/// Returns true for a separate audio rendition.
pub async fn download(
    http: &Client,
    res: Response,
    source: &Url,
    dir: &Path,
    mut progress: impl FnMut(usize, usize),
) -> Result<bool> {
    let (video, audio) = match playlist(res).await? {
        Playlist::Track(items) => (items, vec![]),
        Playlist::Master { video, audio } => {
            let picture = track(http, &video, source).await?;
            let sound = if let Some(url) = audio {
                track(http, &url, source).await?
            } else {
                vec![]
            };
            (picture, sound)
        }
    };
    let count = video.len() + audio.len();
    let mut done = 0;
    for (file, items) in [("picture", &video), ("sound", &audio)] {
        if items.is_empty() {
            continue;
        }
        let mut dst = File::create(dir.join(file))?;
        for group in items.chunks(3) {
            let mut tasks = tokio::task::JoinSet::new();
            for (index, url) in group.iter().enumerate() {
                let (http, url, source) = (http.clone(), url.clone(), source.clone());
                tasks.spawn(async move {
                    let res = request(&http, &url, Some(&source)).await?;
                    ensure!(
                        !mime(&res).starts_with("text/"),
                        "The stream returned a web page."
                    );
                    let bytes = read(res, 16 << 20).await?;
                    ensure!(
                        !bytes.is_empty() && !bytes.starts_with(b"#EXTM3U"),
                        "Invalid media segment."
                    );
                    Ok::<_, anyhow::Error>((index, bytes))
                });
            }
            let mut ordered = Vec::new();
            while let Some(task) = tasks.join_next().await {
                ordered.push(task??)
            }
            ordered.sort_by_key(|s| s.0);
            for (_, bytes) in ordered {
                dst.write_all(&bytes)?;
                done += 1;
                progress(done, count);
            }
        }
    }
    Ok(!audio.is_empty())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn selects_renditions() {
        let url = Url::parse("https://example.org/media/index.m3u8").unwrap();
        let master = r#"#EXTM3U
#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID="s",URI="audio.m3u8"
#EXT-X-STREAM-INF:BANDWIDTH=100
low.m3u8
#EXT-X-STREAM-INF:BANDWIDTH=300,CODECS="avc1,mp4a",AUDIO="s"
high.m3u8"#;
        let Playlist::Master { video, audio } = parse(&url, master).unwrap() else {
            panic!()
        };
        assert_eq!(video.path(), "/media/high.m3u8");
        assert_eq!(audio.unwrap().path(), "/media/audio.m3u8");
        assert!(parse(&url, "#EXTM3U\n1.ts").is_err());
        assert!(
            parse(
                &url,
                "#EXTM3U\n#EXT-X-KEY:METHOD=AES-128\n1.ts\n#EXT-X-ENDLIST"
            )
            .is_err()
        );
    }
}
