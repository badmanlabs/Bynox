package com.badmanlabs.bynox

import android.content.Context
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import org.json.JSONArray
import org.json.JSONObject

enum class BynoxThemeMode(val label: String) {
    OLED("OLED"),
    DIM("Dim"),
    LIGHT("Light")
}

enum class BynoxAccent(
    val label: String,
    val darkHex: Long,
    val lightHex: Long,
    val recommended: Boolean = false
) {
    CYAN("Cyan", 0xFF22D3EE, 0xFF0E7490, recommended = true),
    ROSE("Rose", 0xFFFB7185, 0xFFBE123C, recommended = true),
    VIOLET("Violet", 0xFFA78BFA, 0xFF6D28D9),
    BLUE("Blue", 0xFF60A5FA, 0xFF1D4ED8),
    EMERALD("Emerald", 0xFF34D399, 0xFF047857),
    AMBER("Amber", 0xFFFBBF24, 0xFFB45309)
}

data class SearchProviderItem(
    val id: String,
    val name: String,
    val category: String,
    val urlTemplate: String,
    val enabled: Boolean = true
)

data class RssFeedRule(
    val id: Long,
    val name: String,
    val feedUrl: String,
    val qualityFilter: String = "1080p",
    val enabled: Boolean = true
)

data class BynoxPreferences(
    val themeMode: BynoxThemeMode = BynoxThemeMode.OLED,
    val accent: BynoxAccent = BynoxAccent.CYAN,
    val retroMode: Boolean = false,
    val wifiOnly: Boolean = false,
    val chargingOnly: Boolean = false,
    val boostModeEnabled: Boolean = false,
    val boostMobileLimitMb: Long = 500L,
    val defaultSpeedLimitKbps: Long = 0L,
    val maxConnections: Int = 4,
    val adblockEnabled: Boolean = true,
    val blockPopups: Boolean = true,
    val sendGpcHeader: Boolean = true,
    val allowlistedHosts: Set<String> = emptySet(),
    val rssFeeds: List<RssFeedRule> = emptyList(),
    val searchProviders: List<SearchProviderItem> = defaultSearchProviders()
)

fun defaultSearchProviders(): List<SearchProviderItem> = listOf(
    SearchProviderItem(
        id = "archive",
        name = "Internet Archive",
        category = "Video & Files",
        urlTemplate = "https://archive.org/search?query={query}"
    ),
    SearchProviderItem(
        id = "github",
        name = "GitHub Releases",
        category = "Software",
        urlTemplate = "https://github.com/search?q={query}&type=repositories"
    ),
    SearchProviderItem(
        id = "linuxtracker",
        name = "Linux Tracker",
        category = "Torrents",
        urlTemplate = "https://linuxtracker.org/index.php?page=torrents&search={query}"
    ),
    SearchProviderItem(
        id = "nyaa",
        name = "Nyaa",
        category = "Torrents",
        urlTemplate = "https://nyaa.si/?f=0&c=0_0&q={query}"
    ),
    SearchProviderItem(
        id = "opensubtitles",
        name = "OpenSubtitles",
        category = "Subtitles",
        urlTemplate = "https://www.opensubtitles.com/en/search/all/{query}"
    )
)

object BynoxSettingsStore {
    private const val PREFS_NAME = "bynox_prefs"
    private const val KEY_JSON = "settings_json"
    private const val KEY_TASKS_JSON = "tasks_json"

    private val _prefs = MutableStateFlow(BynoxPreferences())
    val prefs: StateFlow<BynoxPreferences> = _prefs.asStateFlow()

    @Volatile
    private var initialized = false

    fun init(context: Context) {
        if (initialized) return
        initialized = true
        val sp = context.applicationContext.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
        val raw = sp.getString(KEY_JSON, null)
        if (!raw.isNullOrBlank()) {
            runCatching { parsePrefsJson(raw) }.onSuccess { _prefs.value = it }
        }
    }

