package com.badmanlabs.bynox

import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.os.Environment
import android.os.Bundle
import android.widget.Toast
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts
import androidx.core.splashscreen.SplashScreen.Companion.installSplashScreen
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.*
import androidx.compose.material.icons.rounded.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.viewmodel.compose.viewModel

private val BgDark: Color get() = activeBynoxPalette.bg
private val CardDark: Color get() = activeBynoxPalette.card
private val PillDark: Color get() = activeBynoxPalette.pill
private val BorderDark: Color get() = activeBynoxPalette.border
private val AccentLavender: Color get() = activeBynoxPalette.accent
private val OnAccent: Color get() = activeBynoxPalette.onAccent
private val OnAccentContainer: Color get() = activeBynoxPalette.onAccentContainer
private val AccentCyan: Color get() = activeBynoxPalette.cyan
private val AccentLime: Color get() = activeBynoxPalette.lime
private val OnLime: Color get() = activeBynoxPalette.onLime
private val ErrorCoral: Color get() = activeBynoxPalette.error
private val TextMain: Color get() = activeBynoxPalette.textMain
private val TextMuted: Color get() = activeBynoxPalette.textMuted

enum class FilterTab(val label: String) {
    ALL("All"),
    DOWNLOADING("Downloading"),
    SEEDING("Seeding"),
    PAUSED("Paused")
}

class MainActivity : ComponentActivity() {
    companion object {
        @Volatile
        private var crashHandlerInstalled = false
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        if (!crashHandlerInstalled) {
            crashHandlerInstalled = true
            val prevHandler = Thread.getDefaultUncaughtExceptionHandler()
            Thread.setDefaultUncaughtExceptionHandler { thread, throwable ->
                runCatching {
                    val trace = android.util.Log.getStackTraceString(throwable)
                    java.io.File(applicationContext.filesDir, "last_crash.txt").writeText(
                        "Bynox v0.3.6\n${java.util.Date()}\n$trace"
                    )
                }
                prevHandler?.uncaughtException(thread, throwable)
            }
        }
        runCatching { installSplashScreen() }.onFailure { setTheme(R.style.Theme_Bynox) }
        super.onCreate(savedInstanceState)
        runCatching { window.setBackgroundDrawableResource(R.color.bynox_oled_bg) }
        BynoxSettingsStore.init(this)
        val sharedUrl = extractIncomingUrl(intent)
        setContent {
            val prefs by BynoxSettingsStore.prefs.collectAsState()
            val palette = paletteFor(prefs.themeMode, prefs.accent, prefs.retroMode)
            activeBynoxPalette = palette
            val view = androidx.compose.ui.platform.LocalView.current
            if (!view.isInEditMode) {
                SideEffect {
                    val controller = androidx.core.view.WindowCompat.getInsetsController(window, view)
                    controller.isAppearanceLightStatusBars = !palette.isDark
                    controller.isAppearanceLightNavigationBars = !palette.isDark
                    val bgArgb = palette.bg.toArgb()
                    window.decorView.setBackgroundColor(bgArgb)
                    @Suppress("DEPRECATION")
                    window.statusBarColor = android.graphics.Color.TRANSPARENT
                    @Suppress("DEPRECATION")
                    window.navigationBarColor = palette.card.toArgb()
                }
            }
            CompositionLocalProvider(LocalBynoxPalette provides palette) {
                MaterialTheme(
                    colorScheme = palette.toMaterialColorScheme(),
                    typography = if (palette.isRetro) BynoxRetroTypography else BynoxTypography
                ) {
                    Surface(modifier = Modifier.fillMaxSize(), color = palette.bg) {
                        BynoxApp(initialSharedUrl = sharedUrl)
                    }
                }
            }
        }
    }

