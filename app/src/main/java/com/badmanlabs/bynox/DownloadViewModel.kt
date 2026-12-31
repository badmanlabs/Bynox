package com.badmanlabs.bynox

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Environment
import androidx.core.content.ContextCompat
import androidx.lifecycle.ViewModel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import java.io.File
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

enum class TransferStatus {
    DOWNLOADING,
    SEEDING,
    PAUSED,
    COMPLETED,
    ERROR
}

enum class TransferDiagnostic {
    NONE,
    EXPIRED_LINK,
    STORAGE_ERROR,
    SCOPED_STORAGE,
    NETWORK_OFFLINE,
    WAITING_WIFI,
    WAITING_CHARGING,
    RETRYING,
    HTTP_ERROR
}

data class DownloadTask(
    val id: Long,
    val fileName: String,
    val url: String,
    val isTorrent: Boolean = false,
    val progress: Float = 0f,
    val downloadedBytes: Long = 0L,
    val totalBytes: Long = -1L,
    val totalSizeText: String = "--",
    val speedBytesPerSec: Long = 0L,
    val uploadBytesPerSec: Long = 0L,
    val avgSpeedBytesPerSec: Long = 0L,
    val elapsedSeconds: Long = 0L,
    val connectionsCount: Int = 1,
    val savedPathText: String = "Download/Bynox",
    val startedAtText: String = "",
    val speedLimitBytesPerSec: Long = 0L,
    val status: TransferStatus = TransferStatus.DOWNLOADING,
    val statusMessage: String = "Connecting...",
    val diagnostic: TransferDiagnostic = TransferDiagnostic.NONE,
    val errorHint: String = "",
    val retryCount: Int = 0
)

object DownloadRepository {
    private val _downloads = MutableStateFlow<List<DownloadTask>>(emptyList())
    val downloads: StateFlow<List<DownloadTask>> = _downloads.asStateFlow()

    fun addTask(task: DownloadTask) {
        _downloads.update { listOf(task) + it }
    }

    fun replaceAllTasks(tasks: List<DownloadTask>) {
        _downloads.value = tasks
    }

    fun updateTask(
        id: Long,
        progress: Float? = null,
        downloadedBytes: Long? = null,
        totalBytes: Long? = null,
        totalSizeText: String? = null,
        speedBytesPerSec: Long? = null,
        uploadBytesPerSec: Long? = null,
        avgSpeedBytesPerSec: Long? = null,
        elapsedSeconds: Long? = null,
        connectionsCount: Int? = null,
        speedLimitBytesPerSec: Long? = null,
        url: String? = null,
        status: TransferStatus? = null,
        statusMessage: String? = null,
        diagnostic: TransferDiagnostic? = null,
        errorHint: String? = null,
        retryCount: Int? = null
    ) {
        _downloads.update { list ->
            list.map { task ->
                if (task.id == id) {
                    task.copy(
                        progress = progress ?: task.progress,
                        downloadedBytes = downloadedBytes ?: task.downloadedBytes,
                        totalBytes = totalBytes ?: task.totalBytes,
                        totalSizeText = totalSizeText ?: task.totalSizeText,
                        speedBytesPerSec = speedBytesPerSec ?: task.speedBytesPerSec,
                        uploadBytesPerSec = uploadBytesPerSec ?: task.uploadBytesPerSec,
                        avgSpeedBytesPerSec = avgSpeedBytesPerSec ?: task.avgSpeedBytesPerSec,
                        elapsedSeconds = elapsedSeconds ?: task.elapsedSeconds,
                        connectionsCount = connectionsCount ?: task.connectionsCount,
                        speedLimitBytesPerSec = speedLimitBytesPerSec ?: task.speedLimitBytesPerSec,
                        url = url ?: task.url,
                        status = status ?: task.status,
                        statusMessage = statusMessage ?: task.statusMessage,
                        diagnostic = diagnostic ?: task.diagnostic,
                        errorHint = errorHint ?: task.errorHint,
                        retryCount = retryCount ?: task.retryCount
                    )
                } else task
            }
        }
    }

    fun removeTasks(ids: Set<Long>, deleteFiles: Boolean) {
        if (deleteFiles) {
            val targets = _downloads.value.filter { it.id in ids }
            val downloadsDir = Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_DOWNLOADS)
            targets.forEach { task ->
                val candidate = File(downloadsDir, task.fileName)
                if (candidate.exists()) {
                    candidate.delete()
                }
            }
        }
        _downloads.update { list -> list.filterNot { it.id in ids } }
    }
}

class DownloadViewModel : ViewModel() {

