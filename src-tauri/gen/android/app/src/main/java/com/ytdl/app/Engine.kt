package com.ytdl.app

import android.content.Context
import android.net.Uri
import com.yausername.ffmpeg.FFmpeg
import com.yausername.youtubedl_android.YoutubeDL
import com.yausername.youtubedl_android.YoutubeDLRequest
import org.json.JSONObject
import java.io.File
import java.util.UUID

internal data class Item(val url: String, val title: String)
internal data class Choice(val label: String, val mode: String, val height: Int = 0)
internal data class Selection(val id: String, val items: List<Item>, val choices: List<Choice>, val preview: Map<String, Any>)

internal object Engine {
    @Volatile private var ready = false

    @Synchronized
    fun prepare(context: Context) {
        if (ready) return
        val app = context.applicationContext
        FFmpeg.init(app)
        YoutubeDL.init(app)
        // Unpack the bundled Python modules once so CPython can reuse its compiled bytecode.
        // The zipapp starts with a single interpreter line before the ZIP records.
        val target = MediaRunner.modules(app)
        if (!File(target, "__main__.py").isFile) {
            val stage = File(target.parentFile,"unpacking")
            stage.deleteRecursively()
            stage.mkdirs()
            try {
                app.resources.openRawResource(R.raw.ytdlp).buffered().use { input ->
                    val header = ByteArray(23)
                    java.io.DataInputStream(input).readFully(header)
                    require(header.last().toInt() == 10)
                    java.util.zip.ZipInputStream(input).use { zip ->
                        while (true) {
                            val entry = zip.nextEntry ?: break
                            val dest = File(stage,entry.name)
                            check(dest.canonicalPath.startsWith(stage.canonicalPath + "/"))
                            if (!entry.isDirectory) {
                                dest.parentFile!!.mkdirs()
                                dest.outputStream().use { zip.copyTo(it) }
                            }
                        }
                    }
                }
                check(File(stage, "__main__.py").isFile && stage.renameTo(target))
            } finally {
                stage.deleteRecursively()
            }
        }
        ready = true
    }

    private fun request(url: String) = YoutubeDLRequest(url)
        .addOption("--ignore-config").addOption("--socket-timeout", 20)
        .addOption("--retries", 3).addOption("--no-color")

    fun inspect(context: Context, url: String, playlist: Boolean): Selection {
        prepare(context)
        val req = request(url).addOption("--dump-single-json").addOption("--skip-download")
        if (playlist) req.addOption("--yes-playlist").addOption("--flat-playlist").addOption("--playlist-end", 101)
        else req.addOption("--no-playlist")
        val data = JSONObject(MediaRunner.inspect(context,url,playlist,req))
        val title = data.optString("title", "Untitled")
        val entries = data.optJSONArray("entries")
        val items = mutableListOf<Item>()
        if (entries != null) {
            require(playlist) { "Choose Playlist to view the videos in this collection." }
            for (i in 0 until minOf(entries.length(), 100)) {
                val row = entries.optJSONObject(i) ?: continue
                val link = row.optString("webpage_url").takeIf { it.startsWith("https://") } ?: row.optString("url")
                val parsed = Uri.parse(link)
                if (parsed.scheme == "https" && !parsed.host.isNullOrBlank() && parsed.userInfo == null) {
                    items.add(Item(link, row.optString("title", "Video ${i + 1}")))
                }
            }
        } else {
            require(!data.optBoolean("is_live")) { "Wait for the live stream to finish before saving it." }
            items.add(Item(url, title))
        }
        require(items.isNotEmpty()) { "No public videos found in this playlist." }
        val heights = sortedSetOf<Int>(reverseOrder())
        val streams = data.optJSONArray("formats")
        var hasVideo = entries != null || streams == null
        for (i in 0 until (streams?.length() ?: 0)) {
            val stream = streams?.optJSONObject(i) ?: continue
            if (stream.optString("vcodec") == "none" || stream.optBoolean("has_drm")) continue
            hasVideo = true
            stream.optInt("height").takeIf { it > 0 }?.let { heights.add(it) }
        }
        val choices = mutableListOf<Choice>()
        if (hasVideo) {
            choices.add(Choice("Best available", "video"))
            if (entries != null) heights.addAll(listOf(2160,1440,1080,720,480,360))
            for (h in heights) choices.add(Choice("Up to ${h}p", "video", h))
            choices.add(Choice("Best video only", "silent"))
        }
        choices.add(Choice("Original audio", "audio"))
        choices.add(Choice("MP3", "mp3"))
        choices.add(Choice("M4A", "m4a"))
        val id = UUID.randomUUID().toString()
        val preview = mapOf(
            "id" to id, "title" to title, "author" to data.optString("uploader", data.optString("channel", "")),
            "thumbnail" to data.optString("thumbnail", ""), "duration_seconds" to data.optLong("duration"),
            "items" to if (entries != null) items.map { it.title } else emptyList(),
            "truncated" to ((entries?.length() ?: 0) > 100),
            "formats" to choices.mapIndexed { index, choice ->
                mapOf("itag" to index, "quality_label" to choice.label, "mode" to choice.mode,
                    "has_video" to (choice.mode in listOf("video","silent")), "has_audio" to (choice.mode != "silent"))
            }
        )
        return Selection(id, items, choices, preview)
    }