    private fun extractIncomingUrl(intent: Intent?): String? {
        if (intent == null) return null
        return when (intent.action) {
            Intent.ACTION_VIEW -> intent.dataString?.takeIf { it.isNotBlank() }
            Intent.ACTION_SEND -> {
                val raw = intent.getStringExtra(Intent.EXTRA_TEXT)?.trim().orEmpty()
                raw.lineSequence()
                    .flatMap { it.split(" ").asSequence() }
                    .firstOrNull {
                        it.startsWith("http://", true) ||
                            it.startsWith("https://", true) ||
                            it.startsWith("magnet:", true)
                    }
            }
            else -> null
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun BynoxApp(
    viewModel: DownloadViewModel = viewModel(),
    initialSharedUrl: String? = null
) {
    val context = LocalContext.current
    val downloads by viewModel.downloads.collectAsState()
    val snackbarHostState = remember { SnackbarHostState() }

    var selectedBottomTab by remember { mutableIntStateOf(0) }
    var selectedFilter by remember { mutableStateOf(FilterTab.ALL) }
    var showSearchBar by remember { mutableStateOf(false) }
    var searchQuery by remember { mutableStateOf("") }
    var browserUrl by remember { mutableStateOf("https://duckduckgo.com") }

    // Selection state
    var selectedIds by remember { mutableStateOf(setOf<Long>()) }
    val isSelectionMode = selectedIds.isNotEmpty()

    // Sheets & dialogs
    var showAddMenuSheet by remember { mutableStateOf(false) }
    var showTypeLinkDialog by remember { mutableStateOf(false) }
    var showMultiLinkDialog by remember { mutableStateOf(false) }
    var linkInput by remember { mutableStateOf("") }
    var multiLinkInput by remember { mutableStateOf("") }

    var previewTask by remember { mutableStateOf<DownloadTask?>(null) }
    var showRemoveSheet by remember { mutableStateOf(false) }
    var showPermanentDeleteSheet by remember { mutableStateOf(false) }
    var activeDetailTaskId by remember { mutableStateOf<Long?>(null) }

    LaunchedEffect(Unit) {
        viewModel.ensureLoaded(context)
        if (!initialSharedUrl.isNullOrBlank()) {
            previewTask = viewModel.buildPreviewTask(initialSharedUrl)
        }
    }

    val torrentPickerLauncher = rememberLauncherForActivityResult(
        contract = ActivityResultContracts.GetContent()
    ) { uri ->
        uri?.let { viewModel.startFromTorrentUri(context, it) }
    }

    val totalDownSpeed = downloads.sumOf { it.speedBytesPerSec }
    val totalUpSpeed = downloads.sumOf { it.uploadBytesPerSec }

    val filteredDownloads = remember(downloads, selectedFilter, searchQuery) {
        downloads.filter { task ->
            val matchesFilter = when (selectedFilter) {
                FilterTab.ALL -> true
                FilterTab.DOWNLOADING -> task.status == TransferStatus.DOWNLOADING
                FilterTab.SEEDING -> task.status == TransferStatus.SEEDING
                FilterTab.PAUSED -> task.status == TransferStatus.PAUSED || task.status == TransferStatus.ERROR
            }
            val matchesSearch = searchQuery.isBlank() ||
                    task.fileName.contains(searchQuery, ignoreCase = true)
            matchesFilter && matchesSearch
        }
    }

    val detailTask = downloads.find { it.id == activeDetailTaskId }
    if (detailTask != null) {
        BackHandler { activeDetailTaskId = null }
        TransferDetailScreen(
            task = detailTask,
            onBack = { activeDetailTaskId = null },
            onTogglePlayPause = { viewModel.togglePauseOrRetry(context, detailTask) },
            onOpenFolder = {
                val intent = Intent(Intent.ACTION_VIEW).apply {
                    setDataAndType(
                        android.net.Uri.parse(
                            Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_DOWNLOADS).toString()
                        ),
                        "*/*"
                    )
                    addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                }
                runCatching { context.startActivity(intent) }
            },
            onChangeLink = { newLink -> viewModel.updateTaskLink(detailTask.id, newLink) },
            onChangeSpeedLimit = { limit -> viewModel.updateSpeedLimit(detailTask.id, limit) }
        )
        return
    }

    BackHandler(enabled = isSelectionMode || showSearchBar || selectedBottomTab != 0) {
        when {
            isSelectionMode -> selectedIds = emptySet()
            showSearchBar -> {
                showSearchBar = false
                searchQuery = ""
            }
            selectedBottomTab != 0 -> selectedBottomTab = 0
        }
    }

    val isRetro = activeBynoxPalette.isRetro
    val trackBg = activeBynoxPalette.trackBg
    val borderW = activeBynoxPalette.borderWidth
    val cardShape = activeBynoxPalette.cardShape
    val btnShape = activeBynoxPalette.buttonShape
    val compactCorner = activeBynoxPalette.compactCorner

    Scaffold(
        containerColor = BgDark,
        snackbarHost = {
            SnackbarHost(hostState = snackbarHostState) { data ->
                Snackbar(
                    snackbarData = data,
                    containerColor = CardDark,
                    contentColor = TextMain,
                    actionColor = AccentLavender,
                    shape = btnShape
                )
            }
        },
        topBar = {
            if (selectedBottomTab == 3 && !isSelectionMode) {
                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .background(CardDark)
                        .statusBarsPadding()
                )
            } else if (isSelectionMode) {
                Column(modifier = Modifier.fillMaxWidth().background(CardDark)) {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .statusBarsPadding()
                            .padding(horizontal = 12.dp, vertical = 10.dp),
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        IconButton(onClick = { selectedIds = emptySet() }) {
                            Icon(Icons.Rounded.Close, contentDescription = "Clear selection", tint = TextMain)
                        }
                        Spacer(modifier = Modifier.width(6.dp))
                        Text(
                            text = "${selectedIds.size} selected",
                            color = TextMain,
                            fontSize = 17.sp,
                            fontWeight = FontWeight.Bold,
                            modifier = Modifier.weight(1f)
                        )
                        val allSelected = filteredDownloads.isNotEmpty() &&
                                filteredDownloads.all { it.id in selectedIds }
                        IconButton(
                            onClick = {
                                selectedIds = if (allSelected) emptySet()
                                else filteredDownloads.map { it.id }.toSet()
                            }
                        ) {
                            Icon(
                                imageVector = if (allSelected) Icons.Rounded.CheckBox else Icons.Rounded.CheckBoxOutlineBlank,
                                contentDescription = "Select all",
                                tint = AccentLavender
                            )
                        }
                    }
                    if (isRetro) {
                        HorizontalDivider(color = BorderDark, thickness = 1.dp)
                    }
                }
            } else {
                val showSpeedMeter = selectedBottomTab != 2 &&
                    (selectedBottomTab == 0 || totalDownSpeed > 0L || totalUpSpeed > 0L)
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .background(if (isRetro) CardDark else BgDark)
                        .statusBarsPadding()
                ) {
                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(horizontal = 16.dp, vertical = 10.dp)
                    ) {
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            verticalAlignment = Alignment.CenterVertically
                        ) {
                            Box(
                                modifier = Modifier
                                    .size(34.dp)
                                    .clip(RoundedCornerShape(if (isRetro) 4.dp else 10.dp))
                                    .background(
                                        if (isRetro) Brush.linearGradient(listOf(AccentCyan, activeBynoxPalette.lime))
                                        else Brush.linearGradient(listOf(AccentCyan, AccentLavender))
                                    ),
                                contentAlignment = Alignment.Center
                            ) {
                                Icon(
                                    imageVector = Icons.Rounded.Bolt,
                                    contentDescription = null,
                                    tint = if (isRetro) Color(0xFF061016) else OnAccent,
                                    modifier = Modifier.size(20.dp)
                                )
                            }
                            Spacer(modifier = Modifier.width(12.dp))
                            Row(
                                modifier = Modifier.weight(1f),
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(8.dp)
                            ) {
                                Text(
                                    text = "BYNOX",
                                    fontWeight = FontWeight.Bold,
                                    fontSize = 18.sp,
                                    letterSpacing = 3.sp,
                                    color = TextMain
                                )
                                if (isRetro) {
                                    Surface(
                                        shape = RoundedCornerShape(3.dp),
                                        color = trackBg,
                                        border = BorderStroke(1.dp, BorderDark)
                                    ) {
                                        Text(
                                            text = "HUD",
                                            color = AccentCyan,
                                            style = BynoxMonoStyle.copy(
                                                fontSize = 9.5.sp,
                                                fontWeight = FontWeight.Bold,
                                                letterSpacing = 1.sp
                                            ),
                                            modifier = Modifier.padding(horizontal = 5.dp, vertical = 2.dp)
                                        )
                                    }
                                }
                            }
                            if (selectedBottomTab == 0 || selectedBottomTab == 1) {
                                IconButton(
                                    onClick = {
                                        showSearchBar = !showSearchBar
                                        if (!showSearchBar) searchQuery = ""
                                    }
                                ) {
                                    Icon(
                                        imageVector = if (showSearchBar) Icons.Rounded.Close else Icons.Outlined.Search,
                                        contentDescription = "Search",
                                        tint = TextMain
                                    )
                                }
                            }
                        }

                        if (showSpeedMeter) {
                            Spacer(modifier = Modifier.height(8.dp))
                            if (isRetro) {
                                Surface(
                                    shape = RoundedCornerShape(3.dp),
                                    color = trackBg,
                                    border = BorderStroke(1.dp, BorderDark),
                                    modifier = Modifier.fillMaxWidth()
                                ) {
                                    Row(
                                        modifier = Modifier.padding(horizontal = 10.dp, vertical = 6.dp),
                                        verticalAlignment = Alignment.CenterVertically,
                                        horizontalArrangement = Arrangement.SpaceBetween
                                    ) {
                                        Row(
                                            verticalAlignment = Alignment.CenterVertically,
                                            horizontalArrangement = Arrangement.spacedBy(14.dp)
                                        ) {
                                            Text(
                                                text = "DL ↓ ${formatBytes(totalDownSpeed)}/s",
                                                color = activeBynoxPalette.lime,
                                                style = BynoxMonoStyle.copy(
                                                    fontSize = 12.sp,
                                                    fontWeight = FontWeight.Bold
                                                )
                                            )
                                            Text(
                                                text = "UL ↑ ${formatBytes(totalUpSpeed)}/s",
                                                color = AccentCyan,
                                                style = BynoxMonoStyle.copy(
                                                    fontSize = 12.sp,
                                                    fontWeight = FontWeight.Bold
                                                )
                                            )
                                        }
                                        val activeCount = downloads.count { it.status == TransferStatus.DOWNLOADING }
                                        Text(
                                            text = "ACT:$activeCount",
                                            color = if (activeCount > 0) activeBynoxPalette.lime else TextMuted,
                                            style = BynoxMonoStyle.copy(
                                                fontSize = 11.sp,
                                                fontWeight = FontWeight.SemiBold
                                            )
                                        )
                                    }
                                }
                            } else {
                                Row(
                                    verticalAlignment = Alignment.CenterVertically,
                                    horizontalArrangement = Arrangement.spacedBy(16.dp)
                                ) {
                                    Text(
                                        text = "↓ ${formatBytes(totalDownSpeed)}/s",
                                        color = AccentCyan,
                                        style = BynoxMonoStyle.copy(
                                            fontSize = 12.5.sp,
                                            fontWeight = FontWeight.SemiBold
                                        )
                                    )
                                    Text(
                                        text = "↑ ${formatBytes(totalUpSpeed)}/s",
                                        color = AccentLime,
                                        style = BynoxMonoStyle.copy(
                                            fontSize = 12.5.sp,
                                            fontWeight = FontWeight.SemiBold
                                        )
                                    )
                                }
                            }
                        }

                        if (showSearchBar && selectedBottomTab == 0) {
                            Spacer(modifier = Modifier.height(10.dp))
                            OutlinedTextField(
                                value = searchQuery,
                                onValueChange = { searchQuery = it },
                                placeholder = { Text("Filter transfers...", color = TextMuted, fontSize = 13.sp) },
                                singleLine = true,
                                modifier = Modifier.fillMaxWidth(),
                                shape = btnShape,
                                colors = OutlinedTextFieldDefaults.colors(
                                    focusedContainerColor = if (isRetro) trackBg else CardDark,
                                    unfocusedContainerColor = if (isRetro) trackBg else CardDark,
                                    focusedBorderColor = AccentLavender,
                                    unfocusedBorderColor = BorderDark
                                )
                            )
                        }
                    }
                    if (isRetro) {
                        HorizontalDivider(color = BorderDark, thickness = 1.dp)
                    }
                }
            }
        },
        floatingActionButton = {
            if (selectedBottomTab == 0 && !isSelectionMode) {
                FloatingActionButton(
                    onClick = { showAddMenuSheet = true },
                    containerColor = AccentLavender,
                    contentColor = OnAccent,
                    shape = RoundedCornerShape(if (isRetro) 4.dp else 18.dp),
                    modifier = Modifier.size(58.dp)
                ) {
                    Icon(
                        imageVector = Icons.Rounded.Add,
                        contentDescription = "Add Transfer",
                        modifier = Modifier.size(28.dp)
                    )
                }
            }
        },
        bottomBar = {
            if (isSelectionMode) {
                Surface(color = CardDark, tonalElevation = 0.dp) {
                    Column(modifier = Modifier.fillMaxWidth()) {
                        if (isRetro) HorizontalDivider(color = BorderDark, thickness = 1.dp)
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .navigationBarsPadding()
                                .padding(vertical = 10.dp),
                            horizontalArrangement = Arrangement.SpaceEvenly,
                            verticalAlignment = Alignment.CenterVertically
                        ) {
                            Column(
                                horizontalAlignment = Alignment.CenterHorizontally,
                                modifier = Modifier.clickable {
                                    viewModel.pauseSelected(context, selectedIds)
                                    selectedIds = emptySet()
                                }
                            ) {
                                Icon(Icons.Rounded.Pause, contentDescription = "Pause", tint = TextMain)
                                Text("Pause", color = TextMain, fontSize = 11.sp)
                            }
                            Column(
                                horizontalAlignment = Alignment.CenterHorizontally,
                                modifier = Modifier.clickable {
                                    viewModel.resumeSelected(context, selectedIds)
                                    selectedIds = emptySet()
                                }
                            ) {
                                Icon(Icons.Rounded.PlayArrow, contentDescription = "Resume", tint = TextMain)
                                Text("Resume", color = TextMain, fontSize = 11.sp)
                            }
                            Column(
                                horizontalAlignment = Alignment.CenterHorizontally,
                                modifier = Modifier.clickable { showRemoveSheet = true }
                            ) {
                                Icon(Icons.Outlined.Delete, contentDescription = "Delete", tint = ErrorCoral)
                                Text("Delete", color = ErrorCoral, fontSize = 11.sp)
                            }
                        }
                    }
                }
            } else {
                Column(modifier = Modifier.fillMaxWidth()) {
                    if (isRetro) HorizontalDivider(color = BorderDark, thickness = 1.dp)
                    NavigationBar(containerColor = CardDark, tonalElevation = 0.dp) {
                        val navItems = listOf(
                            Triple("Transfers", Icons.Rounded.SwapVert, Icons.Rounded.SwapVert),
                            Triple("Search", Icons.Outlined.Search, Icons.Rounded.Search),
                            Triple("Settings", Icons.Outlined.Settings, Icons.Rounded.Settings),
                            Triple("Browser", Icons.Outlined.Explore, Icons.Rounded.Explore)
                        )
                        navItems.forEachIndexed { index, (label, unselectedIcon, selectedIcon) ->
                            val selected = selectedBottomTab == index
                            NavigationBarItem(
                                selected = selected,
                                onClick = {
                                    selectedBottomTab = index
                                    if (index == 2) showSearchBar = false
                                },
                                icon = {
                                    Icon(
                                        imageVector = if (selected) selectedIcon else unselectedIcon,
                                        contentDescription = label
                                    )
                                },
                                label = {
                                    Text(
                                        text = if (isRetro) label.uppercase() else label,
                                        fontSize = if (isRetro) 10.sp else 11.sp,
                                        fontWeight = if (selected) FontWeight.Bold else FontWeight.Normal
                                    )
                                },
                                colors = NavigationBarItemDefaults.colors(
                                    selectedIconColor = OnAccentContainer,
                                    selectedTextColor = TextMain,
                                    indicatorColor = if (isRetro) trackBg else AccentLavender.copy(alpha = 0.18f),
                                    unselectedIconColor = TextMuted,
                                    unselectedTextColor = TextMuted
                                )
                            )
                        }
                    }
                }
            }
        }
    ) { padding ->
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(padding)
        ) {
            if (selectedBottomTab == 0) {
                Box(modifier = Modifier.fillMaxWidth()) {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .horizontalScroll(rememberScrollState())
                            .padding(start = 14.dp, end = 20.dp, top = 8.dp, bottom = 6.dp),
                        horizontalArrangement = Arrangement.spacedBy(if (isRetro) 6.dp else 8.dp)
                    ) {
                        FilterTab.entries.forEach { tab ->
                            val count = when (tab) {
                                FilterTab.ALL -> downloads.size
                                FilterTab.DOWNLOADING -> downloads.count { it.status == TransferStatus.DOWNLOADING }
                                FilterTab.SEEDING -> downloads.count { it.status == TransferStatus.SEEDING }
                                FilterTab.PAUSED -> downloads.count {
                                    it.status == TransferStatus.PAUSED || it.status == TransferStatus.ERROR
                                }
                            }
                            FilterPill(
                                label = tab.label,
                                count = count,
                                selected = selectedFilter == tab,
                                onClick = { selectedFilter = tab }
                            )
                        }
                    }
                    Box(
                        modifier = Modifier
                            .align(Alignment.CenterEnd)
                            .width(12.dp)
                            .height(40.dp)
                            .background(
                                Brush.horizontalGradient(
                                    listOf(Color.Transparent, BgDark)
                                )
                            )
                    )
                }

                if (filteredDownloads.isEmpty()) {
                    Box(
                        modifier = Modifier
                            .fillMaxSize()
                            .padding(horizontal = 28.dp),
                        contentAlignment = Alignment.Center
                    ) {
                        Column(
                            horizontalAlignment = Alignment.CenterHorizontally,
                            verticalArrangement = Arrangement.spacedBy(14.dp)
                        ) {
                            Surface(
                                shape = cardShape,
                                color = CardDark,
                                border = BorderStroke(borderW, BorderDark),
                                modifier = Modifier.size(56.dp)
                            ) {
                                Box(contentAlignment = Alignment.Center) {
                                    Icon(
                                        imageVector = Icons.Rounded.SwapVert,
                                        contentDescription = null,
                                        tint = AccentLavender,
                                        modifier = Modifier.size(26.dp)
                                    )
                                }
                            }
                            Text(
                                text = "No transfers here.",
                                color = TextMain,
                                fontSize = 16.sp,
                                fontWeight = FontWeight.SemiBold,
                                textAlign = TextAlign.Center
                            )
                            Text(
                                text = "Tap + to add a URL or Magnet link, or use a quick action below.",
                                color = TextMuted,
                                fontSize = 13.5.sp,
                                lineHeight = 20.sp,
                                textAlign = TextAlign.Center
                            )
                            Spacer(modifier = Modifier.height(2.dp))
                            Row(
                                horizontalArrangement = Arrangement.spacedBy(10.dp),
                                verticalAlignment = Alignment.CenterVertically
                            ) {
                                Button(
                                    onClick = {
                                        val clip = readClipboardText(context)
                                        if (clip != null) {
                                            viewModel.buildPreviewTask(clip)?.let { previewTask = it }
                                        } else {
                                            Toast.makeText(
                                                context,
                                                "Copy an HTTP or magnet link first",
                                                Toast.LENGTH_SHORT
                                            ).show()
                                        }
                                    },
                                    shape = RoundedCornerShape(compactCorner),
                                    colors = ButtonDefaults.buttonColors(
                                        containerColor = AccentLavender,
                                        contentColor = OnAccent
                                    ),
                                    contentPadding = PaddingValues(horizontal = 16.dp, vertical = 10.dp)
                                ) {
                                    Icon(
                                        Icons.Outlined.ContentPaste,
                                        contentDescription = null,
                                        modifier = Modifier.size(16.dp)
                                    )
                                    Spacer(modifier = Modifier.width(6.dp))
                                    Text("Paste URL", fontSize = 13.sp, fontWeight = FontWeight.SemiBold)
                                }
                                OutlinedButton(
                                    onClick = { torrentPickerLauncher.launch("*/*") },
                                    shape = RoundedCornerShape(compactCorner),
                                    border = BorderStroke(borderW, BorderDark),
                                    contentPadding = PaddingValues(horizontal = 16.dp, vertical = 10.dp)
                                ) {
                                    Icon(
                                        Icons.Outlined.Description,
                                        contentDescription = null,
                                        tint = TextMain,
                                        modifier = Modifier.size(16.dp)
                                    )
                                    Spacer(modifier = Modifier.width(6.dp))
                                    Text(
                                        "Import Torrent",
                                        color = TextMain,
                                        fontSize = 13.sp,
                                        fontWeight = FontWeight.SemiBold
                                    )
                                }
                            }
                        }
                    }
                } else {
                    LazyColumn(
                        modifier = Modifier.fillMaxSize(),
                        contentPadding = PaddingValues(horizontal = 16.dp, vertical = 8.dp),
                        verticalArrangement = Arrangement.spacedBy(12.dp)
                    ) {
                        items(filteredDownloads, key = { it.id }) { task ->
                            val isChecked = task.id in selectedIds
                            BynoxTransferCard(
                                task = task,
                                isSelectionMode = isSelectionMode,
                                isChecked = isChecked,
                                onCardClick = {
                                    if (isSelectionMode) {
                                        selectedIds = if (isChecked) selectedIds - task.id else selectedIds + task.id
                                    } else {
                                        activeDetailTaskId = task.id
                                    }
                                },
                                onCardLongClick = {
                                    selectedIds = if (isChecked) selectedIds - task.id else selectedIds + task.id
                                },
                                onActionClick = { viewModel.togglePauseOrRetry(context, task) }
                            )
                        }
                    }
                }
            } else {
                when (selectedBottomTab) {
                    1 -> SearchAndFeedsScreen(
                        onOpenInBrowser = { targetUrl ->
                            browserUrl = targetUrl
                            selectedBottomTab = 3
                        },
                        onQueueUrl = { url ->
                            previewTask = viewModel.buildPreviewTask(url)
                        }
                    )
                    2 -> SettingsScreen(
                        downloads = downloads,
                        snackbarHostState = snackbarHostState
                    )
                    else -> AdblockBrowserScreen(
                        initialUrl = browserUrl,
                        onGrabLink = { grabbedUrl ->
                            previewTask = viewModel.buildPreviewTask(grabbedUrl)
                            selectedBottomTab = 0
                        },
                        onExitBrowser = { selectedBottomTab = 0 }
                    )
                }
            }
        }

        // 1. Rich Add Menu Sheet (Screenshot 4)
        if (showAddMenuSheet) {
            val clipboardText = remember { readClipboardText(context) }
            ModalBottomSheet(
                onDismissRequest = { showAddMenuSheet = false },
                containerColor = CardDark,
                shape = RoundedCornerShape(topStart = 24.dp, topEnd = 24.dp)
            ) {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 18.dp, vertical = 8.dp),
                    verticalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    Text(
                        text = "Add",
                        fontSize = 18.sp,
                        fontWeight = FontWeight.Bold,
                        color = TextMain,
                        modifier = Modifier.padding(bottom = 8.dp)
                    )

                    AddMenuRow(
                        icon = Icons.Outlined.ContentPaste,
                        title = "Paste link",
                        subtitle = clipboardText ?: "Copy a URL or magnet link first",
                        onClick = {
                            showAddMenuSheet = false
                            clipboardText?.let { viewModel.buildPreviewTask(it)?.let { p -> previewTask = p } }
                        }
                    )
                    AddMenuRow(
                        icon = Icons.Rounded.Link,
                        title = "Type a link",
                        subtitle = "Enter any link, including a magnet link",
                        onClick = {
                            showAddMenuSheet = false
                            linkInput = ""
                            showTypeLinkDialog = true
                        }
                    )
                    AddMenuRow(
                        icon = Icons.Rounded.PlaylistAdd,
                        title = "Add multiple links",
                        subtitle = "Paste a list of URLs or magnet links",
                        onClick = {
                            showAddMenuSheet = false
                            multiLinkInput = ""
                            showMultiLinkDialog = true
                        }
                    )
                    AddMenuRow(
                        icon = Icons.Outlined.Description,
                        title = "Open a .torrent file",
                        subtitle = "Pick one from your phone",
                        onClick = {
                            showAddMenuSheet = false
                            torrentPickerLauncher.launch("*/*")
                        }
                    )
                    AddMenuRow(
                        icon = Icons.Outlined.Search,
                        title = "Find on Search",
                        subtitle = "Look in your sources",
                        onClick = {
                            showAddMenuSheet = false
                            selectedBottomTab = 1
                            showSearchBar = true
                        }
                    )
                    AddMenuRow(
                        icon = Icons.Outlined.Language,
                        title = "Open the browser",
                        subtitle = "Find a file or video on a web page",
                        onClick = {
                            showAddMenuSheet = false
                            selectedBottomTab = 3
                        }
                    )
                    Spacer(modifier = Modifier.height(18.dp))
                }
            }
        }

        // 2. Type Link Dialog -> opens Preview Sheet
        if (showTypeLinkDialog) {
            AlertDialog(
                onDismissRequest = { showTypeLinkDialog = false },
                containerColor = CardDark,
                title = { Text("Enter Link", color = TextMain, fontWeight = FontWeight.Bold) },
                text = {
                    OutlinedTextField(
                        value = linkInput,
                        onValueChange = { linkInput = it },
                        placeholder = { Text("https://... or magnet:?xt=...", color = TextMuted) },
                        singleLine = true
                    )
                },
                confirmButton = {
                    TextButton(
                        onClick = {
                            val built = viewModel.buildPreviewTask(linkInput)
                            showTypeLinkDialog = false
                            if (built != null) previewTask = built
                        }
                    ) {
                        Text("Next", color = AccentLavender, fontWeight = FontWeight.Bold)
                    }
                },
                dismissButton = {
                    TextButton(onClick = { showTypeLinkDialog = false }) {
                        Text("Cancel", color = TextMuted)
                    }
                }
            )
        }

        // 3. Multiple Links Dialog
        if (showMultiLinkDialog) {
            AlertDialog(
                onDismissRequest = { showMultiLinkDialog = false },
                containerColor = CardDark,
                title = { Text("Add Multiple Links", color = TextMain, fontWeight = FontWeight.Bold) },
                text = {
                    OutlinedTextField(
                        value = multiLinkInput,
                        onValueChange = { multiLinkInput = it },
                        placeholder = { Text("One URL or magnet link per line", color = TextMuted) },
                        minLines = 4,
                        maxLines = 8
                    )
                },
                confirmButton = {
                    TextButton(
                        onClick = {
                            multiLinkInput.lines().map { it.trim() }.filter { it.isNotBlank() }.forEach { line ->
                                viewModel.buildPreviewTask(line)?.let { viewModel.startTransfer(context, it) }
                            }
                            showMultiLinkDialog = false
                        }
                    ) {
                        Text("Start All", color = AccentLavender, fontWeight = FontWeight.Bold)
                    }
                },
                dismissButton = {
                    TextButton(onClick = { showMultiLinkDialog = false }) {
                        Text("Cancel", color = TextMuted)
                    }
                }
            )
        }

        // 4. Download Preview Bottom Sheet (Screenshot 5)
        previewTask?.let { currentPreview ->
            var editableName by remember(currentPreview.id) { mutableStateOf(currentPreview.fileName) }
            ModalBottomSheet(
                onDismissRequest = { previewTask = null },
                containerColor = CardDark,
                shape = RoundedCornerShape(topStart = 24.dp, topEnd = 24.dp)
            ) {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 20.dp, vertical = 12.dp),
                    verticalArrangement = Arrangement.spacedBy(12.dp)
                ) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text(
                            text = "BYNOX",
                            fontWeight = FontWeight.ExtraBold,
                            color = TextMain,
                            modifier = Modifier.weight(1f)
                        )
                        IconButton(onClick = { previewTask = null }) {
                            Icon(Icons.Rounded.Close, contentDescription = "Close", tint = TextMuted)
                        }
                    }

                    OutlinedTextField(
                        value = editableName,
                        onValueChange = { editableName = it },
                        label = { Text("File name", color = TextMuted) },
                        singleLine = true,
                        modifier = Modifier.fillMaxWidth()
                    )

                    Text(
                        text = currentPreview.url.substringAfter("://").substringBefore("/"),
                        color = TextMuted,
                        fontSize = 12.sp,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis
                    )
                    Text(
                        text = "Saves to ${currentPreview.savedPathText}",
                        color = TextMuted,
                        fontSize = 12.sp
                    )

                    Button(
                        onClick = {
                            val finalTask = currentPreview.copy(fileName = editableName.ifBlank { currentPreview.fileName })
                            previewTask = null
                            viewModel.startTransfer(context, finalTask)
                        },
                        modifier = Modifier
                            .fillMaxWidth()
                            .height(50.dp),
                        shape = RoundedCornerShape(14.dp),
                        colors = ButtonDefaults.buttonColors(
                            containerColor = AccentLime,
                            contentColor = OnLime
                        )
                    ) {
                        Text("Download", fontWeight = FontWeight.Bold, fontSize = 15.sp)
                    }
                    Spacer(modifier = Modifier.height(14.dp))
                }
            }
        }

        // 5. Remove Transfer Sheet (Screenshot 2)
        if (showRemoveSheet) {
            ModalBottomSheet(
                onDismissRequest = { showRemoveSheet = false },
                containerColor = CardDark,
                shape = RoundedCornerShape(topStart = 24.dp, topEnd = 24.dp)
            ) {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 20.dp, vertical = 12.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp)
                ) {
                    Text(
                        text = "Remove ${selectedIds.size} transfer?",
                        color = TextMain,
                        fontSize = 18.sp,
                        fontWeight = FontWeight.Bold
                    )
                    Text(
                        text = "Downloaded files can stay on your device or be deleted too.",
                        color = TextMuted,
                        fontSize = 13.sp
                    )
                    Spacer(modifier = Modifier.height(4.dp))
                    OutlinedButton(
                        onClick = {
                            viewModel.removeSelected(selectedIds, deleteFiles = false)
                            selectedIds = emptySet()
                            showRemoveSheet = false
                        },
                        modifier = Modifier.fillMaxWidth().height(48.dp),
                        border = BorderStroke(1.dp, BorderDark)
                    ) {
                        Text("Remove (keep files)", color = TextMain, fontWeight = FontWeight.SemiBold)
                    }
                    OutlinedButton(
                        onClick = {
                            showRemoveSheet = false
                            showPermanentDeleteSheet = true
                        },
                        modifier = Modifier.fillMaxWidth().height(48.dp),
                        border = BorderStroke(1.dp, ErrorCoral)
                    ) {
                        Icon(Icons.Outlined.Delete, contentDescription = null, tint = ErrorCoral, modifier = Modifier.size(18.dp))
                        Spacer(modifier = Modifier.width(8.dp))
                        Text("Remove and delete files", color = ErrorCoral, fontWeight = FontWeight.SemiBold)
                    }
                    TextButton(
                        onClick = { showRemoveSheet = false },
                        modifier = Modifier.fillMaxWidth()
                    ) {
                        Text("Cancel", color = TextMuted)
                    }
                }
            }
        }

        // 6. Permanent Delete Confirmation Sheet (Screenshot 3)
        if (showPermanentDeleteSheet) {
            ModalBottomSheet(
                onDismissRequest = { showPermanentDeleteSheet = false },
                containerColor = CardDark,
                shape = RoundedCornerShape(topStart = 24.dp, topEnd = 24.dp)
            ) {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 20.dp, vertical = 12.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp)
                ) {
                    Text(
                        text = "Delete ${selectedIds.size} transfer and files?",
                        color = TextMain,
                        fontSize = 18.sp,
                        fontWeight = FontWeight.Bold
                    )
                    Text(
                        text = "This permanently deletes selected files from your device.",
                        color = TextMuted,
                        fontSize = 13.sp
                    )
                    OutlinedButton(
                        onClick = {
                            viewModel.removeSelected(selectedIds, deleteFiles = true)
                            selectedIds = emptySet()
                            showPermanentDeleteSheet = false
                        },
                        modifier = Modifier.fillMaxWidth().height(48.dp),
                        border = BorderStroke(1.dp, ErrorCoral)
                    ) {
                        Icon(Icons.Outlined.Delete, contentDescription = null, tint = ErrorCoral, modifier = Modifier.size(18.dp))
                        Spacer(modifier = Modifier.width(8.dp))
                        Text("Delete permanently", color = ErrorCoral, fontWeight = FontWeight.Bold)
                    }
                    TextButton(
                        onClick = { showPermanentDeleteSheet = false },
                        modifier = Modifier.fillMaxWidth()
                    ) {
                        Text("Cancel", color = TextMuted)
                    }
                }
            }
        }
    }
}

