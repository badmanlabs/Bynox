package com.badmanlabs.bynox

import android.annotation.SuppressLint
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.webkit.WebChromeClient
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.Toast
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.*
import androidx.compose.material.icons.rounded.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.ByteArrayInputStream
import java.net.URLEncoder

private val ScreenBg: Color get() = activeBynoxPalette.bg
private val ScreenCard: Color get() = activeBynoxPalette.card
private val ScreenBorder: Color get() = activeBynoxPalette.border
private val ScreenAccent: Color get() = activeBynoxPalette.accent
private val ScreenCyan: Color get() = activeBynoxPalette.cyan
private val ScreenLime: Color get() = activeBynoxPalette.lime
private val ScreenText: Color get() = activeBynoxPalette.textMain
private val ScreenMuted: Color get() = activeBynoxPalette.textMuted
private val ScreenOnAccent: Color get() = activeBynoxPalette.onAccent
private val ScreenOnAccentContainer: Color get() = activeBynoxPalette.onAccentContainer

@Composable
fun SearchAndFeedsScreen(
    onOpenInBrowser: (String) -> Unit,
    onQueueUrl: (String) -> Unit
) {
    val context = LocalContext.current
    val prefs by BynoxSettingsStore.prefs.collectAsState()
    var query by remember { mutableStateOf("") }
    var showAddFeedDialog by remember { mutableStateOf(false) }
    var feedName by remember { mutableStateOf("") }
    var feedUrl by remember { mutableStateOf("") }
    var feedQuality by remember { mutableStateOf("1080p") }

    LazyColumn(
        modifier = Modifier
            .fillMaxSize()
            .background(ScreenBg),
        contentPadding = PaddingValues(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp)
    ) {
        item {
            Text("Search & RSS Feeds", color = ScreenText, fontSize = 20.sp, fontWeight = FontWeight.Bold)
            Spacer(modifier = Modifier.height(6.dp))
            OutlinedTextField(
                value = query,
                onValueChange = { query = it },
                placeholder = { Text("Search torrents, videos, files, or paste URL...", color = ScreenMuted, fontSize = 13.sp) },
                singleLine = true,
                modifier = Modifier.fillMaxWidth(),
                shape = RoundedCornerShape(14.dp),
                trailingIcon = {
                    if (query.startsWith("http", ignoreCase = true) || query.startsWith("magnet:", ignoreCase = true)) {
                        IconButton(onClick = { onQueueUrl(query.trim()) }) {
                            Icon(Icons.Rounded.Download, contentDescription = "Queue", tint = ScreenCyan)
                        }
                    }
                }
            )
        }

        item {
            Text("Search Providers", color = ScreenMuted, fontSize = 12.sp, fontWeight = FontWeight.SemiBold)
        }

        items(prefs.searchProviders, key = { it.id }) { provider ->
            Surface(
                shape = RoundedCornerShape(14.dp),
                color = ScreenCard,
                border = BorderStroke(1.dp, ScreenBorder),
                modifier = Modifier
                    .fillMaxWidth()
                    .clickable {
                        val q = query.trim().ifBlank { "big buck bunny" }
                        val encoded = URLEncoder.encode(q, "UTF-8")
                        val target = provider.urlTemplate.replace("{query}", encoded)
                        onOpenInBrowser(target)
                    }
            ) {
                Row(
                    modifier = Modifier.padding(14.dp),
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    Icon(Icons.Outlined.TravelExplore, contentDescription = null, tint = ScreenAccent)
                    Spacer(modifier = Modifier.width(12.dp))
                    Column(modifier = Modifier.weight(1f)) {
                        Text(provider.name, color = ScreenText, fontWeight = FontWeight.SemiBold, fontSize = 14.sp)
                        Text(provider.category, color = ScreenMuted, fontSize = 12.sp)
                    }
                    Text("Open", color = ScreenCyan, fontSize = 12.sp, fontWeight = FontWeight.SemiBold)
                }
            }
        }

        item {
            Spacer(modifier = Modifier.height(6.dp))
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically
            ) {
                Text("RSS Watch Feeds", color = ScreenMuted, fontSize = 12.sp, fontWeight = FontWeight.SemiBold, modifier = Modifier.weight(1f))
                TextButton(onClick = { showAddFeedDialog = true }) {
                    Icon(Icons.Rounded.Add, contentDescription = null, tint = ScreenAccent, modifier = Modifier.size(16.dp))
                    Spacer(modifier = Modifier.width(4.dp))
                    Text("Add Feed", color = ScreenAccent, fontSize = 12.sp)
                }
            }
        }

        if (prefs.rssFeeds.isEmpty()) {
            item {
                Surface(
                    shape = RoundedCornerShape(14.dp),
                    color = ScreenCard,
                    border = BorderStroke(1.dp, ScreenBorder),
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Text(
                        "No RSS feeds added yet. Add a feed with a quality rule (e.g. 1080p) to auto-track new episodes.",
                        color = ScreenMuted,
                        fontSize = 13.sp,
                        modifier = Modifier.padding(14.dp)
                    )
                }
            }
        } else {
            items(prefs.rssFeeds, key = { it.id }) { feed ->
                Surface(
                    shape = RoundedCornerShape(14.dp),
                    color = ScreenCard,
                    border = BorderStroke(1.dp, ScreenBorder),
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Row(
                        modifier = Modifier.padding(14.dp),
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        Column(modifier = Modifier.weight(1f)) {
                            Text(feed.name, color = ScreenText, fontWeight = FontWeight.SemiBold, fontSize = 14.sp)
                            Text(
                                "${feed.qualityFilter} • ${feed.feedUrl}",
                                color = ScreenMuted,
                                fontSize = 12.sp,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis
                            )
                        }
                        IconButton(onClick = {
                            BynoxSettingsStore.update(context) { cur ->
                                cur.copy(rssFeeds = cur.rssFeeds.filterNot { it.id == feed.id })
                            }
                        }) {
                            Icon(Icons.Outlined.Delete, contentDescription = "Delete feed", tint = ScreenMuted)
                        }
                    }
                }
            }
        }
    }

    if (showAddFeedDialog) {
        AlertDialog(
            onDismissRequest = { showAddFeedDialog = false },
            containerColor = ScreenCard,
            title = { Text("Add RSS Watch Feed", color = ScreenText) },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    OutlinedTextField(
                        value = feedName,
                        onValueChange = { feedName = it },
                        label = { Text("Name") },
                        singleLine = true
                    )
                    OutlinedTextField(
                        value = feedUrl,
                        onValueChange = { feedUrl = it },
                        label = { Text("Feed URL") },
                        placeholder = { Text("https://example.org/rss.xml") },
                        singleLine = true
                    )
                    OutlinedTextField(
                        value = feedQuality,
                        onValueChange = { feedQuality = it },
                        label = { Text("Quality filter") },
                        singleLine = true
                    )
                }
            },
            confirmButton = {
                TextButton(onClick = {
                    val cleanUrl = feedUrl.trim()
                    if (cleanUrl.isNotBlank()) {
                        BynoxSettingsStore.update(context) { cur ->
                            cur.copy(
                                rssFeeds = cur.rssFeeds + RssFeedRule(
                                    id = System.currentTimeMillis(),
                                    name = feedName.trim().ifBlank { "RSS Feed" },
                                    feedUrl = cleanUrl,
                                    qualityFilter = feedQuality.trim().ifBlank { "1080p" }
                                )
                            )
                        }
                        feedName = ""
                        feedUrl = ""
                        showAddFeedDialog = false
                    }
                }) { Text("Save", color = ScreenAccent) }
            },
            dismissButton = {
                TextButton(onClick = { showAddFeedDialog = false }) { Text("Cancel", color = ScreenMuted) }
            }
        )
    }
}