    fun download(context: Context, job: JSONObject, dir: File, update: (String,Int,String) -> Unit) {
        prepare(context)
        val mode = job.getString("mode")
        val cap = job.optInt("height").let { if (it > 0) "[height<=$it]" else "" }
        val url = job.getString("url")
        val info = MediaRunner.cached(context,url)
        val req = (if (info == null) request(url) else YoutubeDLRequest(emptyList<String>())
            .addOption("--ignore-config").addOption("--socket-timeout",20)
            .addOption("--retries",3).addOption("--no-color")
            .addOption("--load-info-json",info.absolutePath))
            .addOption("--no-playlist").addOption("--playlist-end", 1).addOption("--newline")
            .addOption("--concurrent-fragments", 4)
            .addOption("--continue").addOption("--progress-delta", "0.7")
            .addOption("--match-filter", "!is_live").addOption("--no-simulate")
            .addOption("-o", File(dir, "media.%(ext)s").absolutePath)
            .addCommands(listOf("--print-to-file","before_dl:%(title)j", File(dir,"title.json").absolutePath))
        if (info == null) req.addOption("--write-info-json")
        when (mode) {
            "video" -> req.addOption("-f", "bv*$cap+ba/b$cap")
                .addOption("-S", "res,vcodec:h264,acodec:aac").addOption("--merge-output-format","mp4/mkv")
            "silent" -> req.addOption("-f","bv")
            "audio","mp3","m4a" -> {
                req.addOption("-f","ba/b").addOption("-x")
                if (mode != "audio") req.addOption("--audio-format",mode).addOption("--audio-quality",0)
            }
            else -> error("Unsupported output")
        }
        val captions = job.optString("captions")
        if (captions.isNotBlank()) req.addOption("--write-subs").addOption("--write-auto-subs")
            .addOption("--sub-langs", captions).addOption("--sub-format","vtt/best")
        if (job.optBoolean("thumbnail")) req.addOption("--write-thumbnail")
        val id = job.getLong("id")
        if (Queue.status(id) != "Working") return
        val percent = Regex("""(\d+(?:\.\d+)?)%""")
        MediaRunner.execute(context,req,id.toString()) { line ->
            when {
                line.startsWith("[download]") -> {
                    val speed = line.substringAfter(" at ", "").substringBefore(" in ").take(42)
                    val progress = percent.find(line)?.groupValues?.get(1)?.toFloatOrNull()?.toInt() ?: -1
                    update("Downloading",progress.coerceIn(-1,100),speed)
                }
                line.startsWith("[Merger]") -> update("Merging",-1,"")
                line.startsWith("[ExtractAudio]") -> update("Converting",-1,"")
            }
        }
        if (info == null) MediaRunner.remember(context,url,File(dir,"media.info.json"))
    }

    fun message(error: Exception): String {
        if (error is YoutubeDL.CanceledException) return "Canceled"
        val lines = error.message.orEmpty().lines()
        val text = lines.lastOrNull { it.contains("ERROR:") } ?: lines.lastOrNull { it.isNotBlank() }
        return text?.substringAfter("ERROR:")?.trim()?.replace(Regex("https?://\\S+"), "the link")
            ?.take(300)?.dropLastWhile { it.isHighSurrogate() } ?: "Unable to process the video. Check your connection and try again."
    }
}
