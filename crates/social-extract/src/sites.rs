use super::*;
use serde_json::Value;

pub fn id(s: &str) -> bool {
    !s.is_empty()
        && s.len() < 160
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b".-_".contains(&c))
        && s != "."
        && s != ".."
}
fn number(s: &str) -> bool {
    !s.is_empty() && s.len() < 30 && s.bytes().all(|c| c.is_ascii_digit())
}
pub fn mastodon_id(url: &Url) -> Option<&str> {
    let mut parts = url.path_segments()?;
    if !parts.next()?.starts_with('@') {
        return None;
    }
    let item = parts.next()?;
    number(item).then_some(item)
}
async fn json(http: &Client, url: Url) -> Result<Value> {
    let body = read(request(http, &url, None).await?, 6 << 20).await?;
    serde_json::from_slice(&body).context("This site did not provide public post details.")
}
fn text<'a>(v: &'a Value, path: &str) -> &'a str {
    v.pointer(path).and_then(Value::as_str).unwrap_or_default()
}
fn arr<'a>(v: &'a Value, path: &str) -> impl Iterator<Item = &'a Value> {
    v.pointer(path)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
}
fn mastodon(url: &Url, data: &Value) -> Post {
    let mut p = Post::new(format!(
        "{} {}",
        text(data, "/account/username"),
        text(data, "/id")
    ));
    for item in arr(data, "/media_attachments") {
        let kind = match text(item, "/type") {
            "image" => Kind::Image,
            "video" | "gifv" => Kind::Video,
            "audio" => Kind::Audio,
            _ => continue,
        };
        p.add(url, text(item, "/url"), kind);
    }
    p
}
fn bluesky(url: &Url, data: &Value) -> Post {
    let mut p = Post::new(format!(
        "{} {}",
        text(data, "/author/handle"),
        url.path_segments()
            .and_then(|mut p| p.next_back())
            .unwrap_or("post")
    ));
    let embed = data.pointer("/embed/media").unwrap_or(&data["embed"]);
    for item in arr(embed, "/images") {
        p.add(url, text(item, "/fullsize"), Kind::Image);
    }
    p.add(url, text(embed, "/playlist"), Kind::Video);
    p
}
fn reddit(url: &Url, item: &Value) -> Post {
    let mut p = Post::new(text(item, "/title"));
    let video = &item["media"]["reddit_video"];
    // The fallback MP4 on Reddit often omits audio. Prefer the full HLS presentation.
    p.add(url, text(video, "/hls_url"), Kind::Video);
    if p.assets.is_empty() && video["is_gif"] == true {
        p.add(url, text(video, "/fallback_url"), Kind::Video);
    }
    for photo in arr(item, "/gallery_data/items") {
        let src = &item["media_metadata"][text(photo, "/media_id")]["s"];
        if let Some(link) = src["mp4"].as_str() {
            p.add(url, link, Kind::Video)
        } else {
            p.add(url, text(src, "/u"), Kind::Image)
        }
    }
    if p.assets.is_empty() && item["post_hint"] == "image" {
        p.add(url, text(item, "/url"), Kind::Image)
    }
    p
}
fn tweet(url: &Url, data: &Value) -> Post {
    let mut p = Post::new(format!(
        "{} {}",
        text(data, "/user/screen_name"),
        text(data, "/id_str")
    ));
    for media in arr(data, "/mediaDetails") {
        if media["type"] == "photo" {
            p.add(url, text(media, "/media_url_https"), Kind::Image)
        } else if let Some(best) = arr(media, "/video_info/variants")
            .filter(|v| v["content_type"] == "video/mp4")
            .max_by_key(|v| v["bitrate"].as_u64())
        {
            p.add(url, text(best, "/url"), Kind::Video)
        }
    }
    p
}
pub async fn public_post(http: &Client, url: &Url) -> Result<Option<Post>> {
    let path: Vec<_> = url
        .path_segments()
        .into_iter()
        .flatten()
        .filter(|p| !p.is_empty())
        .collect();
    let mut post = None;
    match platform(url) {
        "Bluesky" => {
            if let ["profile", handle, "post", key, ..] = path.as_slice()
                && id(key)
            {
                let did = if handle.starts_with("did:plc:") && id(&handle[8..]) {
                    handle.to_string()
                } else {
                    ensure!(id(handle), "Invalid Bluesky handle.");
                    let mut query = Url::parse(
                        "https://public.api.bsky.app/xrpc/com.atproto.identity.resolveHandle",
                    )?;
                    query.query_pairs_mut().append_pair("handle", handle);
                    text(&json(http, query).await?, "/did").to_owned()
                };
                ensure!(!did.is_empty(), "Bluesky handle not found.");
                let mut query =
                    Url::parse("https://public.api.bsky.app/xrpc/app.bsky.feed.getPosts")?;
                query
                    .query_pairs_mut()
                    .append_pair("uris", &format!("at://{did}/app.bsky.feed.post/{key}"));
                post = Some(bluesky(url, &json(http, query).await?["posts"][0]));
            }
        }
        "Mastodon" => {
            if let Some(num) = mastodon_id(url) {
                let data = json(http, url.join(&format!("/api/v1/statuses/{num}"))?).await?;
                post = Some(mastodon(url, &data));
            }
        }
        "Reddit" if host_is(url, "reddit.com") => {
            if let Some(key) = path
                .windows(2)
                .find(|p| matches!(p[0], "comments" | "gallery") && id(p[1]))
                .map(|p| p[1])
            {
                let query = Url::parse(&format!(
                    "https://www.reddit.com/comments/{key}.json?raw_json=1&limit=1"
                ))?;
                if let Ok(data) = json(http, query).await {
                    post = Some(reddit(url, &data[0]["data"]["children"][0]["data"]));
                }
            }
        }
        "X" => {
            if let Some(num) = path
                .windows(2)
                .find(|p| p[0] == "status" && number(p[1]))
                .map(|p| p[1])
            {
                let query = Url::parse(&format!(
                    "https://cdn.syndication.twimg.com/tweet-result?id={num}&lang=en"
                ))?;
                if let Ok(data) = json(http, query).await {
                    post = Some(tweet(url, &data));
                }
            }
        }
        "Dailymotion" => {
            let key = if host_is(url, "dai.ly") {
                path.first().copied()
            } else {
                path.windows(2).find(|s| s[0] == "video").map(|s| s[1])
            };
            if let Some(key) = key.and_then(|s| s.split('_').next()).filter(|s| id(s)) {
                let query = Url::parse(&format!(
                    "https://www.dailymotion.com/player/metadata/video/{key}"
                ))?;
                if let Ok(data) = json(http, query).await {
                    let mut p = Post::new(text(&data, "/title"));
                    if let Some(qualities) = data["qualities"].as_object() {
                        let best = qualities
                            .iter()
                            .flat_map(|(height, items)| {
                                items
                                    .as_array()
                                    .into_iter()
                                    .flatten()
                                    .map(move |item| (height, item))
                            })
                            .filter(|(_, item)| {
                                matches!(
                                    text(item, "/type"),
                                    "video/mp4"
                                        | "application/x-mpegURL"
                                        | "application/vnd.apple.mpegurl"
                                )
                            })
                            .max_by_key(|(height, item)| {
                                (
                                    text(item, "/type") == "video/mp4",
                                    height.parse::<u32>().unwrap_or(0),
                                )
                            });
                        if let Some((_, item)) = best {
                            p.add(url, text(item, "/url"), Kind::Video);
                        }
                    }
                    post = Some(p);
                }
            }
        }
        "Vimeo" => {
            if let Some(num) = path.iter().rev().find(|s| number(s)) {
                let query = Url::parse(&format!("https://player.vimeo.com/video/{num}/config"))?;
                if let Ok(data) = json(http, query).await {
                    let mut p = Post::new(text(&data, "/video/title"));
                    if let Some(file) = arr(&data, "/request/files/progressive")
                        .max_by_key(|v| v["height"].as_u64())
                    {
                        p.add(url, text(file, "/url"), Kind::Video)
                    } else {
                        let stream = &data["request"]["files"]["hls"];
                        p.add(
                            url,
                            text(&stream["cdns"][text(stream, "/default_cdn")], "/url"),
                            Kind::Video,
                        )
                    }
                    post = Some(p);
                }
            }
        }
        "Telegram" => {
            if let [channel, num, ..] = path.as_slice()
                && id(channel)
                && number(num)
            {
                let mut embed = url.clone();
                embed.set_query(Some("embed=1&mode=tme"));
                let body = read(request(http, &embed, None).await?, 3 << 20).await?;
                post = Some(html::parse(&embed, &String::from_utf8_lossy(&body)));
            }
        }
        _ => (),
    }
    Ok(post.filter(|p| !p.assets.is_empty()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn attachments() {
        let base = Url::parse("https://example.org/@name/123").unwrap();
        assert_eq!(mastodon_id(&base), Some("123"));
        let post = mastodon(
            &base,
            &json!({"media_attachments":[{"type":"image","url":"https://cdn.example/a.jpg"},{"type":"audio","url":"/clip.ogg"}]}),
        );
        assert_eq!(post.assets.len(), 2);
        assert_eq!(post.assets[1].kind, Kind::Audio);
        let data = json!({"mediaDetails":[{"video_info":{"variants":[{"content_type":"video/mp4","url":"/small","bitrate":10},{"content_type":"video/mp4","url":"/large","bitrate":100}]}}]});
        assert_eq!(tweet(&base, &data).assets[0].url.path(), "/large");
        let data = json!({"gallery_data":{"items":[{"media_id":"b"},{"media_id":"a"}]},"media_metadata":{"a":{"s":{"u":"/a"}},"b":{"s":{"u":"/b"}}}});
        assert_eq!(reddit(&base, &data).assets[0].url.path(), "/b");
    }
}
