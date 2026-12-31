package com.badmanlabs.bynox

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.Service
import android.content.ContentValues
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.Environment
import android.os.IBinder
import android.provider.MediaStore
import androidx.core.app.NotificationCompat
import androidx.core.app.ServiceCompat
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.launch
import okhttp3.OkHttpClient
import okhttp3.Request
import java.io.File
import java.io.FileInputStream
import java.io.FileOutputStream
import java.io.OutputStream
import java.util.concurrent.TimeUnit

class DownloadService : Service() {

    private val serviceScope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private val client = OkHttpClient.Builder()
        .connectTimeout(30, TimeUnit.SECONDS)
        .readTimeout(60, TimeUnit.SECONDS)
        .writeTimeout(60, TimeUnit.SECONDS)
        .followRedirects(true)
        .followSslRedirects(true)
        .build()

    private val activeJobs = mutableMapOf<Long, Job>()
    private val pausedIds = mutableSetOf<Long>()

    override fun onCreate() {
        super.onCreate()
        BynoxSettingsStore.init(this)
        createNotificationChannel()
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        when (intent?.action) {
            ACTION_START -> {
                val taskId = intent.getLongExtra(EXTRA_TASK_ID, -1L)
                val url = intent.getStringExtra(EXTRA_URL).orEmpty()
                val fileName = intent.getStringExtra(EXTRA_FILE_NAME).orEmpty()
                if (taskId != -1L && url.isNotBlank()) {
                    pausedIds.remove(taskId)
                    promoteToForeground(fileName)
                    startDownloadJob(taskId, url, fileName)
                }
            }
            ACTION_PAUSE -> {
                val taskId = intent.getLongExtra(EXTRA_TASK_ID, -1L)
                if (taskId != -1L) {
                    pausedIds.add(taskId)
                    activeJobs[taskId]?.cancel()
                    activeJobs.remove(taskId)
                    BynoxNative.togglePauseOrRetry(taskId)
                    DownloadRepository.updateTask(
                        id = taskId,
                        status = TransferStatus.PAUSED,
                        statusMessage = "Paused",
                        speedBytesPerSec = 0L
                    )
                    BynoxSettingsStore.saveTasks(this, DownloadRepository.downloads.value)
                    stopIfIdle()
                }
            }
        }
        return START_NOT_STICKY
    }

