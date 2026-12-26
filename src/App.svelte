<script lang="ts">
  import { onMount, tick } from "svelte";
  import { fetchFormats, library, enqueue, quickSave, type VideoInfo, type Transfer, type Format } from "./lib/api";

  const paths = {
    help: "M22 12a10 10 0 1 1-20 0 10 10 0 1 1 20 0M12 16v-5M12 7h.01",
    link: "M10 13a5 5 0 0 0 7.5.5l3-3a5 5 0 0 0-7-7l-2 2M14 11a5 5 0 0 0-7.5-.5l-3 3a5 5 0 0 0 7 7l2-2",
    paste: "M9 5H6a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7a2 2 0 0 0-2-2h-3M9 3h6v4H9zM9 12h6M9 16h4",
    arrow: "M4 12h16m-6-6 6 6-6 6",
    close: "M6 6l12 12M6 18 18 6",
    save: "M12 3v12m-5-5 5 5 5-5M3 16v3q0 2 2 2h14q2 0 2-2v-3",
    folder: "M2 7V6q0-2 2-2h5l3 3h8q2 0 2 2v9q0 2-2 2H4q-2 0-2-2ZM2 10h20",
    pause: "M8 5v14M16 5v14",
    play: "M6 4v16l13-8Z",
    check: "m5 12 5 5 9-10",
    share: "M8 11l8-5M8 13l8 5M8 12a3 3 0 1 1-6 0 3 3 0 1 1 6 0M22 5a3 3 0 1 1-6 0 3 3 0 1 1 6 0M22 19a3 3 0 1 1-6 0 3 3 0 1 1 6 0",
  };
  let input = $state("");
  let video = $state<VideoInfo | null>(null);
  let selected = $state<Format | null>(null);
  let busy = $state("");
  let error = $state("");
  let listError = $state("");
  let jobs = $state<Transfer[]>([]);
  let help: HTMLDialogElement;
  let playlist = $state(false);
  let items = $state<number[]>([]);
  let captions = $state("");
  let thumbnail = $state(false);
  let audio = $state(false);
  let polling = false;
  let pending = "";
  const native = "__TAURI_INTERNALS__" in window;

  function bytes(n: number | null) {
    if (!n || n < 0) return "";
    const i = Math.min(3, Math.floor(Math.log(n)/Math.log(1024)));
    return (n / 1024 ** i).toFixed(i ? 1 : 0) + " " + ["B","KB","MB","GB"][i];
  }

  function fill(text: string) {
    input = text.match(/https?:\/\/[^\s]+/i)?.[0] ?? text.trim();
    video = selected = null;
    error = "";
  }

  async function refresh() {
    if (polling || !native || document.hidden) return;
    polling = true;
    try {
      jobs = await library<Transfer[]>("list");

      pending = (await library<string>("shared")) || pending;
      if (pending && !busy) {
        playlist = false;
        fill(pending);
        pending = "";
        window.scrollTo(0,0);
      }
    } catch (e) {
      listError = String(e);
    } finally { polling = false; }
  }

  onMount(() => {
    void refresh();
    const timer = setInterval(refresh, 1500);
    return () => clearInterval(timer);
  });

  async function paste() {
    try {
      playlist = false;
      fill(native ? await library<string>("paste") : await navigator.clipboard.readText());
      if (!input) error = "Copy a media link first.";
    } catch { error = "Press and hold the link field to paste."; }
  }

  async function fetchInfo() {
    if (busy) return;
    fill(input);
    if (!input) { error = "Paste a video or audio link first."; return; }
    busy = "Finding formats…";
    try {
      video = await fetchFormats(input, playlist);
      items = (video.items || []).map((_,i)=>i);
      audio = !video.formats.some(f=>f.has_video);
      captions = "";
      thumbnail = false;
      selected = video.formats[0] ?? null;
      await tick();
      document.querySelector(".preview")?.scrollIntoView({block:"nearest"});
    } catch (e) { error = String(e); }
    finally { busy = ""; }
  }

  async function saveNow(mode: "video" | "mp3") {
    if (busy) return;
    fill(input);
    busy = "Adding download…";
    try {
      await quickSave(input, mode);
      fill("");
      await refresh();
      await tick();
      document.querySelector(".library")?.scrollIntoView({block:"nearest"});
    } catch (e) { error = String(e); }
    finally { busy = ""; }
  }

  async function download() {
    if (!selected || !video || busy) return;
    busy = "Adding download…";
    error = "";
    try {
      await enqueue(video.id, selected.itag, captions, thumbnail, items);
      playlist = false;
      fill("");
      await refresh();
      await tick();
      document.querySelector(".library")?.scrollIntoView({ block: "nearest" });
    } catch (e) { error = String(e); }
    finally { busy = ""; }
  }

  async function action(name: "cancel"|"open"|"share"|"pause"|"retry"|"stopLookup"|"dismiss", id?: number) {
    try {
      await library(name,id);
      await refresh();
    } catch (e) { if (id) listError = String(e); else error = String(e); }
  }