    val downloads: StateFlow<List<DownloadTask>> = DownloadRepository.downloads

    fun buildPreviewTask(input: String, overrideName: String? = null): DownloadTask? {
        val cleanInput = input.trim()
        if (cleanInput.isBlank()) return null

        val isTorrent = cleanInput.startsWith("magnet:", ignoreCase = true) ||
                cleanInput.endsWith(".torrent", ignoreCase = true)

        val derivedName = if (isTorrent) {
            extractMagnetName(cleanInput) ?: "Torrent_${System.currentTimeMillis()}"
        } else {
            cleanInput.substringAfterLast("/").substringBefore("?")
                .ifBlank { "file_${System.currentTimeMillis()}.bin" }
        }

        val finalName = overrideName?.trim().takeUnless { it.isNullOrBlank() } ?: derivedName
        val formattedTime = SimpleDateFormat("dd MMM yyyy, hh:mm a", Locale.US).format(Date())

        return DownloadTask(
            id = System.currentTimeMillis(),
            fileName = finalName,
            url = cleanInput,
            isTorrent = isTorrent,
            totalSizeText = if (isTorrent) "Metadata pending" else "Detecting...",
            connectionsCount = if (isTorrent) 0 else 1,
            savedPathText = if (isTorrent) "Download/Bynox/Torrents" else "Download/Bynox",
            startedAtText = formattedTime,
            status = TransferStatus.DOWNLOADING,
            statusMessage = if (isTorrent) "Ready for libtorrent4j" else "Ready to start"
        )
    }

    fun ensureLoaded(context: Context) {
        BynoxSettingsStore.init(context)
        if (DownloadRepository.downloads.value.isEmpty()) {
            val restored = BynoxSettingsStore.loadTasks(context)
            restored.reversed().forEach { DownloadRepository.addTask(it) }
        }
    }

    fun startTransfer(context: Context, task: DownloadTask) {
        val defaultLimitBps = BynoxSettingsStore.prefs.value.defaultSpeedLimitKbps * 1024L
        val prepared = task.copy(
            speedLimitBytesPerSec = if (task.speedLimitBytesPerSec > 0L) task.speedLimitBytesPerSec else defaultLimitBps,
            status = if (task.isTorrent) TransferStatus.PAUSED else TransferStatus.DOWNLOADING,
            statusMessage = if (task.isTorrent) {
                if (BynoxNative.isLoaded) "Queued in Bynox Rust core" else "Build native libbynox_core.so for live P2P"
            } else "Starting in background..."
        )
        DownloadRepository.addTask(prepared)
        BynoxNative.addTask(prepared.url, prepared.savedPathText, prepared.fileName)
        BynoxSettingsStore.saveTasks(context, DownloadRepository.downloads.value)
        if (!prepared.isTorrent) {
            sendStartService(context, prepared.id, prepared.url, prepared.fileName)
        }
    }

    fun startFromTorrentUri(context: Context, uri: Uri) {
        val fileName = uri.lastPathSegment?.substringAfterLast("/") ?: "torrent_${System.currentTimeMillis()}.torrent"
        val task = DownloadTask(
            id = System.currentTimeMillis(),
            fileName = fileName,
            url = uri.toString(),
            isTorrent = true,
            totalSizeText = ".torrent file",
            savedPathText = "Download/Bynox/Torrents",
            startedAtText = SimpleDateFormat("dd MMM yyyy, hh:mm a", Locale.US).format(Date()),
            status = TransferStatus.PAUSED,
            statusMessage = if (BynoxNative.isLoaded) "Parsed by Bynox Rust core" else "Queued (.torrent ready for librqbit)"
        )
        DownloadRepository.addTask(task)
        BynoxNative.addTask(task.url, task.savedPathText, task.fileName)
        BynoxSettingsStore.saveTasks(context, DownloadRepository.downloads.value)
    }

    fun pauseTask(context: Context, task: DownloadTask) {
        if (task.isTorrent) {
            BynoxNative.togglePauseOrRetry(task.id)
            DownloadRepository.updateTask(
                id = task.id,
                status = TransferStatus.PAUSED,
                statusMessage = "Paused",
                speedBytesPerSec = 0L,
                uploadBytesPerSec = 0L
            )
            BynoxSettingsStore.saveTasks(context, DownloadRepository.downloads.value)
            return
        }
        val intent = Intent(context, DownloadService::class.java).apply {
            action = DownloadService.ACTION_PAUSE
            putExtra(DownloadService.EXTRA_TASK_ID, task.id)
        }
        context.startService(intent)
    }