    private fun promoteToForeground(fileName: String) {
        val notification = buildNotification("Downloading $fileName", "Active background transfer")
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            ServiceCompat.startForeground(
                this,
                NOTIFICATION_ID,
                notification,
                ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC
            )
        } else {
            startForeground(NOTIFICATION_ID, notification)
        }
    }

    private fun startDownloadJob(taskId: Long, url: String, fileName: String) {
        activeJobs[taskId]?.cancel()
        val job = serviceScope.launch {
            try {
                val prefs = BynoxSettingsStore.prefs.value
                if (prefs.wifiOnly && !prefs.boostModeEnabled && !BynoxSettingsStore.isWifiConnected(this@DownloadService)) {
                    DownloadRepository.updateTask(
                        id = taskId,
                        status = TransferStatus.PAUSED,
                        statusMessage = "Waiting for Wi-Fi",
                        speedBytesPerSec = 0L
                    )
                    BynoxSettingsStore.saveTasks(this@DownloadService, DownloadRepository.downloads.value)
                    return@launch
                }

                // Store active download in app-private partial dir so pause/resume/relink works on Android 10+ Scoped Storage.
                val partialDir = File(filesDir, "partial").apply { mkdirs() }
                val partialFile = File(partialDir, "$taskId.part")
                val existingBytes = if (partialFile.exists()) partialFile.length() else 0L

                val requestBuilder = Request.Builder()
                    .url(url)
                    .header("User-Agent", "Bynox/1.0 (Android; Rust-Core)")
                if (existingBytes > 0L) {
                    requestBuilder.header("Range", "bytes=$existingBytes-")
                }

                val response = client.newCall(requestBuilder.build()).execute()
                response.use { resp ->
                    if (!resp.isSuccessful && resp.code != 206 && resp.code != 416) {
                        if (taskId !in pausedIds) {
                            DownloadRepository.updateTask(
                                id = taskId,
                                status = TransferStatus.ERROR,
                                statusMessage = "Failed (HTTP ${resp.code})",
                                speedBytesPerSec = 0L
                            )
                        }
                        return@launch
                    }

                    val body = resp.body ?: run {
                        if (taskId !in pausedIds) {
                            DownloadRepository.updateTask(
                                id = taskId,
                                status = TransferStatus.ERROR,
                                statusMessage = "Empty response",
                                speedBytesPerSec = 0L
                            )
                        }
                        return@launch
                    }

                    val isResumed = resp.code == 206 && existingBytes > 0L
                    val contentRangeTotal = resp.header("Content-Range")
                        ?.substringAfterLast("/")
                        ?.takeIf { it != "*" }
                        ?.toLongOrNull()
                    val bodyLength = body.contentLength()
                    val totalBytes = contentRangeTotal
                        ?: if (isResumed && bodyLength > 0L) existingBytes + bodyLength
                        else if (bodyLength > 0L) bodyLength
                        else -1L

                    val totalText = if (totalBytes > 0L) formatBytes(totalBytes) else "Unknown size"
                    val startOffset = if (isResumed) existingBytes else 0L

                    // If server ignored Range (200 OK), restart cleanly from 0.
                    FileOutputStream(partialFile, isResumed).use { output ->
                        body.byteStream().use { input ->
                            val buffer = ByteArray(32 * 1024)
                            var bytesRead: Int
                            var totalRead = startOffset
                            var lastTickTime = System.currentTimeMillis()
                            var bytesSinceLastTick = 0L
                            var throttleWindowStart = System.currentTimeMillis()
                            var throttleBytes = 0L

                            while (true) {
                                ensureActive()
                                if (taskId in pausedIds) break

                                bytesRead = input.read(buffer)
                                if (bytesRead == -1) break

                                ensureActive()
                                if (taskId in pausedIds) break

                                output.write(buffer, 0, bytesRead)
                                totalRead += bytesRead
                                bytesSinceLastTick += bytesRead
                                throttleBytes += bytesRead

                                // Live speed limiter (task override or global default)
                                val taskLimit = DownloadRepository.downloads.value
                                    .find { it.id == taskId }?.speedLimitBytesPerSec ?: 0L
                                val defaultLimit = BynoxSettingsStore.prefs.value.defaultSpeedLimitKbps * 1024L
                                val limitBps = if (taskLimit > 0L) taskLimit else defaultLimit
                                if (limitBps > 0L) {
                                    val expectedMs = (throttleBytes * 1000L) / limitBps
                                    val actualMs = System.currentTimeMillis() - throttleWindowStart
                                    if (expectedMs > actualMs) {
                                        delay((expectedMs - actualMs).coerceAtMost(500L))
                                    }
                                    if (actualMs >= 1000L) {
                                        throttleWindowStart = System.currentTimeMillis()
                                        throttleBytes = 0L
                                    }
                                }

                                val now = System.currentTimeMillis()
                                val elapsed = now - lastTickTime
                                if (elapsed >= 450L && taskId !in pausedIds) {
                                    val speed = (bytesSinceLastTick * 1000L) / elapsed.coerceAtLeast(1L)
                                    val progress = if (totalBytes > 0L) {
                                        (totalRead.toFloat() / totalBytes).coerceIn(0f, 1f)
                                    } else 0f

                                    DownloadRepository.updateTask(
                                        id = taskId,
                                        progress = progress,
                                        downloadedBytes = totalRead,
                                        totalSizeText = totalText,
                                        speedBytesPerSec = speed,
                                        status = TransferStatus.DOWNLOADING,
                                        statusMessage = (if (isResumed) "Resumed • " else "Downloading • ") + formatBytes(totalRead)
                                    )
                                    updateNotification(
                                        title = fileName,
                                        text = "${(progress * 100).toInt()}% • ${formatBytes(speed)}/s"
                                    )
                                    lastTickTime = now
                                    bytesSinceLastTick = 0L
                                }
                            }
                        }
                    }

                    if (taskId !in pausedIds) {
                        val exported = publishToDownloads(this@DownloadService, partialFile, fileName)
                        if (exported) {
                            partialFile.delete()
                        }
                        DownloadRepository.updateTask(
                            id = taskId,
                            progress = 1f,
                            downloadedBytes = if (totalBytes > 0L) totalBytes else partialFile.length(),
                            totalSizeText = totalText,
                            speedBytesPerSec = 0L,
                            status = TransferStatus.COMPLETED,
                            statusMessage = if (exported) "Completed" else "Saved privately"
                        )
                        BynoxSettingsStore.saveTasks(this@DownloadService, DownloadRepository.downloads.value)
                    }
                }
            } catch (_: kotlinx.coroutines.CancellationException) {
                // Paused intentionally — partial file kept for resume / relink.
            } catch (e: Exception) {
                if (taskId !in pausedIds) {
                    DownloadRepository.updateTask(
                        id = taskId,
                        speedBytesPerSec = 0L,
                        status = TransferStatus.ERROR,
                        statusMessage = e.localizedMessage ?: "Connection interrupted"
                    )
                    BynoxSettingsStore.saveTasks(this@DownloadService, DownloadRepository.downloads.value)
                }
            } finally {
                activeJobs.remove(taskId)
                stopIfIdle()
            }
        }
        activeJobs[taskId] = job
    }

    private fun publishToDownloads(context: Context, source: File, fileName: String): Boolean {
        return runCatching {
            val out: OutputStream? = createDownloadOutputStream(context, fileName)
            if (out == null) return false
            out.use { output ->
                FileInputStream(source).use { input ->
                    input.copyTo(output, bufferSize = 32 * 1024)
                }
            }
            true
        }.getOrDefault(false)
    }

    private fun stopIfIdle() {
        if (activeJobs.isEmpty()) {
            ServiceCompat.stopForeground(this, ServiceCompat.STOP_FOREGROUND_REMOVE)
            stopSelf()
        }
    }

    private fun createNotificationChannel() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            val channel = NotificationChannel(
                CHANNEL_ID,
                "Bynox Downloads",
                NotificationManager.IMPORTANCE_LOW
            )
            val manager = getSystemService(NotificationManager::class.java)
            manager.createNotificationChannel(channel)
        }
    }

    private fun buildNotification(title: String, text: String): Notification {
        return NotificationCompat.Builder(this, CHANNEL_ID)
            .setContentTitle(title)
            .setContentText(text)
            .setSmallIcon(android.R.drawable.stat_sys_download)
            .setOngoing(true)
            .build()
    }

    private fun updateNotification(title: String, text: String) {
        val manager = getSystemService(NotificationManager::class.java)
        manager.notify(NOTIFICATION_ID, buildNotification(title, text))
    }

    private fun createDownloadOutputStream(context: Context, fileName: String): OutputStream? {
        return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            val values = ContentValues().apply {
                put(MediaStore.Downloads.DISPLAY_NAME, fileName)
                put(MediaStore.Downloads.RELATIVE_PATH, Environment.DIRECTORY_DOWNLOADS)
            }
            val uri = context.contentResolver.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, values)
            uri?.let { context.contentResolver.openOutputStream(it) }
        } else {
            val dir = Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_DOWNLOADS)
            FileOutputStream(File(dir, fileName))
        }
    }

    override fun onDestroy() {
        serviceScope.cancel()
        super.onDestroy()
    }

    override fun onBind(intent: Intent?): IBinder? = null

    companion object {
        const val CHANNEL_ID = "bynox_download_channel"
        const val NOTIFICATION_ID = 1001
        const val ACTION_START = "com.badmanlabs.bynox.START_DOWNLOAD"
        const val ACTION_PAUSE = "com.badmanlabs.bynox.PAUSE_DOWNLOAD"
        const val EXTRA_TASK_ID = "extra_task_id"
        const val EXTRA_URL = "extra_url"
        const val EXTRA_FILE_NAME = "extra_file_name"
    }
}