    fun update(context: Context, transform: (BynoxPreferences) -> BynoxPreferences) {
        _prefs.update(transform)
        save(context, _prefs.value)
    }

    private fun save(context: Context, p: BynoxPreferences) {
        val obj = JSONObject().apply {
            put("themeMode", p.themeMode.name)
            put("accent", p.accent.name)
            put("retroMode", p.retroMode)
            put("wifiOnly", p.wifiOnly)
            put("chargingOnly", p.chargingOnly)
            put("boostModeEnabled", p.boostModeEnabled)
            put("boostMobileLimitMb", p.boostMobileLimitMb)
            put("defaultSpeedLimitKbps", p.defaultSpeedLimitKbps)
            put("maxConnections", p.maxConnections)
            put("adblockEnabled", p.adblockEnabled)
            put("blockPopups", p.blockPopups)
            put("sendGpcHeader", p.sendGpcHeader)
            put("allowlistedHosts", JSONArray(p.allowlistedHosts.toList()))
            put("rssFeeds", JSONArray().apply {
                p.rssFeeds.forEach { f ->
                    put(JSONObject().apply {
                        put("id", f.id)
                        put("name", f.name)
                        put("feedUrl", f.feedUrl)
                        put("qualityFilter", f.qualityFilter)
                        put("enabled", f.enabled)
                    })
                }
            })
        }
        context.applicationContext
            .getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
            .edit()
            .putString(KEY_JSON, obj.toString())
            .apply()
    }

    private fun parsePrefsJson(raw: String): BynoxPreferences {
        val obj = JSONObject(raw)
        val mode = runCatching {
            BynoxThemeMode.valueOf(obj.optString("themeMode", BynoxThemeMode.OLED.name))
        }.getOrDefault(BynoxThemeMode.OLED)
        val accent = runCatching {
            BynoxAccent.valueOf(obj.optString("accent", BynoxAccent.CYAN.name))
        }.getOrDefault(BynoxAccent.CYAN)
        val allowed = mutableSetOf<String>()
        obj.optJSONArray("allowlistedHosts")?.let { arr ->
            for (i in 0 until arr.length()) {
                val host = arr.optString(i).trim().lowercase()
                if (host.isNotBlank()) allowed.add(host)
            }
        }
        val feeds = mutableListOf<RssFeedRule>()
        obj.optJSONArray("rssFeeds")?.let { arr ->
            for (i in 0 until arr.length()) {
                val f = arr.optJSONObject(i) ?: continue
                val feedUrl = f.optString("feedUrl", "").trim()
                if (feedUrl.isBlank()) continue
                feeds.add(
                    RssFeedRule(
                        id = f.optLong("id", System.currentTimeMillis() + i),
                        name = f.optString("name", "Feed").ifBlank { "Feed" },
                        feedUrl = feedUrl,
                        qualityFilter = f.optString("qualityFilter", "1080p").ifBlank { "1080p" },
                        enabled = f.optBoolean("enabled", true)
                    )
                )
            }
        }
        return BynoxPreferences(
            themeMode = mode,
            accent = accent,
            retroMode = obj.optBoolean("retroMode", false),
            wifiOnly = obj.optBoolean("wifiOnly", false),
            chargingOnly = obj.optBoolean("chargingOnly", false),
            boostModeEnabled = obj.optBoolean("boostModeEnabled", false),
            boostMobileLimitMb = obj.optLong("boostMobileLimitMb", 500L).coerceAtLeast(1L),
            defaultSpeedLimitKbps = obj.optLong("defaultSpeedLimitKbps", 0L).coerceAtLeast(0L),
            maxConnections = obj.optInt("maxConnections", 4).coerceIn(1, 8),
            adblockEnabled = obj.optBoolean("adblockEnabled", true),
            blockPopups = obj.optBoolean("blockPopups", true),
            sendGpcHeader = obj.optBoolean("sendGpcHeader", true),
            allowlistedHosts = allowed,
            rssFeeds = feeds
        )
    }