    fun resumeOrRetryTask(context: Context, task: DownloadTask) {
        if (task.isTorrent) {
            BynoxNative.togglePauseOrRetry(task.id)
            DownloadRepository.updateTask(
                id = task.id,
                status = TransferStatus.DOWNLOADING,
                statusMessage = if (BynoxNative.isLoaded) "Connecting via Rust torrent core..." else "Waiting for librqbit build..."
            )
            BynoxSettingsStore.saveTasks(context, DownloadRepository.downloads.value)
            return
        }
        val nextRetry = if (task.status == TransferStatus.ERROR) task.retryCount + 1 else task.retryCount
        DownloadRepository.updateTask(
            id = task.id,
            status = TransferStatus.DOWNLOADING,
            statusMessage = if (task.status == TransferStatus.ERROR) "Retrying (#$nextRetry)..." else "Resuming...",
            diagnostic = if (task.status == TransferStatus.ERROR) TransferDiagnostic.RETRYING else TransferDiagnostic.NONE,
            errorHint = "",
            retryCount = nextRetry,
            speedBytesPerSec = 0L
        )
        sendStartService(context, task.id, task.url, task.fileName)
    }

    fun togglePauseOrRetry(context: Context, task: DownloadTask) {
        when (task.status) {
            TransferStatus.DOWNLOADING, TransferStatus.SEEDING -> pauseTask(context, task)
            TransferStatus.PAUSED, TransferStatus.ERROR -> resumeOrRetryTask(context, task)
            TransferStatus.COMPLETED -> Unit
        }
    }

    fun pauseSelected(context: Context, ids: Set<Long>) {
        downloads.value.filter { it.id in ids }.forEach { pauseTask(context, it) }
    }

    fun resumeSelected(context: Context, ids: Set<Long>) {
        downloads.value.filter { it.id in ids }.forEach { resumeOrRetryTask(context, it) }
    }

    fun removeSelected(ids: Set<Long>, deleteFiles: Boolean) {
        DownloadRepository.removeTasks(ids, deleteFiles)
    }

    fun updateTaskLink(id: Long, newUrl: String) {
        val clean = newUrl.trim()
        if (clean.isNotBlank()) {
            BynoxNative.updateTaskLink(id, clean)
            DownloadRepository.updateTask(
                id = id,
                url = clean,
                statusMessage = "Link updated • tap play to resume",
                diagnostic = TransferDiagnostic.NONE,
                errorHint = ""
            )
        }
    }

    fun updateSpeedLimit(id: Long, limitBytesPerSec: Long) {
        BynoxNative.updateSpeedLimit(id, limitBytesPerSec)
        DownloadRepository.updateTask(id = id, speedLimitBytesPerSec = limitBytesPerSec)
    }

    private fun sendStartService(context: Context, taskId: Long, url: String, fileName: String) {
        val intent = Intent(context, DownloadService::class.java).apply {
            action = DownloadService.ACTION_START
            putExtra(DownloadService.EXTRA_TASK_ID, taskId)
            putExtra(DownloadService.EXTRA_URL, url)
            putExtra(DownloadService.EXTRA_FILE_NAME, fileName)
        }
        ContextCompat.startForegroundService(context, intent)
    }

    private fun extractMagnetName(magnet: String): String? {
        val dnPart = magnet.substringAfter("dn=", missingDelimiterValue = "")
            .substringBefore("&")
        return if (dnPart.isNotBlank()) {
            java.net.URLDecoder.decode(dnPart, "UTF-8")
        } else null
    }
}

fun formatBytes(bytes: Long): String {
    if (bytes <= 0L) return "0 B"
    val kb = 1024.0
    val mb = kb * 1024.0
    val gb = mb * 1024.0
    return when {
        bytes >= gb -> String.format(Locale.US, "%.2f GB", bytes / gb)
        bytes >= mb -> String.format(Locale.US, "%.2f MB", bytes / mb)
        bytes >= kb -> String.format(Locale.US, "%.1f KB", bytes / kb)
        else -> "$bytes B"
    }
}

fun formatEta(task: DownloadTask): String {
    if (task.status != TransferStatus.DOWNLOADING || task.speedBytesPerSec <= 0L || task.totalBytes <= 0L) {
        return "—"
    }
    val remaining = (task.totalBytes - task.downloadedBytes).coerceAtLeast(0L)
    if (remaining == 0L) return "0s"
    val secs = remaining / task.speedBytesPerSec
    return when {
        secs >= 3600L -> "${secs / 3600L}h ${(secs % 3600L) / 60L}m"
        secs >= 60L -> "${secs / 60L}m ${secs % 60L}s"
        else -> "${secs}s"
    }
}