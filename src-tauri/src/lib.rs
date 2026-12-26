#[cfg(not(target_os = "android"))]
mod commands;
#[cfg(not(target_os = "android"))]
mod download;

#[cfg(not(target_os = "android"))]
use std::sync::Arc;
#[cfg(not(target_os = "android"))]
use tokio::sync::Mutex;

#[cfg(target_os = "android")]
mod android;

#[cfg(not(target_os = "android"))]
pub struct AppState {
    pub downloader: Arc<Mutex<download::Downloader>>,
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[cfg(target_os = "android")]
    android::run();
    #[cfg(not(target_os = "android"))]
    tauri::Builder::default()
        .manage(AppState {
            downloader: Arc::new(Mutex::new(download::Downloader::new())),
        })
        .invoke_handler(tauri::generate_handler![
            commands::fetch_formats,
            commands::download_video,
            commands::cancel_download,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
