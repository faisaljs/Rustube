import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export interface Format {
  itag: number;
  mime_type: string;
  quality_label: string | null;
  width: number | null;
  height: number | null;
  fps: number | null;
  bitrate: number | null;
  content_length: number | null;
  has_video: boolean;
  has_audio: boolean;
  url: string | null;
}

export interface VideoInfo {
  id: string;
  title: string;
  author: string;
  duration_seconds: number | null;
  thumbnail: string;
  formats: Format[];
  items?: string[];
  truncated?: boolean;
}

export interface DownloadRequest {
  videoId: string;
  title: string;
  format: Format;
}

export interface DownloadProgress {
  video_id: string;
  itag: number;
  downloaded: number;
  total: number;
  percent: number;
  speed_bps: number;
}

export async function fetchFormats(url: string, playlist = false): Promise<VideoInfo> {
  return await invoke<VideoInfo>("fetch_formats", { url, playlist });
}

export async function downloadVideo(req: DownloadRequest): Promise<string> {
  return await invoke<string>("download_video", {
    videoId: req.videoId,
    title: req.title,
    format: req.format,
  });
}

export async function onDownloadProgress(
  cb: (p: DownloadProgress) => void
): Promise<UnlistenFn> {
  return await listen<DownloadProgress>("download-progress", (event) => {
    cb(event.payload);
  });
}

export async function cancelDownload(): Promise<void> {
  await invoke("cancel_download");
}
export interface Transfer {
  id: number;
  title: string;
  detail: string;
  bytes: number;
  total: number;
  status: string;
  reason: string;
  managed?: boolean;
  percent?: number;
  speed?: string;
}

export function enqueue(videoId: string, itag: number, captions: string, thumbnail: boolean, items: number[]) {
  return invoke<{id: number}>("download_video", {videoId, itag, captions, thumbnail, items});
}

export function library<T = void>(action: "list" | "paste" | "shared" | "open" | "share" | "cancel" | "stopLookup" | "pause" | "retry" | "dismiss", id?: number) {
  return invoke<T>("library", {action, id});
}

export function quickSave(url: string, mode: "video" | "mp3") {
  return invoke<{id: number}>("quick_save", {url, mode});
}