@Composable
private fun AddMenuRow(
    icon: androidx.compose.ui.graphics.vector.ImageVector,
    title: String,
    subtitle: String,
    onClick: () -> Unit
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(14.dp))
            .clickable(onClick = onClick)
            .padding(horizontal = 10.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        Box(
            modifier = Modifier
                .size(40.dp)
                .clip(RoundedCornerShape(12.dp))
                .background(PillDark),
            contentAlignment = Alignment.Center
        ) {
            Icon(icon, contentDescription = null, tint = TextMuted, modifier = Modifier.size(20.dp))
        }
        Spacer(modifier = Modifier.width(14.dp))
        Column(modifier = Modifier.weight(1f)) {
            Text(text = title, color = TextMain, fontSize = 14.sp, fontWeight = FontWeight.Medium)
            Text(
                text = subtitle,
                color = TextMuted,
                fontSize = 12.sp,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis
            )
        }
        Icon(Icons.Rounded.ChevronRight, contentDescription = null, tint = TextMuted)
    }
}

@Composable
private fun FilterPill(
    label: String,
    count: Int,
    selected: Boolean,
    onClick: () -> Unit
) {
    val palette = activeBynoxPalette
    val isRetro = palette.isRetro
    val pillShape = if (isRetro) RoundedCornerShape(3.dp) else CircleShape
    Surface(
        shape = pillShape,
        color = if (isRetro) {
            if (selected) palette.pill else palette.trackBg
        } else {
            if (selected) AccentLavender.copy(alpha = 0.16f) else CardDark
        },
        border = BorderStroke(
            width = if (isRetro && selected) 1.5.dp else 1.dp,
            color = if (selected) AccentLavender else BorderDark
        ),
        modifier = Modifier
            .clip(pillShape)
            .clickable(onClick = onClick)
    ) {
        Row(
            modifier = Modifier.padding(horizontal = if (isRetro) 9.dp else 11.dp, vertical = if (isRetro) 6.dp else 7.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(if (isRetro) 5.dp else 6.dp)
        ) {
            Text(
                text = if (isRetro) label.uppercase() else label,
                fontSize = if (isRetro) 10.sp else 12.sp,
                maxLines = 1,
                softWrap = false,
                fontWeight = if (selected) FontWeight.Bold else if (isRetro) FontWeight.Medium else FontWeight.Normal,
                color = if (selected) TextMain else TextMuted
            )
            Box(
                modifier = Modifier
                    .clip(RoundedCornerShape(if (isRetro) 2.dp else 6.dp))
                    .background(if (selected) AccentLavender.copy(alpha = 0.24f) else if (isRetro) CardDark else PillDark)
                    .padding(horizontal = 5.dp, vertical = 1.dp)
            ) {
                Text(
                    text = count.toString(),
                    style = BynoxMonoStyle.copy(
                        fontSize = 10.sp,
                        fontWeight = FontWeight.Bold
                    ),
                    color = if (selected) OnAccentContainer else TextMuted
                )
            }
        }
    }
}

private fun diagnosticBadge(task: DownloadTask): Pair<String, Color>? = when (task.diagnostic) {
    TransferDiagnostic.EXPIRED_LINK -> "Expired link" to ErrorCoral
    TransferDiagnostic.STORAGE_ERROR -> "Low storage" to ErrorCoral
    TransferDiagnostic.SCOPED_STORAGE -> "Scoped Storage" to AccentLavender
    TransferDiagnostic.NETWORK_OFFLINE -> "Offline" to ErrorCoral
    TransferDiagnostic.WAITING_WIFI -> "Waiting Wi-Fi" to AccentCyan
    TransferDiagnostic.WAITING_CHARGING -> "Waiting charger" to AccentCyan
    TransferDiagnostic.RETRYING -> (if (task.retryCount > 0) "Retry #${task.retryCount}" else "Retry") to AccentLavender
    TransferDiagnostic.HTTP_ERROR -> "HTTP error" to ErrorCoral
    TransferDiagnostic.NONE -> null
}

@OptIn(androidx.compose.foundation.ExperimentalFoundationApi::class)
@Composable
private fun BynoxTransferCard(
    task: DownloadTask,
    isSelectionMode: Boolean,
    isChecked: Boolean,
    onCardClick: () -> Unit,
    onCardLongClick: () -> Unit,
    onActionClick: () -> Unit
) {
    val palette = activeBynoxPalette
    val isRetro = palette.isRetro
    val isError = task.status == TransferStatus.ERROR
    val barColor = if (isRetro) {
        palette.retroStatusColor(task.status)
    } else {
        when (task.status) {
            TransferStatus.COMPLETED, TransferStatus.SEEDING -> AccentLime
            TransferStatus.ERROR -> ErrorCoral
            TransferStatus.PAUSED -> AccentLavender
            TransferStatus.DOWNLOADING -> AccentCyan
        }
    }
    val badge = diagnosticBadge(task)
    val cardShape = palette.cardShape

    Surface(
        shape = cardShape,
        color = if (isChecked) AccentLavender.copy(alpha = 0.14f) else CardDark,
        border = BorderStroke(
            width = palette.borderWidth,
            color = if (isChecked) AccentLavender else if (isError) ErrorCoral.copy(alpha = 0.6f) else BorderDark
        ),
        modifier = Modifier
            .fillMaxWidth()
            .clip(cardShape)
            .combinedClickable(
                onClick = onCardClick,
                onLongClick = onCardLongClick
            )
    ) {
        Column(
            modifier = Modifier.padding(
                horizontal = if (isRetro) 12.dp else 14.dp,
                vertical = if (isRetro) 10.dp else 14.dp
            ),
            verticalArrangement = Arrangement.spacedBy(if (isRetro) 8.dp else 10.dp)
        ) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                if (isSelectionMode) {
                    Icon(
                        imageVector = if (isChecked) Icons.Rounded.CheckBox else Icons.Rounded.CheckBoxOutlineBlank,
                        contentDescription = null,
                        tint = if (isChecked) AccentLavender else TextMuted,
                        modifier = Modifier.padding(end = 10.dp)
                    )
                } else {
                    Box(
                        modifier = Modifier
                            .size(if (isRetro) 34.dp else 38.dp)
                            .clip(RoundedCornerShape(if (isRetro) 3.dp else 10.dp))
                            .background(if (isRetro) palette.trackBg else PillDark)
                            .then(
                                if (isRetro) Modifier.padding(1.dp) else Modifier
                            ),
                        contentAlignment = Alignment.Center
                    ) {
                        Icon(
                            imageVector = if (task.isTorrent) Icons.Rounded.Hub else Icons.Rounded.Album,
                            contentDescription = null,
                            tint = if (isRetro) barColor else if (task.isTorrent) OnAccentContainer else TextMuted,
                            modifier = Modifier.size(if (isRetro) 18.dp else 20.dp)
                        )
                    }
                    Spacer(modifier = Modifier.width(10.dp))
                }

                Text(
                    text = task.fileName,
                    color = TextMain,
                    fontSize = 14.sp,
                    fontWeight = FontWeight.Medium,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f)
                )

                Spacer(modifier = Modifier.width(8.dp))

                IconButton(
                    onClick = onActionClick,
                    modifier = Modifier.size(32.dp)
                ) {
                    val actionIcon = when (task.status) {
                        TransferStatus.DOWNLOADING, TransferStatus.SEEDING -> Icons.Rounded.Pause
                        TransferStatus.COMPLETED -> Icons.Rounded.CheckCircle
                        else -> Icons.Rounded.Refresh
                    }
                    Icon(
                        imageVector = actionIcon,
                        contentDescription = "Action",
                        tint = if (isRetro) barColor else if (task.status == TransferStatus.COMPLETED) AccentLime else if (isError) ErrorCoral else TextMain,
                        modifier = Modifier.size(20.dp)
                    )
                }
            }

            if (isRetro) {
                RetroSegmentedProgressBar(
                    progress = task.progress,
                    status = task.status,
                    segmentCount = 16,
                    barHeight = 30.dp,
                    segmentGap = 3.5.dp,
                    borderWidth = 3.dp
                )
            } else {
                LinearProgressIndicator(
                    progress = { task.progress },
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(5.dp)
                        .clip(CircleShape),
                    color = barColor,
                    trackColor = PillDark
                )
            }

            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically
            ) {
                Row(
                    modifier = Modifier.weight(1f),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp)
                ) {
                    if (badge != null) {
                        Surface(
                            shape = RoundedCornerShape(if (isRetro) 2.dp else 6.dp),
                            color = badge.second.copy(alpha = 0.16f),
                            border = BorderStroke(1.dp, badge.second.copy(alpha = 0.5f))
                        ) {
                            Text(
                                text = if (isRetro) badge.first.uppercase() else badge.first,
                                fontSize = 10.sp,
                                fontWeight = FontWeight.SemiBold,
                                color = badge.second,
                                modifier = Modifier.padding(horizontal = 6.dp, vertical = 2.dp)
                            )
                        }
                    }
                    Text(
                        text = task.statusMessage,
                        fontSize = 12.sp,
                        color = if (isError) ErrorCoral else TextMuted,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f)
                    )
                }
                Spacer(modifier = Modifier.width(8.dp))
                Text(
                    text = if (task.status == TransferStatus.DOWNLOADING && task.speedBytesPerSec > 0L) {
                        "${(task.progress * 100).toInt()}% • ${formatBytes(task.speedBytesPerSec)}/s"
                    } else if (isRetro) {
                        "${(task.progress * 100).toInt()}% • ${task.totalSizeText}"
                    } else {
                        task.totalSizeText
                    },
                    style = BynoxMonoStyle.copy(
                        fontSize = 11.5.sp,
                        fontWeight = FontWeight.SemiBold
                    ),
                    color = if (isRetro) barColor else OnAccentContainer
                )
            }
        }
    }
}