    data class BackupImportResult(
        val preferences: BynoxPreferences,
        val importedTasks: List<DownloadTask>,
        val mergedTaskCount: Int,
        val skippedTaskCount: Int,
        val appliedSettings: Boolean
    )

    fun exportBackupJson(tasks: List<DownloadTask>): String {
        val p = _prefs.value
        val rustBackup = BynoxNative.exportBackup()
        val tasksArr = JSONArray().apply {
            tasks.forEach { t ->
                put(JSONObject().apply {
                    put("id", t.id)
                    put("fileName", t.fileName)
                    put("url", t.url)
                    put("isTorrent", t.isTorrent)
                    put("progress", t.progress.toDouble())
                    put("downloadedBytes", t.downloadedBytes)
                    put("totalSizeText", t.totalSizeText)
                    put("savedPathText", t.savedPathText)
                    put("startedAtText", t.startedAtText)
                    put("speedLimitBytesPerSec", t.speedLimitBytesPerSec)
                    put("status", t.status.name)
                    put("statusMessage", t.statusMessage)
                })
            }
        }
        return JSONObject().apply {
            put("app", "Bynox")
            put("version", 1)
            put("secretsIncluded", false)
            put("rustEngineActive", BynoxNative.isLoaded)
            if (rustBackup != null) put("rustSnapshot", rustBackup)
            put("themeMode", p.themeMode.name)
            put("accent", p.accent.name)
            put("retroMode", p.retroMode)
            put("wifiOnly", p.wifiOnly)
            put("chargingOnly", p.chargingOnly)
            put("boostModeEnabled", p.boostModeEnabled)
            put("boostMobileLimitMb", p.boostMobileLimitMb)
            put("defaultSpeedLimitKbps", p.defaultSpeedLimitKbps)
            put("maxConnections", p.maxConnections)
            put("adblockEnabled", p.adblockEnabled)
            put("blockPopups", p.blockPopups)
            put("sendGpcHeader", p.sendGpcHeader)
            put("allowlistedHosts", JSONArray(p.allowlistedHosts.toList()))
            put("rssFeeds", JSONArray().apply {
                p.rssFeeds.forEach { f ->
                    put(JSONObject().apply {
                        put("id", f.id)
                        put("name", f.name)
                        put("feedUrl", f.feedUrl)
                        put("qualityFilter", f.qualityFilter)
                        put("enabled", f.enabled)
                    })
                }
            })
            put("tasks", tasksArr)
        }.toString(2)
    }

