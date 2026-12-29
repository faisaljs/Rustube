//! Public playlists. Only read rows belonging to the list, never sidebar suggestions.
use crate::{ExtractError, Result, client::is_valid_id};
use reqwest::{Client, RequestBuilder};
use serde_json::{Value, json};
use std::{collections::HashSet, time::Duration};

const AGENT: &str =
    "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 Chrome/130.0.0.0 Safari/537.36";
const PAGE_LIMIT: usize = 8 * 1024 * 1024;
pub const LIMIT: usize = 500;

pub struct Entry {
    pub link: String,
    pub title: String,
}

#[derive(Default)]
pub struct Playlist {
    pub title: String,
    pub entries: Vec<Entry>,
    pub incomplete: bool,
    pub mix: bool,
}

pub(crate) fn valid_id(id: &str) -> bool {
    (2..=128).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

fn unavailable() -> ExtractError {
    ExtractError::Api(
        "No public videos found. Check that the playlist is available without signing in.".into(),
    )
}

async fn page(request: RequestBuilder) -> Result<Vec<u8>> {
    let mut response = request
        .header("User-Agent", AGENT)
        .timeout(Duration::from_secs(20))
        .send()
        .await?
        .error_for_status()?;
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        if bytes.len() + chunk.len() > PAGE_LIMIT {
            return Err(ExtractError::Api(
                "This playlist page is too large to read.".into(),
            ));
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

fn embedded(html: &str, marker: &str) -> impl Iterator<Item = Value> {
    html.split(marker).skip(1).filter_map(|part| {
        serde_json::Deserializer::from_str(part.trim_start())
            .into_iter::<Value>()
            .next()?
            .ok()
    })
}

fn initial_rows(data: &Value) -> Option<&[Value]> {
    for layout in [
        "twoColumnBrowseResultsRenderer",
        "singleColumnBrowseResultsRenderer",
    ] {
        let Some(tabs) = data["contents"][layout]["tabs"].as_array() else {
            continue;
        };
        for tab in tabs {
            let sections = &tab["tabRenderer"]["content"]["sectionListRenderer"]["contents"];
            for section in sections.as_array().into_iter().flatten() {
                let Some(items) = section["itemSectionRenderer"]["contents"].as_array() else {
                    continue;
                };
                for item in items {
                    if let Some(rows) = item["playlistVideoListRenderer"]["contents"].as_array() {
                        return Some(rows);
                    }
                }
                if items.iter().any(|x| {
                    x.get("lockupViewModel").is_some() || x.get("playlistVideoRenderer").is_some()
                }) {
                    return Some(items);
                }
            }
        }
    }
    None
}

fn next_rows(data: &Value) -> Option<&[Value]> {
    for key in ["onResponseReceivedActions", "onResponseReceivedEndpoints"] {
        for action in data[key].as_array().into_iter().flatten() {
            if let Some(rows) =
                action["appendContinuationItemsAction"]["continuationItems"].as_array()
            {
                return Some(rows);
            }
        }
    }
    data.pointer("/continuationContents/playlistVideoListContinuation/contents")?
        .as_array()
        .map(Vec::as_slice)
}

fn item<'a>(row: &'a Value, list: &str) -> Option<(&'a str, &'a str)> {
    if let Some(old) = row
        .get("playlistVideoRenderer")
        .or_else(|| row.get("playlistPanelVideoRenderer"))
        .or_else(|| {
            row.pointer(
                "/playlistPanelVideoWrapperRenderer/primaryRenderer/playlistPanelVideoRenderer",
            )
        })
    {
        if old
            .pointer("/navigationEndpoint/watchEndpoint/playlistId")
            .and_then(Value::as_str)
            .is_some_and(|id| id != list)
        {
            return None;
        }
        if old["isPlayable"] == false {
            return None;
        }
        let title = old
            .pointer("/title/runs/0/text")
            .or_else(|| old.pointer("/title/simpleText"))?;
        return Some((old["videoId"].as_str()?, title.as_str()?));
    }
    let model = row.get("lockupViewModel")?;
    let endpoint =
        model.pointer("/rendererContext/commandContext/onTap/innertubeCommand/watchEndpoint")?;
    if endpoint["playlistId"].as_str() != Some(list) {
        return None;
    }
    let title = model
        .pointer("/metadata/lockupMetadataViewModel/title/content")?
        .as_str()?;
    Some((endpoint["videoId"].as_str()?, title))
}

impl Playlist {
    fn append(&mut self, rows: &[Value], list: &str, seen: &mut HashSet<String>) -> Option<String> {
        let mut token = None;
        for row in rows {
            if let Some(next) = row.pointer("/continuationItemRenderer/continuationEndpoint/continuationCommand/token")
                .or_else(||row.pointer("/continuationItemViewModel/continuationCommand/innertubeCommand/continuationCommand/token"))
                .and_then(Value::as_str).filter(|s| !s.is_empty() && s.len() <= 16384)
            {
                token = Some(next.to_owned());
                continue;
            }
            let Some((id, title)) = item(row, list) else {
                continue;
            };
            if !is_valid_id(id) || !seen.insert(id.to_owned()) {
                continue;
            }
            if self.entries.len() == LIMIT {
                self.incomplete = true;
                break;
            }
            self.entries.push(Entry {
                link: format!("https://youtu.be/{id}"),
                title: title.chars().take(256).collect(),
            });
        }
        token
    }
}

fn initial_data(html: &str) -> Option<Value> {
    [
        "var ytInitialData = ",
        "window[\"ytInitialData\"] = ",
        "ytInitialData=",
    ]
    .into_iter()
    .find_map(|marker| embedded(html, marker).next())
}

pub fn is_mix(id: &str) -> bool {
    id.starts_with("RD")
}

// A Mix is an infinite, personalized queue. Take only the current public
// panel, never the unrelated recommendations in secondaryResults.
fn mix_panel(data: &Value, list: &str) -> Option<Playlist> {
    let panel = data
        .pointer("/contents/twoColumnWatchNextResults/playlist/playlist")
        .or_else(|| data.pointer("/contents/singleColumnWatchNextResults/playlist/playlist"))?;
    if panel["playlistId"].as_str()? != list {
        return None;
    }
    let mut result = Playlist {
        title: panel["title"]
            .as_str()
            .unwrap_or("YouTube Mix")
            .chars()
            .take(256)
            .collect(),
        mix: true,
        ..Default::default()
    };
    result.append(panel["contents"].as_array()?, list, &mut HashSet::new());
    (!result.entries.is_empty()).then_some(result)
}

fn mix_seed<'a>(list: &'a str, video: Option<&'a str>) -> Option<&'a str> {
    video.filter(|v| is_valid_id(v)).or_else(|| {
        ["RD", "RDMM", "RDAMVM"]
            .iter()
            .find_map(|prefix| list.strip_prefix(prefix).filter(|v| is_valid_id(v)))
    })
}

pub async fn load(http: &Client, list: &str) -> Result<Playlist> {
    load_with_video(http, list, None).await
}

pub async fn load_with_video(http: &Client, list: &str, video: Option<&str>) -> Result<Playlist> {
    if !valid_id(list) {
        return Err(unavailable());
    }
    let mut seen = HashSet::new();
    let (mut result, mut token, context) = {
        let request = if is_mix(list)
            && let Some(seed) = mix_seed(list, video)
        {
            http.get(format!(
                "https://www.youtube.com/watch?v={seed}&list={list}&start_radio=1&hl=en"
            ))
        } else {
            http.get(format!(
                "https://www.youtube.com/playlist?list={list}&hl=en"
            ))
        };
        let bytes = page(request).await?;
        let html = String::from_utf8_lossy(&bytes);
        let data = initial_data(&html).ok_or_else(unavailable)?;
        if is_mix(list) {
            if let Some(result) = mix_panel(&data, list) {
                return Ok(result);
            }
            if initial_rows(&data).is_none() {
                return Err(ExtractError::Api("YouTube didn’t return a public Mix. Try sharing a video while playing the Mix.".into()));
            }
        }
        let title = data
            .pointer("/metadata/playlistMetadataRenderer/title")
            .and_then(Value::as_str)
            .unwrap_or("YouTube playlist")
            .chars()
            .take(256)
            .collect();
        let mut result = Playlist {
            title,
            mix: is_mix(list),
            ..Default::default()
        };
        let rows = initial_rows(&data).ok_or_else(unavailable)?;
        let token = result.append(rows, list, &mut seen);
        let context = embedded(&html, "ytcfg.set(").find_map(|config| {
            let client = config.pointer("/INNERTUBE_CONTEXT/client")?;
            let version = client["clientVersion"].as_str()?;
            Some(json!({"client":{"clientName":"WEB","clientVersion":version,
                "hl":"en","visitorData":client["visitorData"]}}))
        });
        (result, token, context)
    };
    let mut requested = HashSet::new();
    while let Some(next) = token {
        // Keep the usable part when a later page times out or repeats.
        result.incomplete = true;
        let Some(context) = &context else { break };
        if result.entries.len() >= LIMIT || requested.len() >= 10 || !requested.insert(next.clone())
        {
            break;
        }
        let request = http
            .post("https://www.youtube.com/youtubei/v1/browse?prettyPrint=false")
            .header("Origin", "https://www.youtube.com")
            .header("X-YouTube-Client-Name", "1")
            .header(
                "X-YouTube-Client-Version",
                context["client"]["clientVersion"]
                    .as_str()
                    .unwrap_or_default(),
            )
            .json(&json!({"context":context,"continuation":next}));
        let Ok(bytes) = page(request).await else {
            break;
        };
        let Ok(data) = serde_json::from_slice::<Value>(&bytes) else {
            break;
        };
        let Some(rows) = next_rows(&data) else { break };
        result.incomplete = false;
        token = result.append(rows, list, &mut seen);
    }
    if result.entries.is_empty() {
        return Err(unavailable());
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::VideoLinks;

    #[test]
    fn mix_share_and_watch_links_have_a_valid_seed() {
        let parsed = VideoLinks::parse(
            "https://youtube.com/playlist?list=RDabcdefghijk&playnext=1&si=sample",
        );
        let list = parsed.playlist.as_deref().unwrap();
        assert!(parsed.explicit_playlist && is_mix(list) && parsed.links.is_empty());
        assert_eq!(mix_seed(list, None), Some("abcdefghijk"));
        assert_eq!(mix_seed("RDMM", None), None);
        let watch =
            VideoLinks::parse("https://music.youtube.com/watch?v=0123456789A&list=RDabcdefghijk");
        assert!(!watch.explicit_playlist);
        assert_eq!(
            mix_seed(list, watch.playlist_video.as_deref()),
            Some("0123456789A")
        );
        assert!(!is_mix("PLabcdefghijk"));
    }

    #[test]
    fn mix_includes_only_unique_playable_items_from_the_requested_panel() {
        let row = |id: &str| {
            json!({"playlistPanelVideoRenderer":{
                "title":{"simpleText":"Title"},"videoId":id
            }})
        };
        let mut blocked = row("00000000000");
        blocked["playlistPanelVideoRenderer"]["isPlayable"] = json!(false);
        let mut other = row("11111111111");
        other["playlistPanelVideoRenderer"]["navigationEndpoint"] =
            json!({"watchEndpoint":{"playlistId":"unrelated"}});
        let panel = json!({"playlistId":"RDabcdefghijk","contents":[
            row("abcdefghijk"),row("abcdefghijk"),row("bad"),blocked,other,
            {"playlistPanelVideoWrapperRenderer":{"primaryRenderer":row("0123456789A")}}
        ]});
        let data = json!({"contents":{"twoColumnWatchNextResults":{
            "playlist":{"playlist":panel},
            "secondaryResults":{"results":[row("22222222222")]}
        }}});
        assert!(mix_panel(&data, "RDdifferent").is_none());
        let parsed = mix_panel(&data, "RDabcdefghijk").unwrap();
        assert!(parsed.mix);
        assert_eq!(parsed.entries.len(), 2);
        assert_eq!(parsed.entries[0].link, "https://youtu.be/abcdefghijk");
        assert_eq!(parsed.entries[1].link, "https://youtu.be/0123456789A");
    }
}