@Composable
fun SettingsScreen(
    downloads: List<DownloadTask>,
    snackbarHostState: SnackbarHostState
) {
    val context = LocalContext.current
    val prefs by BynoxSettingsStore.prefs.collectAsState()
    val coroutineScope = rememberCoroutineScope()
    var showBackupDialog by remember { mutableStateOf(false) }
    var backupText by remember { mutableStateOf("") }
    var isImportingBackup by remember { mutableStateOf(false) }

    val saveBackupLauncher = rememberLauncherForActivityResult(
        contract = ActivityResultContracts.CreateDocument("application/json")
    ) { uri ->
        if (uri == null) return@rememberLauncherForActivityResult
        val snapshot = backupText
        coroutineScope.launch {
            val saved = withContext(Dispatchers.IO) {
                runCatching {
                    context.contentResolver.openOutputStream(uri)?.use { out ->
                        out.write(snapshot.toByteArray(Charsets.UTF_8))
                    } ?: error("Could not open destination file")
                }
            }
            val msg = if (saved.isSuccess) "Backup saved successfully." else "Failed to save backup: ${saved.exceptionOrNull()?.localizedMessage ?: "unknown error"}"
            snackbarHostState.showSnackbar(msg)
        }
    }

    val importBackupLauncher = rememberLauncherForActivityResult(
        contract = ActivityResultContracts.OpenDocument()
    ) { uri ->
        if (uri == null) return@rememberLauncherForActivityResult
        isImportingBackup = true
        coroutineScope.launch {
            val currentPrefs = BynoxSettingsStore.prefs.value
            val currentTasks = DownloadRepository.downloads.value
            val parseResult = withContext(Dispatchers.IO) {
                runCatching {
                    val raw = context.contentResolver.openInputStream(uri)?.bufferedReader(Charsets.UTF_8)?.use { it.readText() }
                        ?: throw IllegalArgumentException("Could not read selected file.")
                    BynoxSettingsStore.parseBackupJson(raw, currentPrefs).getOrThrow()
                }
            }
            isImportingBackup = false
            parseResult
                .onSuccess { imported ->
                    val (merged, addedCount) = BynoxSettingsStore.applyImportedBackup(context, imported, currentTasks)
                    DownloadRepository.replaceAllTasks(merged)
                    val skippedNote = if (imported.skippedTaskCount > 0) " (${imported.skippedTaskCount} skipped)" else ""
                    snackbarHostState.showSnackbar(
                        "Backup imported: $addedCount new transfer(s) & settings$skippedNote."
                    )
                }
                .onFailure { err ->
                    snackbarHostState.showSnackbar(
                        "Invalid backup: ${err.localizedMessage ?: "Unable to parse JSON."}"
                    )
                }
        }
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(ScreenBg)
            .verticalScroll(rememberScrollState())
            .padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp)
    ) {
        Text("Settings", color = ScreenText, fontSize = 20.sp, fontWeight = FontWeight.Bold)

        // Engine Status Card
        Surface(
            shape = activeBynoxPalette.cardShape,
            color = ScreenCard,
            border = BorderStroke(activeBynoxPalette.borderWidth, ScreenBorder),
            modifier = Modifier.fillMaxWidth()
        ) {
            Row(modifier = Modifier.padding(14.dp), verticalAlignment = Alignment.CenterVertically) {
                Icon(
                    Icons.Rounded.Memory,
                    contentDescription = null,
                    tint = if (BynoxNative.isLoaded) ScreenLime else ScreenOnAccentContainer
                )
                Spacer(modifier = Modifier.width(12.dp))
                Column(modifier = Modifier.weight(1f)) {
                    Text("Bynox Rust Core Engine", color = ScreenText, fontWeight = FontWeight.SemiBold, fontSize = 14.sp)
                    Text(
                        if (BynoxNative.isLoaded) "Native libbynox_core.so active"
                        else "Kotlin HTTP engine active (add CI .so for Rust torrent core)",
                        color = ScreenMuted,
                        fontSize = 12.sp
                    )
                }
            }
        }

        SectionLabel("Downloads & Network")
        ToggleSettingCard(
            title = "Wi-Fi only downloads",
            subtitle = "Pause cellular transfers unless Boost Mode is enabled",
            checked = prefs.wifiOnly,
            onToggle = { value -> BynoxSettingsStore.update(context) { it.copy(wifiOnly = value) } }
        )
        ToggleSettingCard(
            title = "Charging only",
            subtitle = "Prefer running queued downloads while charging",
            checked = prefs.chargingOnly,
            onToggle = { value -> BynoxSettingsStore.update(context) { it.copy(chargingOnly = value) } }
        )
        ToggleSettingCard(
            title = "Boost Mode (Wi-Fi + Mobile)",
            subtitle = "Off by default • Cap: ${prefs.boostMobileLimitMb} MB",
            checked = prefs.boostModeEnabled,
            onToggle = { value -> BynoxSettingsStore.update(context) { it.copy(boostModeEnabled = value) } }
        )

        // Default speed limit selector
        Surface(
            shape = activeBynoxPalette.cardShape,
            color = ScreenCard,
            border = BorderStroke(activeBynoxPalette.borderWidth, ScreenBorder),
            modifier = Modifier.fillMaxWidth()
        ) {
            Column(modifier = Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(
                    "Default Speed Limit: " + if (prefs.defaultSpeedLimitKbps == 0L) "Unlimited" else "${prefs.defaultSpeedLimitKbps} KB/s",
                    color = ScreenText,
                    style = BynoxMonoStyle.copy(fontSize = 13.5.sp, fontWeight = FontWeight.SemiBold)
                )
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    listOf(0L to "Max", 512L to "512 KB/s", 2048L to "2 MB/s", 5120L to "5 MB/s").forEach { (kbps, label) ->
                        val active = prefs.defaultSpeedLimitKbps == kbps
                        Surface(
                            shape = RoundedCornerShape(activeBynoxPalette.pillCorner),
                            color = if (active) ScreenAccent else if (activeBynoxPalette.isRetro) activeBynoxPalette.trackBg else ScreenBg,
                            border = BorderStroke(1.dp, if (active) ScreenAccent else ScreenBorder),
                            modifier = Modifier.clickable {
                                BynoxSettingsStore.update(context) { it.copy(defaultSpeedLimitKbps = kbps) }
                            }
                        ) {
                            Text(
                                label,
                                color = if (active) ScreenOnAccent else ScreenMuted,
                                style = BynoxMonoStyle.copy(fontSize = 11.5.sp, fontWeight = FontWeight.SemiBold),
                                modifier = Modifier.padding(horizontal = 10.dp, vertical = 6.dp)
                            )
                        }
                    }
                }
            }
        }

        SectionLabel("Browser & Privacy")
        ToggleSettingCard(
            title = "Built-in Ad & Tracker Blocker",
            subtitle = "Blocks known ad/tracker domains in the in-app browser",
            checked = prefs.adblockEnabled,
            onToggle = { value -> BynoxSettingsStore.update(context) { it.copy(adblockEnabled = value) } }
        )
        ToggleSettingCard(
            title = "Block Pop-ups",
            subtitle = "Prevent sites from opening unwanted windows",
            checked = prefs.blockPopups,
            onToggle = { value -> BynoxSettingsStore.update(context) { it.copy(blockPopups = value) } }
        )
        ToggleSettingCard(
            title = "Global Privacy Control (GPC)",
            subtitle = "Send Sec-GPC: 1 header on in-app browser requests",
            checked = prefs.sendGpcHeader,
            onToggle = { value -> BynoxSettingsStore.update(context) { it.copy(sendGpcHeader = value) } }
        )

        SectionLabel("Appearance")
        ToggleSettingCard(
            title = "Retro Mode",
            subtitle = "Classic HUD framing, recessed slate tracks & segmented block progress bars",
            checked = prefs.retroMode,
            onToggle = { value -> BynoxSettingsStore.update(context) { it.copy(retroMode = value) } }
        )
        Surface(
            shape = activeBynoxPalette.cardShape,
            color = ScreenCard,
            border = BorderStroke(activeBynoxPalette.borderWidth, ScreenBorder),
            modifier = Modifier.fillMaxWidth()
        ) {
            Column(
                modifier = Modifier.padding(16.dp),
                verticalArrangement = Arrangement.spacedBy(16.dp)
            ) {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text(
                        if (activeBynoxPalette.isRetro) "THEME" else "Theme",
                        color = ScreenText,
                        fontSize = 14.sp,
                        fontWeight = FontWeight.SemiBold
                    )
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .background(
                                if (activeBynoxPalette.isRetro) activeBynoxPalette.trackBg else ScreenBg,
                                RoundedCornerShape(if (activeBynoxPalette.isRetro) 4.dp else 14.dp)
                            )
                            .padding(4.dp),
                        horizontalArrangement = Arrangement.spacedBy(4.dp)
                    ) {
                        BynoxThemeMode.entries.forEach { mode ->
                            val active = prefs.themeMode == mode
                            Surface(
                                shape = RoundedCornerShape(if (activeBynoxPalette.isRetro) 3.dp else 11.dp),
                                color = if (active) ScreenAccent else Color.Transparent,
                                modifier = Modifier
                                    .weight(1f)
                                    .clickable {
                                        BynoxSettingsStore.update(context) { it.copy(themeMode = mode) }
                                    }
                            ) {
                                Box(
                                    modifier = Modifier.padding(vertical = 9.dp),
                                    contentAlignment = Alignment.Center
                                ) {
                                    Text(
                                        if (activeBynoxPalette.isRetro) mode.label.uppercase() else mode.label,
                                        color = if (active) ScreenOnAccent else ScreenMuted,
                                        fontSize = if (activeBynoxPalette.isRetro) 12.sp else 13.sp,
                                        fontWeight = if (active) FontWeight.Bold else FontWeight.Medium
                                    )
                                }
                            }
                        }
                    }
                }

                HorizontalDivider(color = ScreenBorder, thickness = 1.dp)

                Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text(
                            if (activeBynoxPalette.isRetro) "ACCENT COLOR" else "Accent color",
                            color = ScreenText,
                            fontSize = 14.sp,
                            fontWeight = FontWeight.SemiBold,
                            modifier = Modifier.weight(1f)
                        )
                        Text(
                            text = if (prefs.accent.recommended) "${prefs.accent.label} • Recommended" else prefs.accent.label,
                            color = ScreenOnAccentContainer,
                            fontSize = 12.sp,
                            fontWeight = FontWeight.SemiBold
                        )
                    }
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween
                    ) {
                        BynoxAccent.entries.forEach { choice ->
                            val isSelected = prefs.accent == choice
                            val swatch = Color(if (activeBynoxPalette.isDark) choice.darkHex else choice.lightHex)
                            val checkTint = if (!activeBynoxPalette.isDark) Color.White else Color(0xFF041418)
                            val swatchShape = if (activeBynoxPalette.isRetro) RoundedCornerShape(4.dp) else androidx.compose.foundation.shape.CircleShape
                            Box(
                                modifier = Modifier
                                    .size(42.dp)
                                    .background(
                                        if (isSelected) swatch.copy(alpha = 0.22f) else Color.Transparent,
                                        swatchShape
                                    )
                                    .clickable {
                                        BynoxSettingsStore.update(context) { it.copy(accent = choice) }
                                    },
                                contentAlignment = Alignment.Center
                            ) {
                                Surface(
                                    shape = swatchShape,
                                    color = swatch,
                                    border = if (isSelected) BorderStroke(2.dp, ScreenText) else null,
                                    modifier = Modifier.size(30.dp)
                                ) {
                                    if (isSelected) {
                                        Box(contentAlignment = Alignment.Center) {
                                            Icon(
                                                Icons.Rounded.Check,
                                                contentDescription = choice.label,
                                                tint = checkTint,
                                                modifier = Modifier.size(16.dp)
                                            )
                                        }
                                    }
                                }
                            }
                        }
                    }
                    Text(
                        "Cyan & Rose are tuned for high contrast on OLED pure-black backgrounds.",
                        color = ScreenMuted,
                        fontSize = 11.5.sp
                    )
                }
            }
        }

        SectionLabel("Backup & About")
        Surface(
            shape = activeBynoxPalette.cardShape,
            color = ScreenCard,
            border = BorderStroke(activeBynoxPalette.borderWidth, ScreenBorder),
            modifier = Modifier
                .fillMaxWidth()
                .clickable {
                    backupText = BynoxSettingsStore.exportBackupJson(downloads)
                    showBackupDialog = true
                }
        ) {
            Row(modifier = Modifier.padding(16.dp), verticalAlignment = Alignment.CenterVertically) {
                Surface(
                    shape = RoundedCornerShape(activeBynoxPalette.compactCorner),
                    color = if (activeBynoxPalette.isRetro) activeBynoxPalette.trackBg else ScreenAccent.copy(alpha = 0.14f),
                    border = if (activeBynoxPalette.isRetro) BorderStroke(1.dp, ScreenBorder) else null,
                    modifier = Modifier.size(40.dp)
                ) {
                    Box(contentAlignment = Alignment.Center) {
                        Icon(Icons.Outlined.Backup, contentDescription = null, tint = ScreenOnAccentContainer)
                    }
                }
                Spacer(modifier = Modifier.width(12.dp))
                Column(modifier = Modifier.weight(1f)) {
                    Text("Export Backup (JSON)", color = ScreenText, fontWeight = FontWeight.SemiBold, fontSize = 14.sp)
                    Text("Saves settings, theme, accent, Retro Mode & queue • no API keys", color = ScreenMuted, fontSize = 12.sp)
                }
                Icon(Icons.Rounded.ChevronRight, contentDescription = null, tint = ScreenMuted)
            }
        }

        Surface(
            shape = activeBynoxPalette.cardShape,
            color = ScreenCard,
            border = BorderStroke(activeBynoxPalette.borderWidth, ScreenBorder),
            modifier = Modifier
                .fillMaxWidth()
                .clickable(enabled = !isImportingBackup) {
                    importBackupLauncher.launch(arrayOf("application/json", "text/plain", "*/*"))
                }
        ) {
            Row(modifier = Modifier.padding(16.dp), verticalAlignment = Alignment.CenterVertically) {
                Surface(
                    shape = RoundedCornerShape(activeBynoxPalette.compactCorner),
                    color = if (activeBynoxPalette.isRetro) activeBynoxPalette.trackBg else ScreenCyan.copy(alpha = 0.14f),
                    border = if (activeBynoxPalette.isRetro) BorderStroke(1.dp, ScreenBorder) else null,
                    modifier = Modifier.size(40.dp)
                ) {
                    Box(contentAlignment = Alignment.Center) {
                        if (isImportingBackup) {
                            CircularProgressIndicator(
                                strokeWidth = 2.dp,
                                color = ScreenCyan,
                                modifier = Modifier.size(20.dp)
                            )
                        } else {
                            Icon(Icons.Outlined.FileOpen, contentDescription = null, tint = ScreenCyan)
                        }
                    }
                }
                Spacer(modifier = Modifier.width(12.dp))
                Column(modifier = Modifier.weight(1f)) {
                    Text("Import Backup (JSON)", color = ScreenText, fontWeight = FontWeight.SemiBold, fontSize = 14.sp)
                    Text(
                        if (isImportingBackup) "Validating & restoring in background..."
                        else "Restore settings & merge queue safely from a JSON file",
                        color = ScreenMuted,
                        fontSize = 12.sp
                    )
                }
                Icon(Icons.Rounded.ChevronRight, contentDescription = null, tint = ScreenMuted)
            }
        }

        Surface(
            shape = activeBynoxPalette.cardShape,
            color = ScreenCard,
            border = BorderStroke(activeBynoxPalette.borderWidth, ScreenBorder),
            modifier = Modifier.fillMaxWidth()
        ) {
            Column(modifier = Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                Text("Bynox v0.3.6", color = ScreenText, fontWeight = FontWeight.Bold, fontSize = 14.sp)
                Text(
                    "GPL-3.0-or-later • Open-source download manager for Android. No ads, no analytics, no accounts.",
                    color = ScreenMuted,
                    fontSize = 12.sp
                )
                val crashFile = remember { java.io.File(context.filesDir, "last_crash.txt") }
                var hasCrashLog by remember { mutableStateOf(crashFile.exists() && crashFile.length() > 0L) }
                if (hasCrashLog) {
                    Spacer(modifier = Modifier.height(6.dp))
                    Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                        TextButton(onClick = {
                            val text = runCatching { crashFile.readText() }.getOrDefault("")
                            if (text.isNotBlank()) {
                                val share = Intent(Intent.ACTION_SEND).apply {
                                    type = "text/plain"
                                    putExtra(Intent.EXTRA_SUBJECT, "Bynox crash log (v0.3.6)")
                                    putExtra(Intent.EXTRA_TEXT, text)
                                }
                                runCatching { context.startActivity(Intent.createChooser(share, "Share last crash log")) }
                            }
                        }) {
                            Text("Share last crash log", color = ScreenCyan, fontSize = 12.sp, fontWeight = FontWeight.SemiBold)
                        }
                        TextButton(onClick = {
                            runCatching { crashFile.delete() }
                            hasCrashLog = false
                        }) {
                            Text("Clear log", color = ScreenMuted, fontSize = 12.sp)
                        }
                    }
                }
            }
        }
    }

    if (showBackupDialog) {
        AlertDialog(
            onDismissRequest = { showBackupDialog = false },
            containerColor = ScreenCard,
            title = { Text("Backup JSON Ready", color = ScreenText) },
            text = {
                Text(
                    text = backupText.take(900) + if (backupText.length > 900) "\n..." else "",
                    color = ScreenMuted,
                    style = BynoxMonoStyle.copy(fontSize = 10.5.sp)
                )
            },
            confirmButton = {
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    TextButton(onClick = {
                        showBackupDialog = false
                        saveBackupLauncher.launch("bynox-backup.json")
                    }) { Text("Save File", color = ScreenCyan) }
                    TextButton(onClick = {
                        val share = Intent(Intent.ACTION_SEND).apply {
                            type = "application/json"
                            putExtra(Intent.EXTRA_SUBJECT, "bynox-backup.json")
                            putExtra(Intent.EXTRA_TEXT, backupText)
                        }
                        runCatching { context.startActivity(Intent.createChooser(share, "Share Bynox backup")) }
                        showBackupDialog = false
                    }) { Text("Share", color = ScreenOnAccentContainer) }
                }
            },
            dismissButton = {
                TextButton(onClick = { showBackupDialog = false }) { Text("Close", color = ScreenMuted) }
            }
        )
    }
}