    /**
     * Parses and validates a Bynox backup JSON string. Intended to be called on Dispatchers.IO.
     * Returns Result.failure with a human-readable message on invalid schema or malformed JSON.
     */
    fun parseBackupJson(rawJson: String, currentPrefs: BynoxPreferences): Result<BackupImportResult> = runCatching {
        val trimmed = rawJson.trim()
        if (trimmed.isEmpty()) throw IllegalArgumentException("Backup file is empty.")
        if (trimmed.length > 10 * 1024 * 1024) {
            throw IllegalArgumentException("Backup file is too large (max 10 MB).")
        }
        val obj = try {
            JSONObject(trimmed)
        } catch (_: Exception) {
            throw IllegalArgumentException("Invalid JSON format.")
        }

        val appName = obj.optString("app", "")
        if (appName != "Bynox") {
            throw IllegalArgumentException("Not a valid Bynox backup file.")
        }
        val version = obj.optInt("version", -1)
        if (version !in 1..1) {
            throw IllegalArgumentException("Unsupported backup version: $version.")
        }
        val tasksArr = obj.optJSONArray("tasks")
            ?: throw IllegalArgumentException("Backup is missing the required 'tasks' list.")

        val themeMode = obj.optString("themeMode", currentPrefs.themeMode.name).let { raw ->
            BynoxThemeMode.entries.firstOrNull { it.name == raw } ?: currentPrefs.themeMode
        }
        val accent = obj.optString("accent", currentPrefs.accent.name).let { raw ->
            BynoxAccent.entries.firstOrNull { it.name == raw } ?: currentPrefs.accent
        }
        val allowedHosts = if (obj.has("allowlistedHosts")) {
            val arr = obj.optJSONArray("allowlistedHosts")
                ?: throw IllegalArgumentException("'allowlistedHosts' must be an array.")
            buildSet {
                for (i in 0 until arr.length()) {
                    val host = arr.optString(i).trim().lowercase()
                    if (host.isNotBlank()) add(host)
                }
            }
        } else currentPrefs.allowlistedHosts

        val rssFeeds = if (obj.has("rssFeeds")) {
            val arr = obj.optJSONArray("rssFeeds")
                ?: throw IllegalArgumentException("'rssFeeds' must be an array.")
            buildList {
                for (i in 0 until arr.length()) {
                    val f = arr.optJSONObject(i) ?: continue
                    val url = f.optString("feedUrl", "").trim()
                    if (url.startsWith("http://", true) || url.startsWith("https://", true)) {
                        add(
                            RssFeedRule(
                                id = f.optLong("id", System.currentTimeMillis() + i),
                                name = f.optString("name", "Feed").ifBlank { "Feed" },
                                feedUrl = url,
                                qualityFilter = f.optString("qualityFilter", "1080p").ifBlank { "1080p" },
                                enabled = f.optBoolean("enabled", true)
                            )
                        )
                    }
                }
            }
        } else currentPrefs.rssFeeds

        val newPrefs = currentPrefs.copy(
            themeMode = themeMode,
            accent = accent,
            retroMode = obj.optBoolean("retroMode", currentPrefs.retroMode),
            wifiOnly = obj.optBoolean("wifiOnly", currentPrefs.wifiOnly),
            chargingOnly = obj.optBoolean("chargingOnly", currentPrefs.chargingOnly),
            boostModeEnabled = obj.optBoolean("boostModeEnabled", currentPrefs.boostModeEnabled),
            boostMobileLimitMb = obj.optLong("boostMobileLimitMb", currentPrefs.boostMobileLimitMb).coerceAtLeast(1L),
            defaultSpeedLimitKbps = obj.optLong("defaultSpeedLimitKbps", currentPrefs.defaultSpeedLimitKbps).coerceAtLeast(0L),
            maxConnections = obj.optInt("maxConnections", currentPrefs.maxConnections).coerceIn(1, 8),
            adblockEnabled = obj.optBoolean("adblockEnabled", currentPrefs.adblockEnabled),
            blockPopups = obj.optBoolean("blockPopups", currentPrefs.blockPopups),
            sendGpcHeader = obj.optBoolean("sendGpcHeader", currentPrefs.sendGpcHeader),
            allowlistedHosts = allowedHosts,
            rssFeeds = rssFeeds
        )

        var skipped = 0
        val parsedTasks = buildList {
            val baseId = System.currentTimeMillis()
            for (i in 0 until tasksArr.length()) {
                val item = tasksArr.optJSONObject(i)
                if (item == null) {
                    skipped++
                    continue
                }
                val url = item.optString("url", "").trim()
                val fileName = item.optString("fileName", "").trim()
                if (url.isBlank() || fileName.isBlank()) {
                    skipped++
                    continue
                }
                val allowedScheme = url.startsWith("http://", true) ||
                    url.startsWith("https://", true) ||
                    url.startsWith("magnet:", true) ||
                    url.startsWith("content://", true)
                if (!allowedScheme) {
                    skipped++
                    continue
                }
                val rawStatus = runCatching {
                    TransferStatus.valueOf(item.optString("status", TransferStatus.PAUSED.name))
                }.getOrDefault(TransferStatus.PAUSED)
                val safeStatus = if (rawStatus == TransferStatus.DOWNLOADING || rawStatus == TransferStatus.SEEDING) {
                    TransferStatus.PAUSED
                } else rawStatus
                val progress = item.optDouble("progress", 0.0).toFloat().let {
                    if (it.isNaN()) 0f else it.coerceIn(0f, 1f)
                }
                add(
                    DownloadTask(
                        id = item.optLong("id", baseId + i),
                        fileName = fileName,
                        url = url,
                        isTorrent = item.optBoolean("isTorrent", url.startsWith("magnet:", true)),
                        progress = progress,
                        downloadedBytes = item.optLong("downloadedBytes", 0L).coerceAtLeast(0L),
                        totalSizeText = item.optString("totalSizeText", "--").ifBlank { "--" },
                        savedPathText = item.optString("savedPathText", "Download/Bynox").ifBlank { "Download/Bynox" },
                        startedAtText = item.optString("startedAtText", ""),
                        speedLimitBytesPerSec = item.optLong("speedLimitBytesPerSec", 0L).coerceAtLeast(0L),
                        status = safeStatus,
                        statusMessage = item.optString(
                            "statusMessage",
                            if (safeStatus == TransferStatus.COMPLETED) "Completed" else "Imported • paused"
                        ).ifBlank { "Imported • paused" }
                    )
                )
            }
        }

        BackupImportResult(
            preferences = newPrefs,
            importedTasks = parsedTasks,
            mergedTaskCount = parsedTasks.size,
            skippedTaskCount = skipped,
            appliedSettings = true
        )
    }

