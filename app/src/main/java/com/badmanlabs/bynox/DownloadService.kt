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
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.launch
import okhttp3.OkHttpClient
import okhttp3.Request
import java.io.File
import java.io.FileOutputStream
import java.io.OutputStream
import java.util.concurrent.TimeUnit

class DownloadService : Service() {

    private val serviceScope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private val client = OkHttpClient.Builder()
        .connectTimeout(30, TimeUnit.SECONDS)
        .readTimeout(60, TimeUnit.SECONDS)
        .writeTimeout(60, TimeUnit.SECONDS)
        .build()

    private val activeJobs = mutableMapOf<Long, Job>()
    private val pausedIds = mutableSetOf<Long>()

    override fun onCreate() {
        super.onCreate()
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
                    DownloadRepository.updateTask(
                        id = taskId,
                        status = TransferStatus.PAUSED,
                        statusMessage = "Paused",
                        speedBytesPerSec = 0L
                    )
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
                val request = Request.Builder().url(url).build()
                val response = client.newCall(request).execute()

                if (!response.isSuccessful) {
                    if (taskId !in pausedIds) {
                        DownloadRepository.updateTask(
                            id = taskId,
                            status = TransferStatus.ERROR,
                            statusMessage = "Failed (HTTP ${response.code})",
                            speedBytesPerSec = 0L
                        )
                    }
                    return@launch
                }

                val body = response.body ?: run {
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

                val totalBytes = body.contentLength()
                val totalText = if (totalBytes > 0) formatBytes(totalBytes) else "Unknown size"

                val outputStream = createDownloadOutputStream(this@DownloadService, fileName) ?: run {
                    if (taskId !in pausedIds) {
                        DownloadRepository.updateTask(
                            id = taskId,
                            status = TransferStatus.ERROR,
                            statusMessage = "Storage error",
                            speedBytesPerSec = 0L
                        )
                    }
                    return@launch
                }

                body.byteStream().use { input ->
                    outputStream.use { output ->
                        val buffer = ByteArray(32 * 1024)
                        var bytesRead: Int
                        var totalRead = 0L
                        var lastTickTime = System.currentTimeMillis()
                        var bytesSinceLastTick = 0L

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

                            val now = System.currentTimeMillis()
                            val elapsed = now - lastTickTime
                            if (elapsed >= 500L && taskId !in pausedIds) {
                                val speed = (bytesSinceLastTick * 1000L) / elapsed
                                val progress = if (totalBytes > 0) {
                                    (totalRead.toFloat() / totalBytes).coerceIn(0f, 1f)
                                } else 0f

                                DownloadRepository.updateTask(
                                    id = taskId,
                                    progress = progress,
                                    totalSizeText = totalText,
                                    speedBytesPerSec = speed,
                                    status = TransferStatus.DOWNLOADING,
                                    statusMessage = "Downloading • ${formatBytes(totalRead)}"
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
                    DownloadRepository.updateTask(
                        id = taskId,
                        progress = 1f,
                        totalSizeText = totalText,
                        speedBytesPerSec = 0L,
                        status = TransferStatus.COMPLETED,
                        statusMessage = "Completed"
                    )
                }
            } catch (_: kotlinx.coroutines.CancellationException) {
                // Paused or cancelled intentionally
            } catch (e: Exception) {
                if (taskId !in pausedIds) {
                    DownloadRepository.updateTask(
                        id = taskId,
                        speedBytesPerSec = 0L,
                        status = TransferStatus.ERROR,
                        statusMessage = e.localizedMessage ?: "Connection interrupted"
                    )
                }
            } finally {
                activeJobs.remove(taskId)
                stopIfIdle()
            }
        }
        activeJobs[taskId] = job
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