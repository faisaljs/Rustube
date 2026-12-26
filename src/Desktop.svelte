<script lang="ts">
  import { onMount } from "svelte";
  import {
    fetchFormats,
    downloadVideo,
    onDownloadProgress,
    type VideoInfo,
    type Format,
    type DownloadProgress,
  } from "./lib/api";

  let url = $state("");
  let loading = $state(false);
  let video = $state<VideoInfo | null>(null);
  let error = $state<string | null>(null);
  let selectedFormat = $state<Format | null>(null);
  let downloading = $state(false);
  let progress = $state<DownloadProgress | null>(null);
  let donePath = $state<string | null>(null);
  let unlisten: (() => void) | null = null;

  onMount(() => {
    let disposed = false;
    void onDownloadProgress((p) => {
      progress = p;
    }).then((off) => { if (disposed) off(); else unlisten = off; });
    return () => {
      disposed = true; unlisten?.();
    };
  });

  async function fetchInfo() {
    error = null;
    video = null;
    selectedFormat = null;
    donePath = null;
    progress = null;
    const trimmed = url.trim();
    if (!trimmed) {
      error = "Paste a YouTube URL";
      return;
    }
    loading = true;
    try {
      const info = await fetchFormats(trimmed);
      video = info;
      const best = info.formats.find((f) => f.has_audio && f.has_video);
      selectedFormat = best ?? info.formats[0] ?? null;
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    } finally {
      loading = false;
    }
  }

  async function startDownload() {
    if (!video || !selectedFormat) return;
    error = null;
    donePath = null;
    progress = null;
    downloading = true;
    try {
      const path = await downloadVideo({
        videoId: video.id,
        title: video.title,
        format: selectedFormat,
      });
      donePath = path;
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    } finally {
      downloading = false;
    }
  }

  function reset() {
    url = "";
    video = null;
    selectedFormat = null;
    error = null;
    progress = null;
    donePath = null;
    downloading = false;
  }

  function formatBytes(n: number | null): string {
    if (n === null || n === undefined) return "—";
    if (n < 1024) return `${n} B`;
    if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)} KB`;
    if (n < 1024 * 1024 * 1024) return `${(n / 1024 / 1024).toFixed(1)} MB`;
    return `${(n / 1024 / 1024 / 1024).toFixed(2)} GB`;
  }

  function formatDuration(sec: number | null): string {
    if (!sec) return "";
    const h = Math.floor(sec / 3600);
    const m = Math.floor((sec % 3600) / 60);
    const s = Math.floor(sec % 60);
    return h > 0
      ? `${h}:${m.toString().padStart(2, "0")}:${s.toString().padStart(2, "0")}`
      : `${m}:${s.toString().padStart(2, "0")}`;
  }

  function speedText(bps: number): string {
    if (bps < 1024) return `${bps.toFixed(0)} B/s`;
    if (bps < 1024 * 1024) return `${(bps / 1024).toFixed(1)} KB/s`;
    return `${(bps / 1024 / 1024).toFixed(2)} MB/s`;
  }

  const muxedFormats = $derived(
    video ? video.formats.filter((f) => f.has_audio && f.has_video) : []
  );
  const videoOnlyFormats = $derived(
    video ? video.formats.filter((f) => f.has_video && !f.has_audio) : []
  );
  const audioOnlyFormats = $derived(
    video ? video.formats.filter((f) => f.has_audio && !f.has_video) : []
  );
</script>

<main>
  <header>
    <h1>ytdl</h1>
    <p class="sub">youtube downloader</p>
  </header>

  <section class="input-row">
    <input
      type="text"
      bind:value={url}
      placeholder="https://youtube.com/watch?v=..."
      onkeydown={(e) => e.key === "Enter" && fetchInfo()}
      disabled={loading || downloading}
    />
    <button onclick={fetchInfo} disabled={loading || downloading}>
      {loading ? "..." : "Fetch"}
    </button>
  </section>

  {#if error}
    <div class="error">{error}</div>
  {/if}

  {#if video}
    <section class="video-card">
      <div class="thumb">
        <img src={video.thumbnail} alt={video.title} />
        {#if video.duration_seconds}
          <span class="duration">{formatDuration(video.duration_seconds)}</span>
        {/if}
      </div>
      <div class="meta">
        <h2>{video.title}</h2>
        <p class="author">{video.author}</p>
      </div>
    </section>

    {#if muxedFormats.length > 0}
      <section class="format-section">
        <h3>Video + Audio</h3>
        <div class="format-list">
          {#each muxedFormats as f (f.itag)}
            <button
              class={["format-row", { selected: selectedFormat?.itag === f.itag }]}
              onclick={() => (selectedFormat = f)}
              disabled={downloading}
            >
              <span class="quality">{f.quality_label ?? `${f.height ?? "?"}p`}</span>
              <span class="codec">{f.mime_type.split(";")[0].split("/")[1]}</span>
              <span class="size">{formatBytes(f.content_length)}</span>
            </button>
          {/each}
        </div>
      </section>
    {/if}

    {#if videoOnlyFormats.length > 0}
      <section class="format-section">
        <h3>Video only (no audio)</h3>
        <div class="format-list">
          {#each videoOnlyFormats as f (f.itag)}
            <button
              class={["format-row", { selected: selectedFormat?.itag === f.itag }]}
              onclick={() => (selectedFormat = f)}
              disabled={downloading}
            >
              <span class="quality">{f.quality_label ?? `${f.height ?? "?"}p`}{f.fps ? ` ${f.fps}fps` : ""}</span>
              <span class="codec">{f.mime_type.split(";")[0].split("/")[1]}</span>
              <span class="size">{formatBytes(f.content_length)}</span>
            </button>
          {/each}
        </div>
      </section>
    {/if}

    {#if audioOnlyFormats.length > 0}
      <section class="format-section">
        <h3>Audio only</h3>
        <div class="format-list">
          {#each audioOnlyFormats as f (f.itag)}
            <button
              class={["format-row", { selected: selectedFormat?.itag === f.itag }]}
              onclick={() => (selectedFormat = f)}
              disabled={downloading}
            >
              <span class="quality">{Math.round((f.bitrate ?? 0) / 1000)}kbps</span>
              <span class="codec">{f.mime_type.split(";")[0].split("/")[1]}</span>
              <span class="size">{formatBytes(f.content_length)}</span>
            </button>
          {/each}
        </div>
      </section>
    {/if}

    {#if selectedFormat}
      <section class="download-section">
        <button class="download-btn" onclick={startDownload} disabled={downloading}>
          {downloading ? "Downloading..." : `Download ${selectedFormat.quality_label ?? selectedFormat.itag}`}
        </button>

        {#if progress}
          <div class="progress-wrap">
            <div class="progress-bar">
              <div
                class="progress-fill"
                style="width: {progress.percent.toFixed(1)}%"
              ></div>
            </div>
            <div class="progress-meta">
              <span>{formatBytes(progress.downloaded)} / {formatBytes(progress.total)}</span>
              <span>{speedText(progress.speed_bps)}</span>
            </div>
          </div>
        {/if}

        {#if donePath}
          <div class="done">
            <p>Saved to:</p>
            <code>{donePath}</code>
          </div>
        {/if}
      </section>
    {/if}

    <button class="reset-btn" onclick={reset} disabled={downloading}>Clear</button>
  {/if}
</main>

<style>
  :global(:root) {
    color-scheme: dark;
    --bg: #0b0b0d;
    --card: #141418;
    --border: #26262e;
    --text: #f0f0f4;
    --muted: #8b8b96;
    --accent: #ff2d2d;
    --accent-hover: #e02020;
    --ok: #2ecc71;
    --err: #ff5555;
  }

  :global(body) {
    margin: 0;
    font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif;
    background: var(--bg);
    color: var(--text);
    -webkit-font-smoothing: antialiased;
    user-select: none;
    -webkit-tap-highlight-color: transparent;
  }

  main {
    padding: 16px;
    padding-top: calc(16px + env(safe-area-inset-top));
    padding-bottom: calc(32px + env(safe-area-inset-bottom));
    max-width: 640px;
    margin: 0 auto;
    min-height: 100vh;
  }

  header {
    margin-bottom: 20px;
  }

  h1 {
    margin: 0;
    font-size: 28px;
    font-weight: 800;
    letter-spacing: -0.02em;
  }

  .sub {
    margin: 2px 0 0;
    color: var(--muted);
    font-size: 13px;
  }

  .input-row {
    display: flex;
    gap: 8px;
    margin-bottom: 16px;
  }

  input[type="text"] {
    flex: 1;
    padding: 14px;
    background: var(--card);
    border: 1px solid var(--border);
    border-radius: 10px;
    color: var(--text);
    font-size: 15px;
    outline: none;
    user-select: text;
    -webkit-user-select: text;
  }

  input[type="text"]:focus {
    border-color: var(--accent);
  }

  button {
    padding: 14px 20px;
    background: var(--accent);
    color: white;
    border: none;
    border-radius: 10px;
    font-size: 15px;
    font-weight: 600;
    cursor: pointer;
    font-family: inherit;
  }

  button:disabled {
    opacity: 0.5;
    cursor: not-allowed;
  }

  button:active:not(:disabled) {
    background: var(--accent-hover);
  }

  .error {
    padding: 12px 14px;
    background: rgba(255, 85, 85, 0.1);
    border: 1px solid var(--err);
    color: var(--err);
    border-radius: 10px;
    margin-bottom: 16px;
    font-size: 14px;
    word-break: break-word;
  }

  .video-card {
    display: flex;
    gap: 12px;
    background: var(--card);
    border: 1px solid var(--border);
    border-radius: 12px;
    padding: 12px;
    margin-bottom: 20px;
  }

  .thumb {
    position: relative;
    flex-shrink: 0;
    width: 128px;
    height: 72px;
    border-radius: 8px;
    overflow: hidden;
    background: #000;
  }

  .thumb img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }

  .duration {
    position: absolute;
    bottom: 4px;
    right: 4px;
    background: rgba(0, 0, 0, 0.85);
    color: white;
    font-size: 11px;
    font-weight: 600;
    padding: 2px 5px;
    border-radius: 3px;
  }

  .meta {
    min-width: 0;
    flex: 1;
  }

  .meta h2 {
    margin: 0 0 4px;
    font-size: 15px;
    font-weight: 600;
    line-height: 1.3;
    overflow: hidden;
    display: -webkit-box;
    line-clamp: 2;
    -webkit-line-clamp: 2;
    -webkit-box-orient: vertical;
  }

  .author {
    margin: 0;
    color: var(--muted);
    font-size: 13px;
  }

  .format-section {
    margin-bottom: 16px;
  }

  .format-section h3 {
    margin: 0 0 8px;
    font-size: 13px;
    font-weight: 600;
    color: var(--muted);
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }

  .format-list {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .format-row {
    display: grid;
    grid-template-columns: 1fr auto auto;
    gap: 10px;
    align-items: center;
    padding: 10px 14px;
    background: var(--card);
    border: 1px solid var(--border);
    border-radius: 8px;
    color: var(--text);
    text-align: left;
    font-weight: 500;
  }

  .format-row.selected {
    border-color: var(--accent);
    background: rgba(255, 45, 45, 0.08);
  }

  .format-row:active:not(:disabled) {
    background: var(--card);
    border-color: var(--accent);
  }

  .quality {
    font-size: 14px;
    font-weight: 600;
  }

  .codec {
    font-size: 12px;
    color: var(--muted);
  }

  .size {
    font-size: 12px;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }

  .download-section {
    margin-top: 20px;
  }

  .download-btn {
    width: 100%;
    padding: 16px;
    font-size: 16px;
  }

  .progress-wrap {
    margin-top: 14px;
  }

  .progress-bar {
    height: 8px;
    background: var(--border);
    border-radius: 4px;
    overflow: hidden;
  }

  .progress-fill {
    height: 100%;
    background: var(--accent);
    transition: width 0.15s ease;
  }

  .progress-meta {
    display: flex;
    justify-content: space-between;
    margin-top: 6px;
    font-size: 12px;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }

  .done {
    margin-top: 14px;
    padding: 12px 14px;
    background: rgba(46, 204, 113, 0.1);
    border: 1px solid var(--ok);
    border-radius: 10px;
    font-size: 13px;
  }

  .done p {
    margin: 0 0 6px;
    color: var(--ok);
    font-weight: 600;
  }

  .done code {
    display: block;
    color: var(--text);
    font-size: 12px;
    word-break: break-all;
    user-select: all;
    -webkit-user-select: all;
  }

  .reset-btn {
    margin-top: 16px;
    width: 100%;
    background: var(--card);
    color: var(--muted);
    border: 1px solid var(--border);
  }

  .reset-btn:active:not(:disabled) {
    background: var(--border);
  }
</style>