    fun applyImportedBackup(context: Context, result: BackupImportResult, existingTasks: List<DownloadTask>): Pair<List<DownloadTask>, Int> {
        _prefs.value = result.preferences
        save(context, result.preferences)
        val existingKeys = existingTasks.map { it.url to it.fileName }.toMutableSet()
        val existingIds = existingTasks.map { it.id }.toMutableSet()
        val toAdd = mutableListOf<DownloadTask>()
        var nextId = System.currentTimeMillis()
        result.importedTasks.forEach { task ->
            val key = task.url to task.fileName
            if (key in existingKeys) return@forEach
            val uniqueId = if (task.id in existingIds) nextId++ else task.id
            existingIds.add(uniqueId)
            existingKeys.add(key)
            toAdd.add(task.copy(id = uniqueId))
        }
        val merged = toAdd + existingTasks
        saveTasks(context, merged)
        return merged to toAdd.size
    }

    fun saveTasks(context: Context, tasks: List<DownloadTask>) {
        val arr = JSONArray().apply {
            tasks.forEach { t ->
                put(JSONObject().apply {
                    put("id", t.id)
                    put("fileName", t.fileName)
                    put("url", t.url)
                    put("isTorrent", t.isTorrent)
                    put("progress", t.progress.toDouble())
                    put("downloadedBytes", t.downloadedBytes)
                    put("totalBytes", t.totalBytes)
                    put("totalSizeText", t.totalSizeText)
                    put("savedPathText", t.savedPathText)
                    put("startedAtText", t.startedAtText)
                    put("speedLimitBytesPerSec", t.speedLimitBytesPerSec)
                    put("status", if (t.status == TransferStatus.DOWNLOADING) TransferStatus.PAUSED.name else t.status.name)
                    put("statusMessage", if (t.status == TransferStatus.DOWNLOADING) "Paused" else t.statusMessage)
                    put("diagnostic", t.diagnostic.name)
                    put("errorHint", t.errorHint)
                    put("retryCount", t.retryCount)
                })
            }
        }
        context.applicationContext
            .getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
            .edit()
            .putString(KEY_TASKS_JSON, arr.toString())
            .apply()
    }

