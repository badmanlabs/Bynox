package com.badmanlabs.bynox

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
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
    private val activeMeta = mutableMapOf<Long, Pair<String, String>>()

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
                    activeMeta[taskId] = url to fileName
                    clearTaskStatusNotification(taskId)
                    promoteToForeground(taskId, fileName, url)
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
                    val task = DownloadRepository.downloads.value.find { it.id == taskId }
                    DownloadRepository.updateTask(
                        id = taskId,
                        status = TransferStatus.PAUSED,
                        statusMessage = "Paused",
                        speedBytesPerSec = 0L
                    )
                    BynoxSettingsStore.saveTasks(this, DownloadRepository.downloads.value)
                    val meta = activeMeta[taskId] ?: task?.let { it.url to it.fileName }
                    if (meta != null) {
                        val pct = ((task?.progress ?: 0f) * 100).toInt().coerceIn(0, 100)
                        showPausedNotification(taskId, meta.second, meta.first, pct)
                    }
                    stopIfIdle()
                }
            }
            ACTION_CANCEL -> {
                val taskId = intent.getLongExtra(EXTRA_TASK_ID, -1L)
                if (taskId != -1L) {
                    pausedIds.add(taskId)
                    activeJobs[taskId]?.cancel()
                    activeJobs.remove(taskId)
                    activeMeta.remove(taskId)
                    File(File(filesDir, "partial"), "$taskId.part").delete()
                    DownloadRepository.updateTask(
                        id = taskId,
                        progress = 0f,
                        downloadedBytes = 0L,
                        speedBytesPerSec = 0L,
                        status = TransferStatus.PAUSED,
                        statusMessage = "Canceled",
                        diagnostic = TransferDiagnostic.NONE,
                        errorHint = ""
                    )
                    BynoxSettingsStore.saveTasks(this, DownloadRepository.downloads.value)
                    clearTaskStatusNotification(taskId)
                    stopIfIdle()
                }
            }
        }
        return START_NOT_STICKY
    }

    private fun promoteToForeground(taskId: Long, fileName: String, url: String) {
        val notification = buildProgressNotification(
            taskId = taskId,
            title = fileName.ifBlank { "Bynox download" },
            text = "Connecting...",
            subText = null,
            percent = 0,
            indeterminate = true,
            url = url
        )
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
            val startedAtMs = System.currentTimeMillis()
            try {
                val prefs = BynoxSettingsStore.prefs.value
                // Pre-start network, Wi-Fi, charging, and storage guards
                if (!BynoxSettingsStore.isNetworkConnected(this@DownloadService)) {
                    DownloadRepository.updateTask(
                        id = taskId,
                        status = TransferStatus.PAUSED,
                        statusMessage = "Offline • waiting for network",
                        diagnostic = TransferDiagnostic.NETWORK_OFFLINE,
                        errorHint = "Reconnect to Wi-Fi or mobile data, then tap retry.",
                        speedBytesPerSec = 0L
                    )
                    BynoxSettingsStore.saveTasks(this@DownloadService, DownloadRepository.downloads.value)
                    return@launch
                }
                if (prefs.wifiOnly && !prefs.boostModeEnabled && !BynoxSettingsStore.isWifiConnected(this@DownloadService)) {
                    DownloadRepository.updateTask(
                        id = taskId,
                        status = TransferStatus.PAUSED,
                        statusMessage = "Waiting for Wi-Fi",
                        diagnostic = TransferDiagnostic.WAITING_WIFI,
                        errorHint = "Connect to Wi-Fi, or disable Wi-Fi only in Settings.",
                        speedBytesPerSec = 0L
                    )
                    BynoxSettingsStore.saveTasks(this@DownloadService, DownloadRepository.downloads.value)
                    return@launch
                }
                if (prefs.chargingOnly && !BynoxSettingsStore.isCharging(this@DownloadService)) {
                    DownloadRepository.updateTask(
                        id = taskId,
                        status = TransferStatus.PAUSED,
                        statusMessage = "Waiting for charger",
                        diagnostic = TransferDiagnostic.WAITING_CHARGING,
                        errorHint = "Plug in your device, or turn off Charging only in Settings.",
                        speedBytesPerSec = 0L
                    )
                    BynoxSettingsStore.saveTasks(this@DownloadService, DownloadRepository.downloads.value)
                    return@launch
                }
                val freeBytes = BynoxSettingsStore.availableStorageBytes(this@DownloadService)
                val minReserveBytes = 50L * 1024L * 1024L
                if (freeBytes in 0L until minReserveBytes) {
                    DownloadRepository.updateTask(
                        id = taskId,
                        status = TransferStatus.ERROR,
                        statusMessage = "Low storage (${formatBytes(freeBytes)} free)",
                        diagnostic = TransferDiagnostic.STORAGE_ERROR,
                        errorHint = "Free up at least 50 MB on internal storage and retry.",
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
                    .header("User-Agent", "Bynox/0.3 (Android; Rust-Core)")
                if (existingBytes > 0L) {
                    requestBuilder.header("Range", "bytes=$existingBytes-")
                }

                val response = client.newCall(requestBuilder.build()).execute()
                response.use { resp ->
                    if (!resp.isSuccessful && resp.code != 206 && resp.code != 416) {
                        if (taskId !in pausedIds) {
                            val (diag, msg, hint) = classifyHttpError(resp.code)
                            DownloadRepository.updateTask(
                                id = taskId,
                                status = TransferStatus.ERROR,
                                statusMessage = msg,
                                diagnostic = diag,
                                errorHint = hint,
                                speedBytesPerSec = 0L
                            )
                            BynoxSettingsStore.saveTasks(this@DownloadService, DownloadRepository.downloads.value)
                        }
                        return@launch
                    }

                    if (resp.code == 416) {
                        val existingLen = if (partialFile.exists()) partialFile.length() else 0L
                        val exported = partialFile.exists() && publishToDownloads(this@DownloadService, partialFile, fileName)
                        if (exported) {
                            partialFile.delete()
                            DownloadRepository.updateTask(
                                id = taskId,
                                progress = 1f,
                                downloadedBytes = existingLen,
                                totalBytes = existingLen,
                                totalSizeText = if (existingLen > 0L) formatBytes(existingLen) else "Completed",
                                status = TransferStatus.COMPLETED,
                                statusMessage = "Completed",
                                diagnostic = TransferDiagnostic.NONE,
                                errorHint = "",
                                speedBytesPerSec = 0L
                            )
                        } else {
                            DownloadRepository.updateTask(
                                id = taskId,
                                status = TransferStatus.ERROR,
                                statusMessage = "Link range mismatch (HTTP 416)",
                                diagnostic = TransferDiagnostic.EXPIRED_LINK,
                                errorHint = "Server file may have changed. Replace the link or restart.",
                                speedBytesPerSec = 0L
                            )
                        }
                        BynoxSettingsStore.saveTasks(this@DownloadService, DownloadRepository.downloads.value)
                        return@launch
                    }

                    val body = resp.body ?: run {
                        if (taskId !in pausedIds) {
                            DownloadRepository.updateTask(
                                id = taskId,
                                status = TransferStatus.ERROR,
                                statusMessage = "Empty server response",
                                diagnostic = TransferDiagnostic.HTTP_ERROR,
                                errorHint = "The server returned no content. Tap retry or replace the link.",
                                speedBytesPerSec = 0L
                            )
                            BynoxSettingsStore.saveTasks(this@DownloadService, DownloadRepository.downloads.value)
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

                    val remainingNeeded = if (totalBytes > 0L) (totalBytes - existingBytes).coerceAtLeast(0L) else -1L
                    if (freeBytes > 0L && remainingNeeded > freeBytes) {
                        DownloadRepository.updateTask(
                            id = taskId,
                            totalBytes = totalBytes,
                            totalSizeText = formatBytes(totalBytes),
                            status = TransferStatus.ERROR,
                            statusMessage = "Insufficient storage (${formatBytes(freeBytes)} free)",
                            diagnostic = TransferDiagnostic.STORAGE_ERROR,
                            errorHint = "Need ${formatBytes(remainingNeeded)} free to finish this file.",
                            speedBytesPerSec = 0L
                        )
                        BynoxSettingsStore.saveTasks(this@DownloadService, DownloadRepository.downloads.value)
                        return@launch
                    }

                    val totalText = if (totalBytes > 0L) formatBytes(totalBytes) else "Unknown size"
                    val startOffset = if (isResumed) existingBytes else 0L

                    // If server ignored Range (200 OK), restart cleanly from 0.
                    FileOutputStream(partialFile, isResumed).use { output ->
                        body.byteStream().use { input ->
                            val buffer = ByteArray(32 * 1024)
                            var bytesRead: Int
                            var totalRead = startOffset
                            var sessionBytes = 0L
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
                                sessionBytes += bytesRead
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
                                    val totalElapsedSec = ((now - startedAtMs) / 1000L).coerceAtLeast(1L)
                                    val avgSpeed = sessionBytes / totalElapsedSec
                                    val progress = if (totalBytes > 0L) {
                                        (totalRead.toFloat() / totalBytes).coerceIn(0f, 1f)
                                    } else 0f

                                    DownloadRepository.updateTask(
                                        id = taskId,
                                        progress = progress,
                                        downloadedBytes = totalRead,
                                        totalBytes = totalBytes,
                                        totalSizeText = totalText,
                                        speedBytesPerSec = speed,
                                        avgSpeedBytesPerSec = avgSpeed,
                                        elapsedSeconds = totalElapsedSec,
                                        status = TransferStatus.DOWNLOADING,
                                        statusMessage = (if (isResumed) "Resumed • " else "Downloading • ") + formatBytes(totalRead),
                                        diagnostic = TransferDiagnostic.NONE,
                                        errorHint = ""
                                    )
                                    val percent = (progress * 100).toInt().coerceIn(0, 100)
                                    val etaPart = if (totalBytes > 0L && speed > 0L) {
                                        val remSecs = ((totalBytes - totalRead).coerceAtLeast(0L)) / speed
                                        " • ETA " + when {
                                            remSecs >= 3600L -> "${remSecs / 3600L}h ${(remSecs % 3600L) / 60L}m"
                                            remSecs >= 60L -> "${remSecs / 60L}m ${remSecs % 60L}s"
                                            else -> "${remSecs}s"
                                        }
                                    } else ""
                                    updateNotification(
                                        taskId = taskId,
                                        title = fileName,
                                        text = if (totalBytes > 0L) {
                                            "$percent% • ${formatBytes(speed)}/s$etaPart"
                                        } else {
                                            "${formatBytes(totalRead)} • ${formatBytes(speed)}/s"
                                        },
                                        subText = if (totalBytes > 0L) "${formatBytes(totalRead)} / $totalText" else totalText,
                                        percent = percent,
                                        indeterminate = totalBytes <= 0L,
                                        url = url
                                    )
                                    lastTickTime = now
                                    bytesSinceLastTick = 0L
                                }
                            }
                        }
                    }

                    if (taskId !in pausedIds) {
                        val finalSize = partialFile.length()
                        val exported = publishToDownloads(this@DownloadService, partialFile, fileName)
                        if (exported) {
                            partialFile.delete()
                        }
                        DownloadRepository.updateTask(
                            id = taskId,
                            progress = 1f,
                            downloadedBytes = if (totalBytes > 0L) totalBytes else finalSize,
                            totalBytes = if (totalBytes > 0L) totalBytes else finalSize,
                            totalSizeText = if (totalBytes > 0L) totalText else formatBytes(finalSize),
                            speedBytesPerSec = 0L,
                            status = TransferStatus.COMPLETED,
                            statusMessage = if (exported) "Completed" else "Saved privately • export blocked",
                            diagnostic = if (exported) TransferDiagnostic.NONE else TransferDiagnostic.SCOPED_STORAGE,
                            errorHint = if (exported) "" else "Scoped Storage prevented writing to shared Downloads. File is kept safe inside app storage."
                        )
                        BynoxSettingsStore.saveTasks(this@DownloadService, DownloadRepository.downloads.value)
                        showCompletedNotification(
                            taskId = taskId,
                            fileName = fileName,
                            sizeText = if (totalBytes > 0L) totalText else formatBytes(finalSize),
                            exported = exported
                        )
                        activeMeta.remove(taskId)
                    }
                }
            } catch (_: kotlinx.coroutines.CancellationException) {
                // Paused intentionally — partial file kept for resume / relink.
            } catch (e: java.io.IOException) {
                if (taskId !in pausedIds) {
                    val isSpace = e.message?.contains("ENOSPC", ignoreCase = true) == true ||
                        e.message?.contains("No space", ignoreCase = true) == true
                    val isDns = e is java.net.UnknownHostException
                    val isTimeout = e is java.net.SocketTimeoutException
                    val diag = when {
                        isSpace -> TransferDiagnostic.STORAGE_ERROR
                        isDns -> TransferDiagnostic.NETWORK_OFFLINE
                        else -> TransferDiagnostic.RETRYING
                    }
                    val msg = when {
                        isSpace -> "Storage full while writing"
                        isDns -> "Host unreachable • check connection"
                        isTimeout -> "Connection timed out • retry ready"
                        else -> e.localizedMessage?.take(60) ?: "Connection interrupted"
                    }
                    val hint = when {
                        isSpace -> "Free up space on internal storage and tap retry to resume."
                        isDns -> "Verify your internet connection or DNS, then retry."
                        else -> "Partial progress is saved. Tap retry to resume from where it stopped."
                    }
                    DownloadRepository.updateTask(
                        id = taskId,
                        speedBytesPerSec = 0L,
                        status = TransferStatus.ERROR,
                        statusMessage = msg,
                        diagnostic = diag,
                        errorHint = hint
                    )
                    BynoxSettingsStore.saveTasks(this@DownloadService, DownloadRepository.downloads.value)
                }
            } catch (e: Exception) {
                if (taskId !in pausedIds) {
                    DownloadRepository.updateTask(
                        id = taskId,
                        speedBytesPerSec = 0L,
                        status = TransferStatus.ERROR,
                        statusMessage = e.localizedMessage?.take(60) ?: "Transfer failed",
                        diagnostic = TransferDiagnostic.HTTP_ERROR,
                        errorHint = "Partial file is preserved if supported. Tap retry or update the link."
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

    private fun classifyHttpError(code: Int): Triple<TransferDiagnostic, String, String> = when (code) {
        401, 403, 410 -> Triple(
            TransferDiagnostic.EXPIRED_LINK,
            "Link expired (HTTP $code)",
            "Signed link expired or forbidden. Tap 'Change' on the link below to swap in a fresh URL."
        )
        404 -> Triple(
            TransferDiagnostic.EXPIRED_LINK,
            "File not found (HTTP 404)",
            "The file was moved or removed on the server. Replace the URL to continue."
        )
        429 -> Triple(
            TransferDiagnostic.RETRYING,
            "Rate limited (HTTP 429)",
            "Server asked to slow down. Wait briefly and tap retry."
        )
        in 500..599 -> Triple(
            TransferDiagnostic.RETRYING,
            "Server error (HTTP $code)",
            "Temporary server outage. Partial progress is safe — retry in a moment."
        )
        else -> Triple(
            TransferDiagnostic.HTTP_ERROR,
            "Failed (HTTP $code)",
            "Unexpected response from server. Tap retry or verify the download URL."
        )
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

    private fun buildProgressNotification(
        taskId: Long,
        title: String,
        text: String,
        subText: String?,
        percent: Int,
        indeterminate: Boolean,
        url: String
    ): Notification {
        val openIntent = Intent(this, MainActivity::class.java).apply {
            flags = Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP
        }
        val contentPending = PendingIntent.getActivity(
            this,
            0,
            openIntent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        )
        val pauseIntent = Intent(this, DownloadService::class.java).apply {
            action = ACTION_PAUSE
            putExtra(EXTRA_TASK_ID, taskId)
        }
        val pausePending = PendingIntent.getService(
            this,
            ((taskId and 0xFFFF) * 4 + 1).toInt(),
            pauseIntent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        )
        val cancelIntent = Intent(this, DownloadService::class.java).apply {
            action = ACTION_CANCEL
            putExtra(EXTRA_TASK_ID, taskId)
        }
        val cancelPending = PendingIntent.getService(
            this,
            ((taskId and 0xFFFF) * 4 + 2).toInt(),
            cancelIntent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        )

        return NotificationCompat.Builder(this, CHANNEL_ID)
            .setContentTitle(title)
            .setContentText(text)
            .apply { if (!subText.isNullOrBlank()) setSubText(subText) }
            .setSmallIcon(android.R.drawable.stat_sys_download)
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setSilent(true)
            .setProgress(100, percent.coerceIn(0, 100), indeterminate)
            .setContentIntent(contentPending)
            .addAction(android.R.drawable.ic_media_pause, "Pause", pausePending)
            .addAction(android.R.drawable.ic_menu_close_clear_cancel, "Cancel", cancelPending)
            .build()
    }

    private fun updateNotification(
        taskId: Long,
        title: String,
        text: String,
        subText: String?,
        percent: Int,
        indeterminate: Boolean,
        url: String
    ) {
        val manager = getSystemService(NotificationManager::class.java)
        manager.notify(
            NOTIFICATION_ID,
            buildProgressNotification(taskId, title, text, subText, percent, indeterminate, url)
        )
    }

    private fun showPausedNotification(taskId: Long, fileName: String, url: String, percent: Int) {
        val resumeIntent = Intent(this, DownloadService::class.java).apply {
            action = ACTION_START
            putExtra(EXTRA_TASK_ID, taskId)
            putExtra(EXTRA_URL, url)
            putExtra(EXTRA_FILE_NAME, fileName)
        }
        val resumePending = PendingIntent.getService(
            this,
            ((taskId and 0xFFFF) * 4 + 3).toInt(),
            resumeIntent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        )
        val cancelIntent = Intent(this, DownloadService::class.java).apply {
            action = ACTION_CANCEL
            putExtra(EXTRA_TASK_ID, taskId)
        }
        val cancelPending = PendingIntent.getService(
            this,
            ((taskId and 0xFFFF) * 4 + 2).toInt(),
            cancelIntent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        )
        val notification = NotificationCompat.Builder(this, CHANNEL_ID)
            .setContentTitle(fileName)
            .setContentText("Paused at $percent%")
            .setSmallIcon(android.R.drawable.ic_media_pause)
            .setOngoing(false)
            .setAutoCancel(true)
            .setProgress(100, percent.coerceIn(0, 100), false)
            .addAction(android.R.drawable.ic_media_play, "Resume", resumePending)
            .addAction(android.R.drawable.ic_menu_close_clear_cancel, "Cancel", cancelPending)
            .build()
        getSystemService(NotificationManager::class.java).notify(statusNotificationId(taskId), notification)
    }

    private fun showCompletedNotification(taskId: Long, fileName: String, sizeText: String, exported: Boolean) {
        val notification = NotificationCompat.Builder(this, CHANNEL_ID)
            .setContentTitle(fileName)
            .setContentText(if (exported) "Completed • $sizeText" else "Saved privately • $sizeText")
            .setSmallIcon(android.R.drawable.stat_sys_download_done)
            .setOngoing(false)
            .setAutoCancel(true)
            .setProgress(0, 0, false)
            .build()
        getSystemService(NotificationManager::class.java).notify(statusNotificationId(taskId), notification)
    }

    private fun clearTaskStatusNotification(taskId: Long) {
        getSystemService(NotificationManager::class.java).cancel(statusNotificationId(taskId))
    }

    private fun statusNotificationId(taskId: Long): Int =
        STATUS_NOTIFICATION_BASE + ((taskId and 0x3FFL).toInt())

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
        const val STATUS_NOTIFICATION_BASE = 2000
        const val ACTION_START = "com.badmanlabs.bynox.START_DOWNLOAD"
        const val ACTION_PAUSE = "com.badmanlabs.bynox.PAUSE_DOWNLOAD"
        const val ACTION_CANCEL = "com.badmanlabs.bynox.CANCEL_DOWNLOAD"
        const val EXTRA_TASK_ID = "extra_task_id"
        const val EXTRA_URL = "extra_url"
        const val EXTRA_FILE_NAME = "extra_file_name"
    }
}