package com.ytdl.app

import android.app.*
import android.content.ContentValues
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Environment
import android.provider.MediaStore
import android.webkit.MimeTypeMap
import org.json.JSONObject
import java.io.File
import java.util.concurrent.Executors

// Queue records are private. Only display fields cross the WebView bridge.
internal object Queue {
    private val records = linkedMapOf<Long, JSONObject>()
    private val progress = mutableMapOf<Long, Triple<String,Int,String>>()
    private var loaded = false
    private var last = 0L
    private fun store(c: Context) = c.getSharedPreferences("transfers", Context.MODE_PRIVATE)
    fun directory(c: Context, id: Long) = File(c.noBackupFilesDir, "jobs/$id")

    @Synchronized fun init(c: Context) {
        if (loaded) return
        store(c).all.values.mapNotNull { runCatching { JSONObject(it.toString()) }.getOrNull() }
            .sortedBy { it.getLong("id") }.forEach {
                last = it.getLong("id")
                records[last] = it
                if (it.getString("status") in listOf("Working","Queued","Saving")) {
                    set(c,last,"Paused")
                }
            }
        loaded = true
    }

    @Synchronized fun add(c: Context, items: List<Item>, choice: Choice, captions: String, thumbnail: Boolean): Long {
        init(c)
        val edit = store(c).edit()
        items.forEach { item ->
            last = maxOf(last + 1, System.currentTimeMillis())
            val job = JSONObject().put("id", last).put("title",item.title).put("url",item.url)
                .put("mode",choice.mode).put("height",choice.height).put("detail",choice.label)
                .put("captions",captions).put("thumbnail",thumbnail).put("status","Queued")
            records[last] = job
            edit.putString(last.toString(), job.toString())
        }
        edit.apply()
        launch(c)
        return last
    }

    private fun launch(c: Context) {
        try {
            c.startForegroundService(Intent(c,DownloadService::class.java))
        } catch (e: Exception) {
            records.filterValues { it.optString("status") == "Queued" }.keys.forEach { set(c,it,"Paused") }
            throw e
        }
    }

    @Synchronized fun next(c: Context): JSONObject? {
        init(c)
        val job = records.values.firstOrNull { it.getString("status") == "Queued" } ?: return null
        set(c,job.getLong("id"),"Working")
        return JSONObject(job.toString())
    }

    @Synchronized fun status(id: Long) = records[id]?.optString("status")
    @Synchronized fun uri(id: Long): Uri? = records[id]?.optString("uri")?.takeIf { it.isNotBlank() }?.let { Uri.parse(it) }

    @Synchronized fun set(c: Context, id: Long, status: String, reason: String = "", uri: Uri? = null, size: Long = 0) {
        val job = records[id] ?: return
        progress.remove(id)
        job.put("status",status).put("reason",reason)
        if (uri != null) {
            job.put("uri",uri.toString()).put("bytes",size)
            job.remove("url")
        }
        store(c).edit().putString(id.toString(),job.toString()).apply()
    }

    @Synchronized fun update(id: Long, label: String, percent: Int, speed: String) {
        if (status(id) == "Working") progress[id] = Triple(label,percent,speed)
    }

    @Synchronized fun rows(c: Context): List<Map<String,Any>> {
        init(c)
        return records.map { (id, job) ->
            val p = progress[id]
            val status = job.getString("status")
            mapOf("id" to id, "title" to job.getString("title"), "detail" to job.getString("detail"),
                "status" to (p?.first ?: if (status == "Working") "Preparing" else status),
                "percent" to (p?.second ?: -1), "speed" to (p?.third ?: ""), "reason" to job.optString("reason"),
                "total" to 0, "bytes" to job.optLong("bytes"), "managed" to true)
        }.reversed()
    }

    @Synchronized fun change(c: Context, id: Long, action: String): Boolean {
        init(c)
        val before = status(id) ?: return false
        when (action) {
            "retry" -> if (before in listOf("Failed","Paused")) {
                set(c,id,"Queued")
                launch(c)
            }
            "pause", "cancel", "dismiss" -> {
                if (before == "Saving" || (before == "Saved" && action != "dismiss")) return false
                if (action == "pause") {
                    if (before !in listOf("Working","Queued")) return false
                    set(c,id,"Paused")
                } else {
                    records.remove(id)
                    progress.remove(id)
                    store(c).edit().remove(id.toString()).apply()
                    if (before != "Working") directory(c,id).deleteRecursively()
                }
                if (before == "Working") MediaRunner.stop(id.toString())
            }
        }
        return true
    }

    @Synchronized fun rename(id: Long, title: String) {
        if (title.isNotBlank()) records[id]?.put("title", title)
    }

    @Synchronized fun startSaving(c: Context, id: Long): Boolean {
        if (status(id) != "Working") return false
        set(c,id,"Saving")
        return true
    }
}

class DownloadService : Service() {
    private val worker = Executors.newSingleThreadExecutor()
    private val notifications by lazy { getSystemService(NotificationManager::class.java) }
    @Volatile private var active = 0L
    private var lastNotification = 0L

    override fun onBind(intent: Intent?) = null