// 7. Transfer Detail Screen
@Composable
private fun TransferDetailScreen(
    task: DownloadTask,
    onBack: () -> Unit,
    onTogglePlayPause: () -> Unit,
    onOpenFolder: () -> Unit,
    onChangeLink: (String) -> Unit,
    onChangeSpeedLimit: (Long) -> Unit
) {
    val palette = activeBynoxPalette
    val isRetro = palette.isRetro
    val statusColor = palette.retroStatusColor(task.status)
    var showChangeLinkDialog by remember { mutableStateOf(false) }
    var editedLink by remember(task.url) { mutableStateOf(task.url) }
    var showSpeedLimitDialog by remember { mutableStateOf(false) }
    val badge = diagnosticBadge(task)
    val etaText = formatEta(task)

    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(BgDark)
            .statusBarsPadding()
            .navigationBarsPadding()
            .verticalScroll(rememberScrollState())
            .padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp)
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            IconButton(onClick = onBack) {
                Icon(Icons.Rounded.ArrowBack, contentDescription = "Back", tint = TextMain)
            }
            Spacer(modifier = Modifier.weight(1f))
            IconButton(onClick = onTogglePlayPause) {
                Icon(
                    imageVector = if (task.status == TransferStatus.DOWNLOADING) Icons.Rounded.Pause else Icons.Rounded.PlayArrow,
                    contentDescription = "Toggle",
                    tint = if (isRetro) statusColor else TextMain
                )
            }
        }

        Text(
            text = task.fileName,
            color = TextMain,
            fontSize = 19.sp,
            fontWeight = FontWeight.Bold
        )

        if (badge != null && task.errorHint.isNotBlank()) {
            Surface(
                shape = palette.cardShape,
                color = badge.second.copy(alpha = 0.12f),
                border = BorderStroke(palette.borderWidth, badge.second.copy(alpha = 0.55f)),
                modifier = Modifier.fillMaxWidth()
            ) {
                Column(modifier = Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        Icon(
                            imageVector = if (task.status == TransferStatus.ERROR) Icons.Rounded.ErrorOutline else Icons.Outlined.Info,
                            contentDescription = null,
                            tint = badge.second,
                            modifier = Modifier.size(18.dp)
                        )
                        Text(
                            text = if (isRetro) badge.first.uppercase() else badge.first,
                            color = badge.second,
                            fontSize = 13.sp,
                            fontWeight = FontWeight.Bold
                        )
                    }
                    Text(
                        text = task.errorHint,
                        color = TextMain,
                        fontSize = 12.5.sp,
                        lineHeight = 18.sp
                    )
                    if (task.diagnostic == TransferDiagnostic.EXPIRED_LINK) {
                        TextButton(
                            onClick = { showChangeLinkDialog = true },
                            contentPadding = PaddingValues(0.dp)
                        ) {
                            Text("Replace link now", color = badge.second, fontWeight = FontWeight.SemiBold, fontSize = 12.5.sp)
                        }
                    }
                }
            }
        }

        Surface(
            shape = palette.cardShape,
            color = CardDark,
            border = BorderStroke(palette.borderWidth, if (isRetro && task.status == TransferStatus.ERROR) ErrorCoral.copy(alpha = 0.65f) else BorderDark),
            modifier = Modifier.fillMaxWidth()
        ) {
            Column(modifier = Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    Surface(
                        shape = RoundedCornerShape(if (isRetro) 3.dp else 8.dp),
                        color = if (isRetro) statusColor.copy(alpha = 0.16f) else PillDark,
                        border = BorderStroke(1.dp, if (isRetro) statusColor.copy(alpha = 0.6f) else BorderDark)
                    ) {
                        Text(
                            text = if (isRetro) task.status.name else task.status.name.lowercase().replaceFirstChar { it.uppercase() },
                            color = if (isRetro) statusColor else TextMain,
                            style = BynoxMonoStyle.copy(fontSize = 12.sp, fontWeight = FontWeight.SemiBold),
                            modifier = Modifier.padding(horizontal = 10.dp, vertical = 4.dp)
                        )
                    }
                    Text(
                        text = "${(task.progress * 100).toInt()}%",
                        color = if (isRetro) statusColor else TextMain,
                        style = BynoxMonoStyle.copy(
                            fontSize = 20.sp,
                            fontWeight = FontWeight.Bold
                        )
                    )
                }
                if (isRetro) {
                    RetroSegmentedProgressBar(
                        progress = task.progress,
                        status = task.status,
                        segmentCount = 18,
                        barHeight = 38.dp,
                        segmentGap = 4.dp,
                        borderWidth = 3.5.dp
                    )
                } else {
                    LinearProgressIndicator(
                        progress = { task.progress },
                        modifier = Modifier.fillMaxWidth().height(6.dp).clip(CircleShape),
                        color = AccentLavender,
                        trackColor = PillDark
                    )
                }
            }
        }

        Button(
            onClick = onTogglePlayPause,
            modifier = Modifier.fillMaxWidth().height(50.dp),
            shape = palette.buttonShape,
            colors = ButtonDefaults.buttonColors(containerColor = AccentLavender, contentColor = OnAccent)
        ) {
            Icon(
                imageVector = if (task.status == TransferStatus.DOWNLOADING) Icons.Rounded.Pause else Icons.Rounded.PlayArrow,
                contentDescription = null
            )
            Spacer(modifier = Modifier.width(8.dp))
            Text(
                text = when (task.status) {
                    TransferStatus.DOWNLOADING -> if (isRetro) "PAUSE" else "Pause"
                    TransferStatus.ERROR -> if (isRetro) "RETRY" else "Retry"
                    else -> if (isRetro) "RESUME" else "Resume"
                },
                fontWeight = FontWeight.Bold
            )
        }

        OutlinedButton(
            onClick = onOpenFolder,
            modifier = Modifier.fillMaxWidth().height(48.dp),
            shape = palette.buttonShape,
            border = BorderStroke(palette.borderWidth, BorderDark)
        ) {
            Icon(Icons.Outlined.Folder, contentDescription = null, tint = TextMain)
            Spacer(modifier = Modifier.width(8.dp))
            Text(if (isRetro) "OPEN FOLDER" else "Open folder", color = TextMain, fontWeight = FontWeight.SemiBold)
        }

        Row(horizontalArrangement = Arrangement.spacedBy(10.dp), modifier = Modifier.fillMaxWidth()) {
            StatTile(
                label = "Speed",
                value = if (task.speedBytesPerSec > 0L) "${formatBytes(task.speedBytesPerSec)}/s" else "—",
                valueColor = if (isRetro) palette.lime else AccentCyan,
                modifier = Modifier.weight(1f)
            )
            StatTile(
                label = "Time left",
                value = etaText,
                valueColor = TextMain,
                modifier = Modifier.weight(1f)
            )
        }

        Row(horizontalArrangement = Arrangement.spacedBy(10.dp), modifier = Modifier.fillMaxWidth()) {
            StatTile(
                label = "Downloaded",
                value = "${formatBytes(task.downloadedBytes)} of ${task.totalSizeText}",
                valueColor = TextMain,
                modifier = Modifier.weight(1f)
            )
            StatTile(
                label = "Connections",
                value = if (task.connectionsCount > 0) task.connectionsCount.toString() else "—",
                valueColor = TextMain,
                modifier = Modifier.weight(1f)
            )
        }

        Surface(
            shape = palette.cardShape,
            color = CardDark,
            border = BorderStroke(palette.borderWidth, BorderDark),
            modifier = Modifier.fillMaxWidth()
        ) {
            Row(modifier = Modifier.padding(14.dp).fillMaxWidth()) {
                Column(modifier = Modifier.weight(1f)) {
                    Text(if (isRetro) "ELAPSED" else "Downloading for", color = TextMuted, fontSize = if (isRetro) 10.5.sp else 12.sp)
                    Text(
                        "${task.elapsedSeconds} s",
                        color = TextMain,
                        style = BynoxMonoStyle.copy(fontSize = 14.sp, fontWeight = FontWeight.Bold)
                    )
                }
                Column(modifier = Modifier.weight(1f)) {
                    Text(if (isRetro) "AVG SPEED" else "Avg download", color = TextMuted, fontSize = if (isRetro) 10.5.sp else 12.sp)
                    Text(
                        text = if (task.avgSpeedBytesPerSec > 0L) "${formatBytes(task.avgSpeedBytesPerSec)}/s" else "—",
                        color = TextMain,
                        style = BynoxMonoStyle.copy(fontSize = 14.sp, fontWeight = FontWeight.Bold)
                    )
                }
            }
        }

        InfoRowCard(
            title = "Link",
            value = task.url.substringAfter("://").substringBefore("/"),
            trailingActionText = "Change",
            onClick = { showChangeLinkDialog = true }
        )
        InfoRowCard(title = "Saved to", value = task.savedPathText)
        InfoRowCard(title = "Started", value = task.startedAtText.ifBlank { "Just now" })
        InfoRowCard(
            title = "Speed limit",
            value = if (task.speedLimitBytesPerSec > 0L) "${formatBytes(task.speedLimitBytesPerSec)}/s" else "No limit",
            onClick = { showSpeedLimitDialog = true }
        )
    }

    if (showChangeLinkDialog) {
        AlertDialog(
            onDismissRequest = { showChangeLinkDialog = false },
            containerColor = CardDark,
            shape = palette.cardShape,
            title = { Text("Update Link", color = TextMain) },
            text = {
                OutlinedTextField(
                    value = editedLink,
                    onValueChange = { editedLink = it },
                    singleLine = true
                )
            },
            confirmButton = {
                TextButton(
                    onClick = {
                        onChangeLink(editedLink)
                        showChangeLinkDialog = false
                    }
                ) { Text("Save", color = AccentLavender) }
            },
            dismissButton = {
                TextButton(onClick = { showChangeLinkDialog = false }) { Text("Cancel", color = TextMuted) }
            }
        )
    }

    if (showSpeedLimitDialog) {
        val options = listOf(
            "No limit" to 0L,
            "256 KB/s" to 256L * 1024L,
            "1 MB/s" to 1024L * 1024L,
            "5 MB/s" to 5L * 1024L * 1024L
        )
        AlertDialog(
            onDismissRequest = { showSpeedLimitDialog = false },
            containerColor = CardDark,
            shape = palette.cardShape,
            title = { Text("Speed Limit", color = TextMain) },
            text = {
                Column {
                    options.forEach { (label, bytes) ->
                        TextButton(
                            onClick = {
                                onChangeSpeedLimit(bytes)
                                showSpeedLimitDialog = false
                            },
                            modifier = Modifier.fillMaxWidth()
                        ) {
                            Text(label, color = TextMain)
                        }
                    }
                }
            },
            confirmButton = {
                TextButton(onClick = { showSpeedLimitDialog = false }) { Text("Close", color = TextMuted) }
            }
        )
    }
}

