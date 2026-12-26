use serde_json::{Value, json};
use tauri::{
    Manager, State,
    plugin::{Builder, PluginHandle},
};

struct Library {
    plugin: PluginHandle<tauri::Wry>,
}

fn media_url(url: &str) -> Result<tauri::Url, String> {
    let input = url.trim();
    let normalized = if input.len() == 11
        && input
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
    {
        format!("https://youtu.be/{input}")
    } else if !input.contains("://") {
        format!("https://{input}")
    } else {
        input.to_owned()
    };
    let url = tauri::Url::parse(&normalized).map_err(|_| "Enter a valid HTTPS link.")?;
    if url.scheme() != "https"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.host_str().is_none_or(|h| !h.contains('.'))
    {
        return Err("Enter a valid HTTPS link.".into());
    }
    Ok(url)
}

#[tauri::command]
async fn quick_save(state: State<'_, Library>, url: String, mode: String) -> Result<Value, String> {
    let url = media_url(&url)?;
    state
        .plugin
        .run_mobile_plugin_async("quickSave", json!({"url":url.as_str(),"mode":mode}))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn fetch_formats(
    state: State<'_, Library>,
    url: String,
    playlist: Option<bool>,
) -> Result<Value, String> {
    let url = media_url(&url)?;
    state
        .plugin
        .run_mobile_plugin_async(
            "inspectMedia",
            json!({"url":url.as_str(),"playlist":playlist.unwrap_or(false)}),
        )
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn download_video(
    state: State<'_, Library>,
    video_id: String,
    itag: u32,
    captions: Option<String>,
    thumbnail: Option<bool>,
    items: Option<Vec<u32>>,
) -> Result<Value, String> {
    state.plugin.run_mobile_plugin_async("enqueue",json!({"id":video_id,"itag":itag,"captions":captions.unwrap_or_default(),"thumbnail":thumbnail.unwrap_or(false),"items":items.unwrap_or_default()})).await.map_err(|e|e.to_string())
}

#[tauri::command]
async fn library(
    state: State<'_, Library>,
    action: String,
    id: Option<i64>,
) -> Result<Value, String> {
    if !matches!(
        action.as_str(),
        "list"
            | "open"
            | "share"
            | "paste"
            | "shared"
            | "cancel"
            | "retry"
            | "pause"
            | "stopLookup"
            | "dismiss"
    ) {
        return Err("Unknown action".into());
    }
    state
        .plugin
        .run_mobile_plugin_async("control", json!({"action":action,"id":id}))
        .await
        .map_err(|e| e.to_string())
}

pub fn run() {
    tauri::Builder::default()
        .plugin(
            Builder::<tauri::Wry>::new("library")
                .setup(|app, api| {
                    app.manage(Library {
                        plugin: api.register_android_plugin("com.ytdl.app", "LibraryPlugin")?,
                    });
                    Ok(())
                })
                .build(),
        )
        .invoke_handler(tauri::generate_handler![
            fetch_formats,
            quick_save,
            download_video,
            library
        ])
        .run(tauri::generate_context!())
        .expect("failed to start Rustube");
}