</script>

{#snippet icon(name: keyof typeof paths, size = 21)}
  <svg aria-hidden="true" width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d={paths[name]}/></svg>
{/snippet}

<main>
  <header>
    <img src="/mark.svg" width="36" height="36" alt=""/>
    <h1>Rustube</h1>
    <button class="square" aria-label="About Rustube" onclick={() => help.showModal()}>{@render icon("help",23)}</button>
  </header>

  <section class="card">
    {#if !video}<img src="/flight.svg" alt="" class="art"/>{/if}
    <div class="body">
      <form onsubmit={(e)=>{e.preventDefault(); void fetchInfo();}}>
        <label for="url">New download</label>
        <div class="field">
          {@render icon("link",19)}
          <input id="url" type="text" inputmode="url" enterkeyhint="search" placeholder="YouTube or media link" autocomplete="off" autocapitalize="off" spellcheck="false" bind:value={input} oninput={()=>{video=selected=null; error=""; playlist=false;}} disabled={!!busy}/>
          {#if input}
            <button type="button" class="square" disabled={!!busy} aria-label="Clear link" onclick={()=>{playlist=false;fill("");}}>{@render icon("close")}</button>
          {:else}
            <button class="paste" type="button" onclick={paste}>{@render icon("paste",16)} Paste</button>
          {/if}
        </div>
        {#if !video}
          {#if input.includes("list=") || input.includes("/playlist")}
            <label class="option"><input type="checkbox" bind:checked={playlist} disabled={!!busy}/> Choose playlist videos</label>
          {/if}
          <button class="primary" disabled={!!busy}>{busy || "Find formats"} {@render icon("arrow")}</button>
          {#if input.trim() && !busy && !playlist && !input.includes("/playlist")}
            <div class="quick">
              <button type="button" onclick={()=>saveNow("video")}>{@render icon("save",18)} Save video</button>
              <button type="button" onclick={()=>saveNow("mp3")}>{@render icon("save",18)} Save MP3</button>
            </div>
          {/if}
          {#if busy==="Finding formats…"}<button type="button" class="secondary" onclick={()=>action("stopLookup")}>Cancel lookup</button>{/if}
        {/if}
      </form>

      {#if video}
        <div class="preview">
          {#if video.thumbnail}<img src={video.thumbnail} alt=""/>{/if}
          <div><h3>{video.title}</h3><p>{video.author}{video.duration_seconds ? " · "+Math.floor(video.duration_seconds/60)+":"+String(video.duration_seconds%60).padStart(2,"0") : ""}</p></div>
        </div>
        {#if video.items?.length}
          <details open>
            <summary>{items.length} of {video.items.length} videos selected</summary>
            {#if video.truncated}<small>Showing the first 100 entries.</small>{/if}
            <button class="secondary" onclick={()=>items=items.length?[]:(video?.items||[]).map((_,i)=>i)}>{items.length?"Clear selection":"Select all"}</button>
            <div class="entries">
              {#each video.items as title,i}
                <label class="option"><input type="checkbox" value={i} bind:group={items}/>{title}</label>
              {/each}
            </div>
          </details>
        {/if}
        {#if video.formats.length}
          <div class="tabs">
            {#each [false,true] as sound}
              <button aria-pressed={audio===sound} disabled={!!busy || !video.formats.some(f=>f.has_video!==sound)}
                onclick={()=>{audio=sound; selected=video?.formats.find(f=>f.has_video!==audio)??null;}}>
                {sound?"Audio":"Video"}
              </button>
            {/each}
          </div>
          <div class="choices">
            {#each video.formats.filter(f=>f.has_video!==audio) as f (f.itag)}
              <button class="choice" aria-pressed={selected?.itag===f.itag} disabled={!!busy} onclick={()=>selected=f}>
                <span class="radio">{#if selected?.itag===f.itag}{@render icon("check",15)}{/if}</span>
                <span>{f.quality_label}
                  <small>{audio ? "Audio only" : f.has_audio ? "Video + audio" : "No audio"}</small>
                </span>
              </button>
            {/each}
          </div>
          <details>
            <summary>Captions and thumbnail</summary>
            <label class="option">Captions
              <select bind:value={captions}>
                <option value="">Off</option>
                {#each [["en","English"],["hi","Hindi"],["ur","Urdu"],["bn","Bengali"],["ta","Tamil"],["ml","Malayalam"],["te","Telugu"],["ar","Arabic"],["fr","French"],["es","Spanish"],["de","German"],["ja","Japanese"]] as lang}
                  <option value={lang[0]}>{lang[1]}</option>
                {/each}
              </select>
            </label>
            <label class="option"><input type="checkbox" bind:checked={thumbnail}/> Save thumbnail</label>
            <small>Saved as separate files when available.</small>
          </details>
          <button class="primary" disabled={!!busy || (!!video.items?.length && !items.length)} onclick={download}>
            {@render icon("save")}{busy || (video.items?.length ? "Download ("+items.length+")" : "Download")}
          </button>
        {:else}
          <p>No playable formats were returned for this video.</p>
        {/if}
      {/if}
      {#if error}<p class="error" role="alert">{error}</p>{/if}
    </div>
  </section>

  <section class="library">
    <h2>Downloads {#if jobs.length}<span>{jobs.length}</span>{/if}</h2>
    {#if listError}<button class="error" onclick={()=>listError=""}>{listError} {@render icon("close")}</button>{/if}
    {#each jobs as job (job.id)}
      <article>
        <div class="row">
          {#if job.status==="Saved"}<button class="play square" aria-label={"Open "+job.title} onclick={()=>action("open",job.id)}>{@render icon("play")}</button>{/if}
          <div class="description">
            <h3>{job.title}</h3>
            <small>{job.detail} · {job.status} {job.percent!=null && job.percent>=0 ? job.percent+"%" : ""} {job.speed || ""} {bytes(job.bytes)}{job.status!=="Saved" && job.total>0 ? " / "+bytes(job.total) : ""}</small>
          </div>
          {#if job.status==="Saved"}
            <button class="square" aria-label={"Share "+job.title} onclick={()=>action("share",job.id)}>{@render icon("share",19)}</button>
          {:else if job.status !== "Saving"}
            {#if job.managed}
              {#if job.status === "Failed" || job.status === "Paused"}
                <button class="square" aria-label="Resume download" onclick={()=>action("retry",job.id)}>{@render icon("play")}</button>
              {:else}
                <button class="square" aria-label="Pause download" onclick={()=>action("pause",job.id)}>{@render icon("pause")}</button>
              {/if}
            {/if}
            <button class="square" aria-label={job.status==="Failed"?"Dismiss failed download":"Cancel download"} onclick={()=>action("cancel",job.id)}>{@render icon("close")}</button>
          {/if}
        </div>
        {#if job.status==="Failed"}<p class="error">{job.reason.includes("Invalid surrogate") ? "The old version couldn’t save this title. Retry to use the corrected filename." : job.reason}</p>
        {:else if job.managed && job.status==="Saved"}
          <button class="hide" onclick={()=>action("dismiss",job.id)}>Remove from history</button>
        {:else if job.managed && job.status!=="Paused"}
          <progress aria-label="Download progress" value={job.percent!=null && job.percent>=0?job.percent:undefined} max="100"></progress>
        {:else if job.status!=="Saved" && job.status!=="Paused"}
          <progress aria-label="Downloaded" value={job.total>0?job.bytes:undefined} max={Math.max(1,job.total)}></progress>
        {/if}
      </article>
    {:else}
      <div class="empty">
        <div class="tray">{@render icon("folder",31)}</div>
        <h3>No downloads yet</h3>
        <p>Files you save will appear here.</p>
      </div>
    {/each}
    <footer>{@render icon("folder",16)} Downloads / Rustube</footer>
  </section>
</main>

<dialog bind:this={help} aria-label="Using Rustube">
  <h2>Using Rustube</h2>
  <p>Copy a public YouTube link, share it to Rustube, or paste a direct HTTPS video or audio link. Only save files you have permission to download.</p>
  <p>Tap Save video or Save MP3 to queue immediately. Use Find formats to choose quality, captions or playlist items. Rustube uses yt-dlp and FFmpeg to download and merge streams. Private, restricted or unavailable videos may fail.</p>
  <p>Android continues downloads in the background. Find saved files in Downloads / Rustube.</p>
  <button class="primary" onclick={()=>help.close()}>Got it</button>
</dialog>

<style>
  :global(body) {background:#0b111c;color:#f4f7fc}
  main,dialog {--mint:#65f2ca;--panel:#142131;--muted:#a5b5cb;--edge:#27374a;--ink:#072924;color-scheme:dark}
  main {max-width:580px;margin:auto;padding:calc(13px + env(safe-area-inset-top)) max(18px,env(safe-area-inset-right)) calc(26px + env(safe-area-inset-bottom)) max(18px,env(safe-area-inset-left))}
  header,.row,.field,.choice,.preview,button,footer,.tray,h2 {display:flex;align-items:center}
  header {gap:11px;margin-bottom:18px}
  h1,h2,h3,p {margin:0}
  h1 {font-size:1.48rem;letter-spacing:-.05em;font-weight:750;flex:1}
  h2,label {font-size:1.2rem;letter-spacing:-.035em;font-weight:700}
  label {display:block;margin-bottom:14px}
  h3 {font-size:1rem;line-height:1.35;letter-spacing:-.015em;overflow-wrap:anywhere}
  button {background:none;cursor:pointer;color:inherit;min-height:48px;justify-content:center;gap:8px;font-size:1rem;border:0;border-radius:14px;font-weight:600;padding:0 12px}
  button:active {opacity:.65}
  button:focus-visible {outline:2px solid var(--mint);outline-offset:2px}
  button:disabled {opacity:.65;cursor:wait}
  .square {min-width:48px;padding:0;color:var(--muted)}
  header .square {margin-right:-10px}
  .card,dialog {background:var(--panel);color:#f4f7fc;border-radius:23px;border:1px solid var(--edge);overflow:hidden}
  .art {width:100%;aspect-ratio:720/304}
  .body {padding:18px 18px 20px}
  .art+.body {padding-top:10px}
  .field {border:1px solid #35465e;border-radius:14px;background:#0c1623;padding-left:13px;color:var(--muted);gap:9px;min-height:56px}
  .field:focus-within {border-color:var(--mint)}
  input {min-width:0;flex:1;width:100%;color:#fff;font:inherit;background:none;border:none;padding:0;outline:none;height:50px}
  input::placeholder {color:#9bacc3;font-size:.92rem}
  .paste {color:var(--mint);font-size:.875rem;padding:0 12px 0 4px;gap:5px}
  .primary {width:100%;min-height:53px;color:var(--ink);background:var(--mint);margin-top:13px;font-weight:700;gap:10px}
  .library {margin-top:30px}
  h2 {gap:9px}
  h2 span {color:var(--mint);font-size:.8rem;border-radius:12px;background:#153336;padding:3px 9px}
  .empty {display:grid;justify-items:center;padding:34px 0 30px;text-align:center}
  .tray,.play {background:#19293a;color:#8ab3c8;border-radius:17px}
  .tray {height:58px;width:58px;justify-content:center;margin-bottom:15px;transform:rotate(-6deg)}
  p,small,footer {color:var(--muted);font-size:.9rem;line-height:1.5;margin-top:6px}
  footer {justify-content:center;gap:8px;font-size:.8rem;border-top:1px solid var(--edge);padding:17px 0}
  .error {color:#ffb19e;font-size:.9rem;overflow-wrap:anywhere;margin-top:12px}
  .preview,.row {gap:12px}
  .preview {margin:20px 0}
  .preview img {width:32%;aspect-ratio:16/10;border-radius:10px;object-fit:cover}
  .choices {max-height:38vh;overflow:auto;padding:4px;margin:-4px}
  .choice {width:100%;text-align:left;justify-content:flex-start;gap:12px;min-height:65px;border:1px solid var(--edge);margin-bottom:7px;padding:9px 12px}
  .choice[aria-pressed=true] {border-color:var(--mint);background:#123436}
  .radio {border:1px solid var(--muted);border-radius:50%;width:19px;height:19px;flex-shrink:0;display:grid;place-items:center}
  [aria-pressed=true] .radio {background:var(--mint);color:var(--ink);border-color:var(--mint)}
  small {font-size:.8rem;font-weight:400;color:var(--muted)}
  .quick {display:grid;grid-template-columns:1fr 1fr;gap:10px;margin-top:10px}
  .quick button {color:var(--mint);background:#203648;font-size:.9rem;padding:0 4px;gap:6px}
  .tabs {display:flex;background:#0b1623;padding:4px;border-radius:15px;margin:12px 0}
  .tabs button {flex:1;color:var(--muted)}
  .tabs [aria-pressed=true] {color:var(--mint);background:#203648}
  .option,summary {min-height:48px;font-size:.92rem;font-weight:500;letter-spacing:0;margin:0;cursor:pointer;overflow-wrap:anywhere}
  summary {padding:14px 0;color:var(--muted)}
  details {border-top:1px solid var(--edge)}
  .option {display:flex;align-items:center;gap:12px}
  .option input {width:20px;height:20px;flex:none;accent-color:var(--mint)}
  select {margin-left:auto;min-height:48px;padding:8px;background:var(--panel);color:white;border-radius:10px}
  .entries {overflow:auto;max-height:35vh}
  .secondary,.hide {color:var(--mint);margin:auto;font-size:.9rem}
  .hide {color:var(--muted);font-size:.8rem;margin:0 0 -10px auto}
  .row {gap:4px}
  .row .play {margin-right:8px}
  small {display:block;margin-top:2px}
  article {margin-top:14px;background:var(--panel);border-radius:16px;padding:14px}
  .description {flex:1;min-width:0}
  .play {color:var(--mint);background:#1a3b40}
  progress {width:100%;accent-color:var(--mint);height:9px}
  dialog {width:min(90%,400px);padding:22px;overflow:auto}
  dialog::backdrop {background:#030812c9}
  dialog p {margin:14px 0}
  @media(max-width:370px) {
    main {padding-inline:12px}
    .body {padding-inline:13px}
    .field {padding-left:9px;gap:6px}
    .paste :global(svg) {display:none}
    input::placeholder {font-size:.82rem}
  }
  @media(max-height:480px) { .art {height:105px;object-fit:cover} }
</style>
