package com.ytdl.app

import android.content.Context
import android.os.SystemClock
import android.util.Log
import com.yausername.youtubedl_android.YoutubeDL
import com.yausername.youtubedl_android.YoutubeDLRequest
import java.io.File
import java.security.MessageDigest
import java.util.concurrent.ConcurrentHashMap

/** One lookup and one download may run concurrently. No web or user input is run as shell code. */
internal object MediaRunner {
    private val children = ConcurrentHashMap<String, Process>()
    private const val TTL = 15 * 60 * 1000L
    private const val MAX_RESULTS = 12

    fun stop(id: String): Boolean {
        val child = children.remove(id) ?: return false
        child.destroy()
        return true
    }

    private fun file(context: Context, url: String): File {
        val dir = File(context.cacheDir, "format-results").apply { mkdirs() }
        val hash = MessageDigest.getInstance("SHA-256").digest(url.toByteArray())
            .joinToString("") { "%02x".format(it) }
        return File(dir, "$hash.json")
    }

    fun modules(context: Context) = File(context.noBackupFilesDir, "ytdlp-2026.12.12")

    fun remember(context: Context, url: String, source: File) {
        if (source.length() in 2..(24L * 1024 * 1024)) {
            val target = file(context,url)
            if (source.renameTo(target)) prune(target)
        }
    }

    private fun prune(target: File) {
        val now = System.currentTimeMillis()
        val previous = target.parentFile!!.listFiles().orEmpty().filter { it.extension == "json" }
            .sortedByDescending { it.lastModified() }
        previous.forEachIndexed { index, result ->
            if (now - result.lastModified() !in 0 until TTL || index >= MAX_RESULTS) result.delete()
        }
    }

    fun cached(context: Context, url: String): File? {
        val target = file(context,url)
        return target.takeIf { it.isFile && System.currentTimeMillis() - it.lastModified() in 0 until TTL }
    }

    fun inspect(context: Context, url: String, playlist: Boolean, req: YoutubeDLRequest): String {
        val target = file(context,url)
        prune(target)
        if (!playlist) cached(context,url)?.let {
            Log.i("Rustube", "lookup cache hit")
            return it.readText()
        }
        // Redirect the large JSON document straight to disk instead of buffering stdout character by character.
        val temp = File.createTempFile("inspect-", ".tmp", target.parentFile)
        try {
            execute(context, req, "lookup", temp)
            require(temp.length() in 2..(24L * 1024 * 1024)) { "No usable metadata returned." }
            val json = temp.readText()
            if (!playlist && json.trimStart().startsWith("{") && temp.renameTo(target)) prune(target)
            return json
        } finally {
            temp.delete()
        }
    }

    fun execute(context: Context, req: YoutubeDLRequest, id: String, output: File? = null,
                onLine: (String) -> Unit = {}) {
        val lib = File(context.applicationInfo.nativeLibraryDir)
        val root = File(context.noBackupFilesDir,"youtubedl-android")
        val python = File(root, "packages/python/usr")
        val ffmpeg = File(root, "packages/ffmpeg/usr")
        val args = listOf("$lib/libpython.so", modules(context).absolutePath,
            "--cache-dir", "${context.cacheDir}/yt-dlp",
            "--js-runtimes", "node:$lib/libnodecli.so",
            "--js-runtimes", "quickjs:$lib/libqjs.so",
            "--ffmpeg-location", "$lib/libffmpeg.so") + req.buildCommand()
        val builder = ProcessBuilder(args).directory(context.cacheDir)
        builder.environment().apply {
            put("LD_LIBRARY_PATH", "$lib:$python/lib:$ffmpeg/lib")
            put("SSL_CERT_FILE","$python/etc/tls/cert.pem")
            put("PATH", "$lib:${System.getenv("PATH")}")
            put("PYTHONHOME", python.path)
            put("PYTHONUNBUFFERED", "1")
            put("HOME", context.noBackupFilesDir.path)
            put("TMPDIR", context.cacheDir.path)
        }
        if (output != null) builder.redirectOutput(output) else builder.redirectErrorStream(true)
        val start = SystemClock.elapsedRealtime()
        val child = builder.start()
        children[id] = child
        var failure = ""
        try {
            child.outputStream.close()
            val stream = if (output != null) child.errorStream else child.inputStream
            stream.bufferedReader().useLines { lines ->
                lines.forEach { line ->
                    if (line.isNotBlank() && (line.contains("ERROR:") || !failure.contains("ERROR:"))) failure = line
                    if (output == null) onLine(line)
                }
            }
            val exit = child.waitFor()
            if (children[id] !== child) throw YoutubeDL.CanceledException()
            if (exit != 0) error(failure.ifBlank { "yt-dlp exited with status $exit" })
        } finally {
            children.remove(id,child)
            if (child.isAlive) child.destroy()
            val operation = if (output == null) "transfer" else "lookup"
            Log.i("Rustube", "$operation finished in ${SystemClock.elapsedRealtime()-start} ms")
        }
    }
}