@SuppressLint("SetJavaScriptEnabled")
@Composable
fun AdblockBrowserScreen(
    initialUrl: String,
    onGrabLink: (String) -> Unit,
    onExitBrowser: () -> Unit = {}
) {
    val context = LocalContext.current
    val prefs by BynoxSettingsStore.prefs.collectAsState()
    val palette = activeBynoxPalette
    val isRetro = palette.isRetro
    var addressInput by remember(initialUrl) { mutableStateOf(initialUrl) }
    var currentUrl by remember(initialUrl) { mutableStateOf(initialUrl) }
    var lastRequestedUrl by remember(initialUrl) { mutableStateOf(initialUrl) }
    var blockedCount by remember { mutableIntStateOf(0) }
    var loadProgress by remember { mutableIntStateOf(100) }
    var detectedMediaUrl by remember { mutableStateOf<String?>(null) }
    var webViewRef by remember { mutableStateOf<WebView?>(null) }

    BackHandler(enabled = true) {
        val wv = webViewRef
        if (wv != null && wv.canGoBack()) {
            wv.goBack()
        } else {
            onExitBrowser()
        }
    }

    val navigateToInput: () -> Unit = {
        val raw = addressInput.trim()
        if (raw.isNotBlank()) {
            val target = when {
                raw.startsWith("http://", true) || raw.startsWith("https://", true) -> raw
                raw.contains(".") && !raw.contains(" ") -> "https://$raw"
                else -> "https://duckduckgo.com/?q=" + URLEncoder.encode(raw, "UTF-8")
            }
            currentUrl = target
            addressInput = target
            val headers = if (prefs.sendGpcHeader) mapOf("Sec-GPC" to "1") else emptyMap()
            webViewRef?.loadUrl(target, headers)
        }
    }

    val pageHost = remember(currentUrl) {
        runCatching { Uri.parse(currentUrl).host?.lowercase()?.removePrefix("www.") }.getOrNull().orEmpty()
    }
    val siteBlockedEnabled = pageHost.isNotBlank() && pageHost !in prefs.allowlistedHosts
    val pillShape = RoundedCornerShape(if (isRetro) 4.dp else 20.dp)
    val chipShape = RoundedCornerShape(if (isRetro) 3.dp else 10.dp)

    Box(modifier = Modifier.fillMaxSize().background(ScreenBg)) {
        Column(modifier = Modifier.fillMaxSize()) {
            // Slim single-row browser chrome: Back • URL pill • Shield • Reload
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .background(ScreenCard)
            ) {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 8.dp, vertical = 6.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    IconButton(
                        onClick = {
                            val wv = webViewRef
                            if (wv != null && wv.canGoBack()) wv.goBack() else onExitBrowser()
                        },
                        modifier = Modifier.size(34.dp)
                    ) {
                        Icon(
                            Icons.Rounded.ArrowBack,
                            contentDescription = "Back",
                            tint = ScreenText,
                            modifier = Modifier.size(19.dp)
                        )
                    }

                    // Compact URL pill
                    Row(
                        modifier = Modifier
                            .weight(1f)
                            .height(36.dp)
                            .clip(pillShape)
                            .background(if (isRetro) palette.trackBg else ScreenBg)
                            .border(1.dp, ScreenBorder, pillShape)
                            .padding(horizontal = 10.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(6.dp)
                    ) {
                        Icon(
                            imageVector = if (currentUrl.startsWith("https://", true)) Icons.Outlined.Lock else Icons.Outlined.Public,
                            contentDescription = null,
                            tint = if (currentUrl.startsWith("https://", true)) ScreenLime else ScreenMuted,
                            modifier = Modifier.size(14.dp)
                        )
                        Box(modifier = Modifier.weight(1f), contentAlignment = Alignment.CenterStart) {
                            if (addressInput.isEmpty()) {
                                Text("Search or URL...", color = ScreenMuted, fontSize = 12.5.sp, maxLines = 1)
                            }
                            BasicTextField(
                                value = addressInput,
                                onValueChange = { addressInput = it },
                                singleLine = true,
                                textStyle = (if (isRetro) BynoxMonoStyle else LocalTextStyle.current).copy(
                                    color = ScreenText,
                                    fontSize = 12.5.sp
                                ),
                                cursorBrush = SolidColor(ScreenAccent),
                                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Go),
                                keyboardActions = KeyboardActions(onGo = { navigateToInput() }),
                                modifier = Modifier.fillMaxWidth()
                            )
                        }
                        if (addressInput.isNotEmpty()) {
                            Icon(
                                imageVector = Icons.Rounded.ArrowForward,
                                contentDescription = "Go",
                                tint = ScreenAccent,
                                modifier = Modifier
                                    .size(17.dp)
                                    .clickable { navigateToInput() }
                            )
                        }
                    }

                    IconButton(
                        onClick = {
                            if (pageHost.isNotBlank()) {
                                BynoxSettingsStore.update(context) { cur ->
                                    val updated = if (pageHost in cur.allowlistedHosts) {
                                        cur.allowlistedHosts - pageHost
                                    } else {
                                        cur.allowlistedHosts + pageHost
                                    }
                                    cur.copy(allowlistedHosts = updated)
                                }
                                val msg = if (siteBlockedEnabled) "Ads allowed on $pageHost" else "Adblock enabled on $pageHost"
                                Toast.makeText(context, msg, Toast.LENGTH_SHORT).show()
                                webViewRef?.reload()
                            }
                        },
                        modifier = Modifier.size(34.dp)
                    ) {
                        Icon(
                            imageVector = if (prefs.adblockEnabled && siteBlockedEnabled) Icons.Rounded.Shield else Icons.Outlined.Shield,
                            contentDescription = "Toggle adblock for site",
                            tint = if (prefs.adblockEnabled && siteBlockedEnabled) ScreenLime else ScreenMuted,
                            modifier = Modifier.size(19.dp)
                        )
                    }

                    IconButton(
                        onClick = { webViewRef?.reload() },
                        modifier = Modifier.size(32.dp)
                    ) {
                        Icon(
                            Icons.Rounded.Refresh,
                            contentDescription = "Reload",
                            tint = ScreenMuted,
                            modifier = Modifier.size(18.dp)
                        )
                    }
                }

                // Sleek merged chip sub-row (no overlap or clipping)
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(start = 10.dp, end = 10.dp, bottom = 6.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    Surface(
                        shape = chipShape,
                        color = if (isRetro) palette.trackBg else ScreenBg,
                        border = BorderStroke(1.dp, ScreenBorder)
                    ) {
                        Row(
                            modifier = Modifier.padding(horizontal = 7.dp, vertical = 2.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(4.dp)
                        ) {
                            Icon(
                                Icons.Outlined.Block,
                                contentDescription = null,
                                tint = if (blockedCount > 0) ScreenLime else ScreenMuted,
                                modifier = Modifier.size(11.dp)
                            )
                            Text(
                                text = "$blockedCount",
                                color = if (blockedCount > 0) ScreenText else ScreenMuted,
                                style = BynoxMonoStyle.copy(fontSize = 10.5.sp, fontWeight = FontWeight.SemiBold),
                                maxLines = 1
                            )
                        }
                    }

                    Surface(
                        shape = chipShape,
                        color = if (isRetro) palette.trackBg else ScreenBg,
                        border = BorderStroke(1.dp, if (prefs.sendGpcHeader) ScreenCyan.copy(alpha = 0.45f) else ScreenBorder)
                    ) {
                        Text(
                            text = if (prefs.sendGpcHeader) "GPC ON" else "GPC OFF",
                            color = if (prefs.sendGpcHeader) ScreenCyan else ScreenMuted,
                            style = BynoxMonoStyle.copy(fontSize = 10.sp, fontWeight = FontWeight.SemiBold),
                            maxLines = 1,
                            modifier = Modifier.padding(horizontal = 7.dp, vertical = 2.dp)
                        )
                    }

                    Spacer(modifier = Modifier.weight(1f))

                    Surface(
                        shape = chipShape,
                        color = ScreenCyan.copy(alpha = 0.14f),
                        border = BorderStroke(1.dp, ScreenCyan.copy(alpha = 0.5f)),
                        modifier = Modifier.clickable { onGrabLink(currentUrl) }
                    ) {
                        Row(
                            modifier = Modifier.padding(horizontal = 8.dp, vertical = 2.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(4.dp)
                        ) {
                            Icon(
                                Icons.Rounded.Download,
                                contentDescription = null,
                                tint = ScreenCyan,
                                modifier = Modifier.size(11.dp)
                            )
                            Text(
                                text = "Grab page",
                                color = ScreenCyan,
                                fontSize = 10.5.sp,
                                fontWeight = FontWeight.SemiBold,
                                maxLines = 1
                            )
                        }
                    }
                }

                if (loadProgress in 1..99) {
                    LinearProgressIndicator(
                        progress = { loadProgress / 100f },
                        modifier = Modifier.fillMaxWidth().height(2.dp),
                        color = if (isRetro) palette.lime else ScreenCyan,
                        trackColor = Color.Transparent
                    )
                } else {
                    HorizontalDivider(color = ScreenBorder, thickness = 1.dp)
                }
            }

            AndroidView(
                modifier = Modifier
                    .weight(1f)
                    .fillMaxWidth()
                    .background(ScreenBg)
                    .clip(RoundedCornerShape(0.dp)),
                factory = { ctx ->
                    WebView(ctx).apply {
                        setBackgroundColor(palette.bg.toArgb())
                        settings.javaScriptEnabled = true
                        settings.domStorageEnabled = true
                        settings.setSupportMultipleWindows(!prefs.blockPopups)
                        settings.javaScriptCanOpenWindowsAutomatically = !prefs.blockPopups
                        settings.mixedContentMode = WebSettings.MIXED_CONTENT_COMPATIBILITY_MODE
                        applyWebViewDarkMode(this, palette.isDark)
                        webChromeClient = object : WebChromeClient() {
                            override fun onProgressChanged(view: WebView?, newProgress: Int) {
                                loadProgress = newProgress
                            }
                        }
                        webViewClient = object : WebViewClient() {
                            override fun shouldInterceptRequest(
                                view: WebView?,
                                request: WebResourceRequest?
                            ): WebResourceResponse? {
                                val reqUri = request?.url ?: return null
                                val reqUrl = reqUri.toString()
                                val lower = reqUrl.lowercase()
                                if (isDownloadableStreamUrl(lower)) {
                                    view?.post { detectedMediaUrl = reqUrl }
                                }
                                val latestPrefs = BynoxSettingsStore.prefs.value
                                if (BynoxAdblockHosts.isBlocked(reqUri.host, pageHost, latestPrefs)) {
                                    view?.post { blockedCount += 1 }
                                    return WebResourceResponse("text/plain", "utf-8", ByteArrayInputStream(ByteArray(0)))
                                }
                                return super.shouldInterceptRequest(view, request)
                            }

                            override fun onPageFinished(view: WebView?, url: String?) {
                                super.onPageFinished(view, url)
                                if (!url.isNullOrBlank()) {
                                    currentUrl = url
                                    addressInput = url
                                }
                                view?.let { wv ->
                                    if (activeBynoxPalette.isDark) {
                                        val bgHex = String.format("#%06X", 0xFFFFFF and activeBynoxPalette.bg.toArgb())
                                        wv.evaluateJavascript(
                                            "(function(){try{var m=document.querySelector('meta[name=\"color-scheme\"]');if(!m){m=document.createElement('meta');m.name='color-scheme';m.content='dark light';document.head.appendChild(m);}var bg=window.getComputedStyle(document.body).backgroundColor;if(!bg||bg==='rgba(0, 0, 0, 0)'||bg==='transparent'){document.documentElement.style.backgroundColor='$bgHex';document.body.style.backgroundColor='$bgHex';}}catch(e){}})();",
                                            null
                                        )
                                    }
                                }
                            }

                            override fun shouldOverrideUrlLoading(
                                view: WebView?,
                                request: WebResourceRequest?
                            ): Boolean {
                                val url = request?.url?.toString() ?: return false
                                if (url.startsWith("magnet:", true) || isDirectFileUrl(url.lowercase())) {
                                    onGrabLink(url)
                                    return true
                                }
                                currentUrl = url
                                addressInput = url
                                return false
                            }
                        }
                        setDownloadListener { url, _, _, _, _ ->
                            onGrabLink(url)
                        }
                        val headers = if (prefs.sendGpcHeader) mapOf("Sec-GPC" to "1") else emptyMap()
                        loadUrl(initialUrl, headers)
                        webViewRef = this
                    }
                },
                update = { webView ->
                    webView.setBackgroundColor(palette.bg.toArgb())
                    applyWebViewDarkMode(webView, palette.isDark)
                    if (initialUrl != lastRequestedUrl && initialUrl.startsWith("http", ignoreCase = true)) {
                        lastRequestedUrl = initialUrl
                        val headers = if (prefs.sendGpcHeader) mapOf("Sec-GPC" to "1") else emptyMap()
                        webView.loadUrl(initialUrl, headers)
                    }
                }
            )
        }

        // Floating stream grab button when an HLS/DASH/MP4 link is detected
        detectedMediaUrl?.let { mediaUrl ->
            ExtendedFloatingActionButton(
                onClick = {
                    onGrabLink(mediaUrl)
                    detectedMediaUrl = null
                },
                containerColor = ScreenCyan,
                contentColor = ScreenOnAccent,
                shape = if (isRetro) RoundedCornerShape(4.dp) else CircleShape,
                icon = { Icon(Icons.Rounded.Download, contentDescription = null) },
                text = { Text("Save detected media", fontWeight = FontWeight.Bold) },
                modifier = Modifier
                    .align(Alignment.BottomCenter)
                    .padding(bottom = 16.dp)
            )
        }
    }
}

