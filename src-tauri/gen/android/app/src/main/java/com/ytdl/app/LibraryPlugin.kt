package com.ytdl.app

import android.app.Activity
import android.app.DownloadManager
import android.content.ClipboardManager
import android.content.Intent
import android.net.Uri
import android.os.Build
import app.tauri.annotation.Command
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.Plugin
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicReference

@TauriPlugin
class LibraryPlugin(private val host: Activity) : Plugin(host) {
    private val downloads = host.getSystemService(DownloadManager::class.java)
    private val incoming = AtomicReference<String?>()

    init {
        onNewIntent(host.intent)
        lookup.execute { runCatching { Engine.prepare(host) } }
    }

    override fun onNewIntent(intent: Intent) {
        if (intent.action == Intent.ACTION_SEND && intent.type == "text/plain") {
            incoming.set(intent.getStringExtra(Intent.EXTRA_TEXT))
        }
    }

    private fun work(invoke: Invoke, block: () -> Any) {
        worker.execute {
            try {
                invoke.resolveObject(block())
            } catch (error: Exception) {
                invoke.reject(error.message ?: "Android could not complete the request.")
            }
        }
    }

    @Volatile private var selection: Selection? = null

    @Command
    fun inspectMedia(invoke: Invoke) {
        lookup.execute {
            try {
                val args = invoke.getArgs()
                selection = null
                val result = Engine.inspect(host, args.getString("url"), args.optBoolean("playlist"))
                selection = result
                invoke.resolveObject(result.preview)
            } catch (error: Exception) {
                invoke.reject(Engine.message(error))
            }
        }
    }

    @Command
    fun enqueue(invoke: Invoke) = work(invoke) {
        val args = invoke.getArgs()
        val data = selection?.takeIf { it.id == args.getString("id") } ?: error("Fetch the link again.")
        val choice = data.choices.getOrNull(args.getInt("itag")) ?: error("Choose a format.")
        val indexes = args.getJSONArray("items")
        val items = if (data.items.size == 1) data.items else
            (0 until indexes.length()).map { indexes.getInt(it) }.distinct().sorted().map { data.items[it] }
        require(items.isNotEmpty()) { "Choose at least one video." }
        val captions = args.getString("captions")
        require(captions.matches(Regex("[a-zA-Z0-9-]{0,20}"))) { "Invalid caption language." }
        requestNotifications()
        mapOf("id" to Queue.add(host,items,choice,captions,args.optBoolean("thumbnail")))
    }

    @Command
    fun quickSave(invoke: Invoke) = work(invoke) {
        val args = invoke.getArgs()
        val url = args.getString("url")
        val choice = when (args.getString("mode")) {
            "video" -> Choice("Best available","video")
            "mp3" -> Choice("MP3","mp3")
            else -> error("Invalid preset")
        }
        requestNotifications()
        val item = Item(url, Uri.parse(url).host ?: "Media")
        mapOf("id" to Queue.add(host,listOf(item),choice,"",false))
    }

    private fun requestNotifications() {
        if (Build.VERSION.SDK_INT >= 33 && host.checkSelfPermission(android.Manifest.permission.POST_NOTIFICATIONS) != android.content.pm.PackageManager.PERMISSION_GRANTED) {
            val prefs = host.getSharedPreferences("settings",0)
            if (!prefs.getBoolean("asked",false)) {
                prefs.edit().putBoolean("asked",true).apply()
                host.runOnUiThread { host.requestPermissions(arrayOf(android.Manifest.permission.POST_NOTIFICATIONS),123) }
            }
        }
    }

    @Command
    fun control(invoke: Invoke) {
        val args = invoke.getArgs()
        val id = args.optLong("id", -1)
        val action = args.getString("action")
        when (action) {
            "paste" -> host.runOnUiThread {
                val clip = host.getSystemService(ClipboardManager::class.java).primaryClip
                invoke.resolveObject(clip?.getItemAt(0)?.text?.toString().orEmpty())
            }
            "shared" -> invoke.resolveObject(incoming.getAndSet(null).orEmpty())
            "list" -> work(invoke) { Queue.rows(host) + transfers() }
            "stopLookup" -> work(invoke) { MediaRunner.stop("lookup") }
            "pause", "retry", "dismiss" -> work(invoke) { Queue.change(host,id,action) }
            "cancel" -> work(invoke) {
                if (Queue.status(id) != null) return@work Queue.change(host,id,action)
                // Only remove active or failed jobs. DownloadManager.remove also deletes the file.
                val query = DownloadManager.Query().setFilterById(id)
                val active = downloads.query(query)?.use {
                    it.moveToFirst() && it.getInt(it.getColumnIndexOrThrow(DownloadManager.COLUMN_STATUS)) != DownloadManager.STATUS_SUCCESSFUL
                } ?: false
                if (active) downloads.remove(id)
                active
            }
            "open", "share" -> host.runOnUiThread {
                try {
                    val uri = Queue.uri(id) ?: downloads.getUriForDownloadedFile(id) ?: error("File unavailable.")
                    val mime = host.contentResolver.getType(uri) ?: "*/*"
                    val intent = if (args.getString("action") == "share") {
                        Intent.createChooser(Intent(Intent.ACTION_SEND).setType(mime)
                            .putExtra(Intent.EXTRA_STREAM, uri)
                            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION), "Share file")
                    } else {
                        Intent(Intent.ACTION_VIEW).setDataAndType(uri, mime)
                            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                    }
                    host.startActivity(intent)
                    invoke.resolve()
                } catch (error: Exception) {
                    invoke.reject("Check the file in Downloads or install a compatible player.")
                }
            }
            else -> invoke.reject("Unknown action.")
        }
    }

    private fun transfers(): List<Map<String, Any>> {
        val result = mutableListOf<Map<String, Any>>()
        val query = DownloadManager.Query()
        downloads.query(query)?.use { cursor ->
            fun number(column: String) = cursor.getLong(cursor.getColumnIndexOrThrow(column))
            fun text(column: String) = cursor.getString(cursor.getColumnIndexOrThrow(column)).orEmpty()
            while (cursor.moveToNext()) {
                val status = when (number(DownloadManager.COLUMN_STATUS).toInt()) {
                    DownloadManager.STATUS_SUCCESSFUL -> "Saved"
                    DownloadManager.STATUS_FAILED -> "Failed"
                    DownloadManager.STATUS_PAUSED -> "Waiting for network or retry"
                    DownloadManager.STATUS_RUNNING -> "Downloading"
                    else -> "Queued"
                }
                val reason = when (number(DownloadManager.COLUMN_REASON).toInt()) {
                    DownloadManager.ERROR_INSUFFICIENT_SPACE -> "Free some storage and retry."
                    403, 410 -> "Link expired or unavailable. Fetch a new link."
                    else -> "Check the link and your connection."
                }
                result.add(mapOf(
                    "id" to number(DownloadManager.COLUMN_ID), "title" to text(DownloadManager.COLUMN_TITLE),
                    "detail" to text(DownloadManager.COLUMN_DESCRIPTION), "status" to status,
                    "reason" to reason, "bytes" to number(DownloadManager.COLUMN_BYTES_DOWNLOADED_SO_FAR),
                    "total" to number(DownloadManager.COLUMN_TOTAL_SIZE_BYTES)
                ))
            }
        }
        return result
    }

    companion object {
        private val lookup = Executors.newSingleThreadExecutor()
        private val worker = Executors.newSingleThreadExecutor()
    }
}