    fun loadTasks(context: Context): List<DownloadTask> {
        val raw = context.applicationContext
            .getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
            .getString(KEY_TASKS_JSON, null) ?: return emptyList()
        return runCatching {
            val arr = JSONArray(raw)
            buildList {
                for (i in 0 until arr.length()) {
                    val o = arr.getJSONObject(i)
                    val st = runCatching { TransferStatus.valueOf(o.optString("status", "PAUSED")) }
                        .getOrDefault(TransferStatus.PAUSED)
                    val diag = runCatching {
                        TransferDiagnostic.valueOf(o.optString("diagnostic", TransferDiagnostic.NONE.name))
                    }.getOrDefault(TransferDiagnostic.NONE)
                    add(
                        DownloadTask(
                            id = o.getLong("id"),
                            fileName = o.optString("fileName", "file.bin"),
                            url = o.optString("url", ""),
                            isTorrent = o.optBoolean("isTorrent", false),
                            progress = o.optDouble("progress", 0.0).toFloat(),
                            downloadedBytes = o.optLong("downloadedBytes", 0L),
                            totalBytes = o.optLong("totalBytes", -1L),
                            totalSizeText = o.optString("totalSizeText", "--"),
                            savedPathText = o.optString("savedPathText", "Download/Bynox"),
                            startedAtText = o.optString("startedAtText", ""),
                            speedLimitBytesPerSec = o.optLong("speedLimitBytesPerSec", 0L),
                            status = st,
                            statusMessage = o.optString("statusMessage", "Paused"),
                            diagnostic = diag,
                            errorHint = o.optString("errorHint", ""),
                            retryCount = o.optInt("retryCount", 0)
                        )
                    )
                }
            }
        }.getOrDefault(emptyList())
    }

    fun isNetworkConnected(context: Context): Boolean {
        val cm = context.getSystemService(Context.CONNECTIVITY_SERVICE) as? ConnectivityManager ?: return false
        val network = cm.activeNetwork ?: return false
        val caps = cm.getNetworkCapabilities(network) ?: return false
        return caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)
    }

    fun isWifiConnected(context: Context): Boolean {
        val cm = context.getSystemService(Context.CONNECTIVITY_SERVICE) as? ConnectivityManager ?: return false
        val network = cm.activeNetwork ?: return false
        val caps = cm.getNetworkCapabilities(network) ?: return false
        return caps.hasTransport(NetworkCapabilities.TRANSPORT_WIFI)
    }

    fun isCharging(context: Context): Boolean {
        val intent = context.registerReceiver(null, android.content.IntentFilter(android.content.Intent.ACTION_BATTERY_CHANGED))
        val status = intent?.getIntExtra(android.os.BatteryManager.EXTRA_STATUS, -1) ?: -1
        return status == android.os.BatteryManager.BATTERY_STATUS_CHARGING ||
            status == android.os.BatteryManager.BATTERY_STATUS_FULL
    }

    fun availableStorageBytes(context: Context): Long {
        return runCatching {
            val stat = android.os.StatFs(context.filesDir.absolutePath)
            stat.availableBytes
        }.getOrDefault(-1L)
    }
}

object BynoxAdblockHosts {
    private val blockedSuffixes = setOf(
        "doubleclick.net",
        "googlesyndication.com",
        "googleadservices.com",
        "google-analytics.com",
        "googletagmanager.com",
        "adservice.google.com",
        "ads.pubmatic.com",
        "adnxs.com",
        "criteo.com",
        "taboola.com",
        "outbrain.com",
        "popads.net",
        "popcash.net",
        "propellerads.com",
        "exoclick.com",
        "adsterra.com",
        "mc.yandex.ru",
        "connect.facebook.net",
        "pixel.facebook.com",
        "scorecardresearch.com"
    )

    fun isBlocked(requestHost: String?, pageHost: String?, prefs: BynoxPreferences): Boolean {
        if (!prefs.adblockEnabled || requestHost.isNullOrBlank()) return false
        val normReq = requestHost.lowercase().removePrefix("www.")
        val normPage = pageHost?.lowercase()?.removePrefix("www.").orEmpty()
        if (normPage.isNotBlank() && prefs.allowlistedHosts.any { normPage == it || normPage.endsWith(".$it") }) {
            return false
        }
        return blockedSuffixes.any { suffix -> normReq == suffix || normReq.endsWith(".$suffix") }
    }
}