private fun applyWebViewDarkMode(webView: WebView, isDark: Boolean) {
    runCatching {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            webView.settings.isAlgorithmicDarkeningAllowed = isDark
        } else if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            @Suppress("DEPRECATION")
            webView.settings.forceDark = if (isDark) WebSettings.FORCE_DARK_ON else WebSettings.FORCE_DARK_OFF
        }
    }
}

private fun isDownloadableStreamUrl(lower: String): Boolean =
    lower.contains(".m3u8") || lower.contains(".mpd") || lower.contains(".mp4")

private fun isDirectFileUrl(lower: String): Boolean =
    listOf(".apk", ".zip", ".tar.gz", ".pdf", ".mp4", ".mkv", ".mp3", ".torrent").any { lower.contains(it) }

@Composable
private fun SectionLabel(text: String) {
    val isRetro = activeBynoxPalette.isRetro
    Text(
        text = if (isRetro) "[ ${text.uppercase()} ]" else text.uppercase(),
        color = if (isRetro) ScreenCyan else ScreenAccent,
        style = if (isRetro) BynoxMonoStyle.copy(fontSize = 11.sp, letterSpacing = 1.sp, fontWeight = FontWeight.Bold)
        else LocalTextStyle.current.copy(fontSize = 11.sp, letterSpacing = 0.8.sp, fontWeight = FontWeight.Bold),
        modifier = Modifier.padding(top = 10.dp, start = 4.dp)
    )
}

