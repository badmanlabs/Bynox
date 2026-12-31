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
    val lightHex: Long
) {
    VIOLET("Violet", 0xFFA78BFA, 0xFF6D28D9),
    CYAN("Cyan", 0xFF22D3EE, 0xFF0891B2),
    BLUE("Blue", 0xFF60A5FA, 0xFF2563EB),
    EMERALD("Emerald", 0xFF34D399, 0xFF059669),
    ROSE("Rose", 0xFFFB7185, 0xFFE11D48),
    AMBER("Amber", 0xFFFBBF24, 0xFFD97706)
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
    val themeMode: BynoxThemeMode = BynoxThemeMode.DIM,
    val accent: BynoxAccent = BynoxAccent.VIOLET,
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
            BynoxThemeMode.valueOf(obj.optString("themeMode", BynoxThemeMode.DIM.name))
        }.getOrDefault(BynoxThemeMode.DIM)
        val accent = runCatching {
            BynoxAccent.valueOf(obj.optString("accent", BynoxAccent.VIOLET.name))
        }.getOrDefault(BynoxAccent.VIOLET)
        val allowed = mutableSetOf<String>()
        obj.optJSONArray("allowlistedHosts")?.let { arr ->
            for (i in 0 until arr.length()) allowed.add(arr.getString(i))
        }
        val feeds = mutableListOf<RssFeedRule>()
        obj.optJSONArray("rssFeeds")?.let { arr ->
            for (i in 0 until arr.length()) {
                val f = arr.getJSONObject(i)
                feeds.add(
                    RssFeedRule(
                        id = f.optLong("id", System.currentTimeMillis() + i),
                        name = f.optString("name", "Feed"),
                        feedUrl = f.optString("feedUrl", ""),
                        qualityFilter = f.optString("qualityFilter", "1080p"),
                        enabled = f.optBoolean("enabled", true)
                    )
                )
            }
        }
        return BynoxPreferences(
            themeMode = mode,
            accent = accent,
            wifiOnly = obj.optBoolean("wifiOnly", false),
            chargingOnly = obj.optBoolean("chargingOnly", false),
            boostModeEnabled = obj.optBoolean("boostModeEnabled", false),
            boostMobileLimitMb = obj.optLong("boostMobileLimitMb", 500L),
            defaultSpeedLimitKbps = obj.optLong("defaultSpeedLimitKbps", 0L),
            maxConnections = obj.optInt("maxConnections", 4).coerceIn(1, 8),
            adblockEnabled = obj.optBoolean("adblockEnabled", true),
            blockPopups = obj.optBoolean("blockPopups", true),
            sendGpcHeader = obj.optBoolean("sendGpcHeader", true),
            allowlistedHosts = allowed,
            rssFeeds = feeds
        )
    }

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
                    put("speedLimitBytesPerSec", t.speedLimitBytesPerSec)
                    put("status", t.status.name)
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
            put("wifiOnly", p.wifiOnly)
            put("chargingOnly", p.chargingOnly)
            put("boostModeEnabled", p.boostModeEnabled)
            put("defaultSpeedLimitKbps", p.defaultSpeedLimitKbps)
            put("adblockEnabled", p.adblockEnabled)
            put("tasks", tasksArr)
        }.toString(2)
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
                    put("totalSizeText", t.totalSizeText)
                    put("savedPathText", t.savedPathText)
                    put("startedAtText", t.startedAtText)
                    put("speedLimitBytesPerSec", t.speedLimitBytesPerSec)
                    put("status", if (t.status == TransferStatus.DOWNLOADING) TransferStatus.PAUSED.name else t.status.name)
                    put("statusMessage", if (t.status == TransferStatus.DOWNLOADING) "Paused" else t.statusMessage)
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
                    add(
                        DownloadTask(
                            id = o.getLong("id"),
                            fileName = o.optString("fileName", "file.bin"),
                            url = o.optString("url", ""),
                            isTorrent = o.optBoolean("isTorrent", false),
                            progress = o.optDouble("progress", 0.0).toFloat(),
                            downloadedBytes = o.optLong("downloadedBytes", 0L),
                            totalSizeText = o.optString("totalSizeText", "--"),
                            savedPathText = o.optString("savedPathText", "Download/Bynox"),
                            startedAtText = o.optString("startedAtText", ""),
                            speedLimitBytesPerSec = o.optLong("speedLimitBytesPerSec", 0L),
                            status = st,
                            statusMessage = o.optString("statusMessage", "Paused")
                        )
                    )
                }
            }
        }.getOrDefault(emptyList())
    }

    fun isWifiConnected(context: Context): Boolean {
        val cm = context.getSystemService(Context.CONNECTIVITY_SERVICE) as? ConnectivityManager ?: return false
        val network = cm.activeNetwork ?: return false
        val caps = cm.getNetworkCapabilities(network) ?: return false
        return caps.hasTransport(NetworkCapabilities.TRANSPORT_WIFI)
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