@Composable
private fun StatTile(
    label: String,
    value: String,
    valueColor: Color,
    modifier: Modifier = Modifier
) {
    val palette = activeBynoxPalette
    val isRetro = palette.isRetro
    Surface(
        shape = palette.cardShape,
        color = CardDark,
        border = BorderStroke(palette.borderWidth, BorderDark),
        modifier = modifier
    ) {
        Column(modifier = Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            Text(text = if (isRetro) label.uppercase() else label, color = TextMuted, fontSize = if (isRetro) 10.5.sp else 12.sp)
            Text(
                text = value,
                color = valueColor,
                style = BynoxMonoStyle.copy(fontSize = 13.5.sp, fontWeight = FontWeight.Bold)
            )
        }
    }
}

@Composable
private fun InfoRowCard(
    title: String,
    value: String,
    trailingActionText: String? = null,
    onClick: (() -> Unit)? = null
) {
    val palette = activeBynoxPalette
    val isRetro = palette.isRetro
    Surface(
        shape = palette.cardShape,
        color = CardDark,
        border = BorderStroke(palette.borderWidth, BorderDark),
        modifier = Modifier
            .fillMaxWidth()
            .then(if (onClick != null) Modifier.clickable(onClick = onClick) else Modifier)
    ) {
        Row(
            modifier = Modifier.padding(14.dp),
            verticalAlignment = Alignment.CenterVertically
        ) {
            Column(modifier = Modifier.weight(1f)) {
                Text(text = if (isRetro) title.uppercase() else title, color = TextMuted, fontSize = if (isRetro) 10.5.sp else 12.sp)
                Spacer(modifier = Modifier.height(2.dp))
                Text(
                    text = value,
                    color = TextMain,
                    fontSize = 14.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
            }
            if (trailingActionText != null) {
                Text(
                    text = trailingActionText,
                    color = AccentLavender,
                    fontWeight = FontWeight.SemiBold,
                    fontSize = 13.sp
                )
                Icon(Icons.Rounded.ChevronRight, contentDescription = null, tint = TextMuted)
            } else if (onClick != null) {
                Icon(Icons.Rounded.ChevronRight, contentDescription = null, tint = TextMuted)
            }
        }
    }
}

private fun readClipboardText(context: Context): String? {
    val clipboard = context.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager ?: return null
    val item = clipboard.primaryClip?.getItemAt(0) ?: return null
    val text = item.coerceToText(context)?.toString()?.trim().orEmpty()
    return text.takeIf { it.startsWith("http", ignoreCase = true) || it.startsWith("magnet:", ignoreCase = true) }
}