@Composable
private fun ToggleSettingCard(
    title: String,
    subtitle: String,
    checked: Boolean,
    onToggle: (Boolean) -> Unit
) {
    val palette = activeBynoxPalette
    val isRetro = palette.isRetro
    Surface(
        shape = palette.cardShape,
        color = ScreenCard,
        border = BorderStroke(
            width = palette.borderWidth,
            color = if (checked) ScreenAccent.copy(alpha = if (isRetro) 0.7f else 0.35f) else ScreenBorder
        ),
        modifier = Modifier
            .fillMaxWidth()
            .clickable { onToggle(!checked) }
    ) {
        Row(
            modifier = Modifier.padding(horizontal = 16.dp, vertical = 14.dp),
            verticalAlignment = Alignment.CenterVertically
        ) {
            Column(modifier = Modifier.weight(1f).padding(end = 12.dp)) {
                Text(title, color = ScreenText, fontWeight = FontWeight.SemiBold, fontSize = 14.5.sp)
                Spacer(modifier = Modifier.height(2.dp))
                Text(subtitle, color = ScreenMuted, fontSize = 12.sp, lineHeight = 16.sp)
            }
            Switch(
                checked = checked,
                onCheckedChange = onToggle,
                colors = SwitchDefaults.colors(
                    checkedThumbColor = ScreenOnAccent,
                    checkedTrackColor = ScreenAccent,
                    uncheckedThumbColor = ScreenMuted,
                    uncheckedTrackColor = if (isRetro) palette.trackBg else ScreenBg,
                    uncheckedBorderColor = ScreenBorder
                )
            )
        }
    }
}