    private fun notification(title: String, text: String, percent: Int = -1): Notification {
        val open = PendingIntent.getActivity(this,0,Intent(this,MainActivity::class.java),PendingIntent.FLAG_IMMUTABLE)
        return Notification.Builder(this,"transfers")
            .setSmallIcon(android.R.drawable.stat_sys_download).setContentTitle(title)
            .setContentText(text).setContentIntent(open).setOnlyAlertOnce(true)
            .setProgress(100,percent.coerceAtLeast(0),percent < 0).build()
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        notifications.createNotificationChannel(NotificationChannel("transfers","Downloads",NotificationManager.IMPORTANCE_LOW))
        startForeground(1,notification("Rustube","Preparing downloads"))
        worker.execute {
            try {
                while (!worker.isShutdown) {
                    val job = Queue.next(this) ?: break
                    runJob(job)
                }
            } finally {
                stopSelfResult(startId)
            }
        }
        return START_NOT_STICKY
    }

    private fun runJob(job: JSONObject) {
        val id = job.getLong("id")
        var title = job.getString("title")
        val dir = Queue.directory(this,id)
        active = id
        try {
            dir.mkdirs()
            notifications.notify(1,notification(title,"Preparing"))
            val finished = File(dir,"complete")
            if (!finished.exists()) Engine.download(this,job,dir) { label, percent, speed ->
                Queue.update(id,label,percent,speed)
                val now = android.os.SystemClock.elapsedRealtime()
                if (now - lastNotification > 900) {
                    lastNotification = now
                    notifications.notify(1,notification(title,"$label $speed",percent))
                }
            }
            val nameFile = File(dir,"title.json")
            if (nameFile.isFile) {
                val line = nameFile.useLines { it.lastOrNull() }
                val parsed = line?.let { runCatching { org.json.JSONTokener(it).nextValue() as? String }.getOrNull() }
                if (!parsed.isNullOrBlank()) {
                    title = parsed
                    Queue.rename(id,title)
                }
            }
            if (!Queue.startSaving(this,id)) return
            val files = dir.listFiles().orEmpty().filter { it.isFile && it.length() > 0 }
            val media = files.singleOrNull { it.nameWithoutExtension == "media" && it.extension.lowercase() in
                setOf("mp4","mkv","webm","mp3","m4a","opus","ogg","flac","wav","mov","aac","avi","m4v","3gp","ts","mka","weba","alac") }
                ?: error("No completed audio or video file was produced.")
            finished.createNewFile()
            val stem = MediaNames.stem(title)
            val result = publish(media,stem)
            files.filter { it.extension in setOf("vtt","srt","ass","jpg","webp","png","jpeg","lrc","ttml") }.forEach {
                runCatching { publish(it,stem) }
            }
            Queue.set(this,id,"Saved",uri=result,size=media.length())
            completed(id,title,"Saved to Downloads/Rustube")
        } catch (e: Exception) {
            if (Queue.status(id) in listOf("Working","Saving")) {
                val reason = if (Queue.status(id) == "Saving") "Could not save the file. Check free space and retry." else Engine.message(e)
                Queue.set(this,id,"Failed",reason)
                completed(id,title,reason)
            }
        } finally {
            if (Queue.status(id) in listOf(null,"Saved")) dir.deleteRecursively()
            active = 0L
        }
    }

    private fun publish(source: File, stem: String): Uri {
        val mime = MimeTypeMap.getSingleton().getMimeTypeFromExtension(source.extension)
            ?: when (source.extension) { "mkv" -> "video/x-matroska"; "opus" -> "audio/opus"; else -> "application/octet-stream" }
        val values = ContentValues().apply {
            put(MediaStore.MediaColumns.DISPLAY_NAME, stem + source.name.removePrefix("media"))
            put(MediaStore.MediaColumns.MIME_TYPE,mime)
            put(MediaStore.MediaColumns.RELATIVE_PATH,Environment.DIRECTORY_DOWNLOADS + "/Rustube")
            put(MediaStore.MediaColumns.IS_PENDING,1)
        }
        val uri = contentResolver.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI,values) ?: error("Cannot create download")
        try {
            val count = contentResolver.openOutputStream(uri)?.use { out -> source.inputStream().use { it.copyTo(out) } }
            check(count == source.length()) { "Incomplete copy. Check available storage." }
            values.clear()
            values.put(MediaStore.MediaColumns.IS_PENDING,0)
            check(contentResolver.update(uri,values,null,null) == 1)
            return uri
        } catch (e: Exception) {
            contentResolver.delete(uri,null,null)
            throw e
        }
    }

    private fun completed(id: Long, title: String, message: String) {
        val open = PendingIntent.getActivity(this,0,Intent(this,MainActivity::class.java),PendingIntent.FLAG_IMMUTABLE)
        notifications.notify(id.toString(),2, Notification.Builder(this,"transfers")
            .setSmallIcon(android.R.drawable.stat_sys_download_done).setContentTitle(title)
            .setContentText(message).setContentIntent(open).setAutoCancel(true).build())
    }

    override fun onTimeout(startId: Int, fgsType: Int) {
        worker.shutdown()
        if (active != 0L) Queue.change(this,active,"pause")
        stopSelf()
    }

    override fun onDestroy() {
        worker.shutdown()
        super.onDestroy()
    }
}
