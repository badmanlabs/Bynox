#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::collections::HashMap;
use std::env;
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use bynox_core::categories::{resolve_output_path, DownloadCategory};
use bynox_core::http_dl::{
    download_http, parse_content_disposition, probe_http, DownloadOptions, ParsedUrl, SpeedLimiter,
};
use bynox_core::multi_net::{
    discover_adapters, AllowancePeriod, ChunkPlanner, ChunkStatus, DataAllowance, DayTimeSchedule,
    NetworkAdapter, SlowModeConfig,
};
use bynox_core::nzb::parse_nzb;
use bynox_core::storage::{json_escape, parse_json, JsonValue};
use bynox_core::torrent::{MagnetLink, TorrentMetadata};
use eframe::egui::{self, Color32, RichText, Rounding, Stroke, Vec2};

const CAPTURE_PORT: u16 = 47621;
const DAY_NAMES: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ThemeMode {
    Oled,
    Dim,
    Light,
}

impl ThemeMode {
    fn as_str(&self) -> &'static str {
        match self {
            ThemeMode::Oled => "oled",
            ThemeMode::Dim => "dim",
            ThemeMode::Light => "light",
        }
    }

    fn from_str(s: &str) -> Self {
        match s {
            "oled" => ThemeMode::Oled,
            "light" => ThemeMode::Light,
            _ => ThemeMode::Dim,
        }
    }

    fn label(&self) -> &'static str {
        match self {
            ThemeMode::Oled => "OLED",
            ThemeMode::Dim => "Dim",
            ThemeMode::Light => "Light",
        }
    }
}

const BYNOX_ICON_RGBA: &[u8] = include_bytes!("../assets/bynox_64.rgba");
const BYNOX_ICON_DIM: u32 = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AccentColor {
    Violet,
    Cyan,
    Blue,
    Emerald,
    Rose,
    Amber,
}

impl AccentColor {
    const ALL: [AccentColor; 6] = [
        AccentColor::Violet,
        AccentColor::Cyan,
        AccentColor::Blue,
        AccentColor::Emerald,
        AccentColor::Rose,
        AccentColor::Amber,
    ];

    fn as_str(&self) -> &'static str {
        match self {
            AccentColor::Violet => "violet",
            AccentColor::Cyan => "cyan",
            AccentColor::Blue => "blue",
            AccentColor::Emerald => "emerald",
            AccentColor::Rose => "rose",
            AccentColor::Amber => "amber",
        }
    }

    fn from_str(s: &str) -> Self {
        match s {
            "cyan" => AccentColor::Cyan,
            "blue" => AccentColor::Blue,
            "emerald" => AccentColor::Emerald,
            "rose" => AccentColor::Rose,
            "amber" => AccentColor::Amber,
            _ => AccentColor::Violet,
        }
    }

    fn label(&self) -> &'static str {
        match self {
            AccentColor::Violet => "Violet",
            AccentColor::Cyan => "Cyan",
            AccentColor::Blue => "Blue",
            AccentColor::Emerald => "Emerald",
            AccentColor::Rose => "Rose",
            AccentColor::Amber => "Amber",
        }
    }

    fn color(&self, is_dark: bool) -> Color32 {
        match (self, is_dark) {
            (AccentColor::Violet, true) => Color32::from_rgb(167, 139, 250),
            (AccentColor::Violet, false) => Color32::from_rgb(109, 40, 217),
            (AccentColor::Cyan, true) => Color32::from_rgb(34, 211, 238),
            (AccentColor::Cyan, false) => Color32::from_rgb(8, 145, 178),
            (AccentColor::Blue, true) => Color32::from_rgb(96, 165, 250),
            (AccentColor::Blue, false) => Color32::from_rgb(37, 99, 235),
            (AccentColor::Emerald, true) => Color32::from_rgb(52, 211, 153),
            (AccentColor::Emerald, false) => Color32::from_rgb(5, 150, 105),
            (AccentColor::Rose, true) => Color32::from_rgb(251, 113, 133),
            (AccentColor::Rose, false) => Color32::from_rgb(225, 29, 72),
            (AccentColor::Amber, true) => Color32::from_rgb(251, 191, 36),
            (AccentColor::Amber, false) => Color32::from_rgb(217, 119, 6),
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Palette {
    is_dark: bool,
    bg: Color32,
    panel: Color32,
    card: Color32,
    pill: Color32,
    border: Color32,
    accent: Color32,
    on_accent: Color32,
    cyan: Color32,
    lime: Color32,
    amber: Color32,
    coral: Color32,
    text: Color32,
    muted: Color32,
}

fn palette_for(mode: ThemeMode, accent_choice: AccentColor) -> Palette {
    let is_dark = mode != ThemeMode::Light;
    let accent = accent_choice.color(is_dark);
    let on_accent = if !is_dark {
        Color32::WHITE
    } else {
        Color32::from_rgb(10, 11, 15)
    };
    match mode {
        ThemeMode::Oled => Palette {
            is_dark: true,
            bg: Color32::from_rgb(0, 0, 0),
            panel: Color32::from_rgb(9, 10, 15),
            card: Color32::from_rgb(14, 16, 22),
            pill: Color32::from_rgb(24, 28, 38),
            border: Color32::from_rgb(38, 43, 59),
            accent,
            on_accent,
            cyan: Color32::from_rgb(34, 211, 238),
            lime: Color32::from_rgb(163, 230, 53),
            amber: Color32::from_rgb(251, 191, 36),
            coral: Color32::from_rgb(248, 113, 113),
            text: Color32::from_rgb(246, 247, 250),
            muted: Color32::from_rgb(148, 158, 178),
        },
        ThemeMode::Dim => Palette {
            is_dark: true,
            bg: Color32::from_rgb(11, 13, 20),
            panel: Color32::from_rgb(16, 19, 29),
            card: Color32::from_rgb(21, 25, 37),
            pill: Color32::from_rgb(29, 34, 49),
            border: Color32::from_rgb(44, 51, 71),
            accent,
            on_accent,
            cyan: Color32::from_rgb(34, 211, 238),
            lime: Color32::from_rgb(163, 230, 53),
            amber: Color32::from_rgb(251, 191, 36),
            coral: Color32::from_rgb(248, 113, 113),
            text: Color32::from_rgb(243, 245, 249),
            muted: Color32::from_rgb(148, 160, 184),
        },
        ThemeMode::Light => Palette {
            is_dark: false,
            bg: Color32::from_rgb(243, 245, 250),
            panel: Color32::from_rgb(235, 239, 247),
            card: Color32::from_rgb(255, 255, 255),
            pill: Color32::from_rgb(230, 235, 245),
            border: Color32::from_rgb(212, 219, 232),
            accent,
            on_accent,
            cyan: Color32::from_rgb(8, 145, 178),
            lime: Color32::from_rgb(77, 124, 15),
            amber: Color32::from_rgb(217, 119, 6),
            coral: Color32::from_rgb(220, 38, 38),
            text: Color32::from_rgb(17, 24, 39),
            muted: Color32::from_rgb(90, 101, 121),
        },
    }
}

fn apply_egui_theme(ctx: &egui::Context, p: Palette) {
    let mut visuals = if p.is_dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    visuals.panel_fill = p.panel;
    visuals.window_fill = p.card;
    visuals.extreme_bg_color = p.bg;
    visuals.faint_bg_color = p.pill;
    visuals.selection.bg_fill = p.accent;
    visuals.selection.stroke = Stroke::new(1.0_f32, p.on_accent);
    visuals.window_stroke = Stroke::new(1.0_f32, p.border);
    visuals.window_rounding = Rounding::same(14.0_f32);
    visuals.widgets.noninteractive.bg_fill = p.card;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.border);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.text);
    visuals.widgets.inactive.bg_fill = p.pill;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, p.border);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, p.text);
    visuals.widgets.inactive.rounding = Rounding::same(9.0_f32);
    visuals.widgets.hovered.bg_fill = p.pill;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.2_f32, p.accent);
    visuals.widgets.hovered.rounding = Rounding::same(9.0_f32);
    visuals.widgets.active.bg_fill = p.accent;
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, p.on_accent);
    visuals.widgets.active.rounding = Rounding::same(9.0_f32);
    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = Vec2::new(10.0_f32, 10.0_f32);
    style.spacing.button_padding = Vec2::new(14.0_f32, 8.0_f32);
    style.spacing.interact_size = Vec2::new(44.0_f32, 34.0_f32);
    style.spacing.indent = 18.0_f32;
    style.text_styles.insert(egui::TextStyle::Heading, egui::FontId::proportional(24.0_f32));
    style.text_styles.insert(egui::TextStyle::Body, egui::FontId::proportional(14.5_f32));
    style.text_styles.insert(egui::TextStyle::Button, egui::FontId::proportional(13.5_f32));
    style.text_styles.insert(egui::TextStyle::Small, egui::FontId::proportional(12.0_f32));
    style.text_styles.insert(egui::TextStyle::Monospace, egui::FontId::monospace(13.0_f32));
    ctx.set_style(style);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NavView {
    Transfers,
    Networks,
    Bandwidth,
    Browser,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FilterTab {
    All,
    Active,
    Queued,
    Paused,
    Completed,
    Failed,
}

#[derive(Debug, Clone)]
struct DesktopSettings {
    theme: ThemeMode,
    accent: AccentColor,
    download_dir: String,
    organize_by_category: bool,
    max_concurrent: usize,
    default_streams: usize, // 0 = Auto
    hedge_enabled: bool,
    global_speed_limit_bps: u64,
    slow_mode: SlowModeConfig,
    allowance: DataAllowance,
    schedule: DayTimeSchedule,
    capture_min_bytes: u64,
    capture_excluded_hosts: String,
}

impl Default for DesktopSettings {
    fn default() -> Self {
        Self {
            theme: ThemeMode::Dim,
            accent: AccentColor::Violet,
            download_dir: default_downloads_dir().to_string_lossy().to_string(),
            organize_by_category: true,
            max_concurrent: 3,
            default_streams: 0,
            hedge_enabled: true,
            global_speed_limit_bps: 0,
            slow_mode: SlowModeConfig::default(),
            allowance: DataAllowance::default(),
            schedule: DayTimeSchedule::default(),
            capture_min_bytes: 1024 * 1024,
            capture_excluded_hosts: String::new(),
        }
    }
}

#[derive(Debug, Clone)]
struct DesktopTask {
    id: u64,
    title: String,
    url: String,
    kind: String,
    category: String,
    output_path: String,
    status: String, // queued, downloading, paused, completed, failed
    status_message: String,
    total_bytes: u64,
    downloaded_bytes: u64,
    speed_bps: u64,
    speed_limit_bps: u64,
    streams: usize,
    selected_networks: Vec<String>,
    adapter_bytes: HashMap<String, u64>,
    chunk_states: Vec<u8>,
    cookies: String,
    referer: String,
    user_agent: String,
    files_preview: Vec<(String, u64, bool)>,
    checked: bool,
    created_at: u64,
}

struct RuntimeHandle {
    cancel: Arc<AtomicBool>,
}

struct CoreState {
    next_id: u64,
    settings: DesktopSettings,
    adapters: Vec<NetworkAdapter>,
    tasks: Vec<DesktopTask>,
    runtimes: HashMap<u64, RuntimeHandle>,
    state_file: PathBuf,
    toast: Option<(String, Instant)>,
}

impl CoreState {
    fn new() -> Self {
        let mut s = Self {
            next_id: 1,
            settings: DesktopSettings::default(),
            adapters: discover_adapters(),
            tasks: Vec::new(),
            runtimes: HashMap::new(),
            state_file: config_dir().join("state.json"),
            toast: None,
        };
        s.load_from_disk();
        s
    }

    fn set_toast(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), Instant::now()));
    }

    fn effective_global_limit(&self) -> u64 {
        self.settings
            .slow_mode
            .effective_limit(self.settings.global_speed_limit_bps)
    }

    fn save_to_disk(&self) {
        if let Some(parent) = self.state_file.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let tmp = self.state_file.with_extension("json.tmp");
        if fs::write(&tmp, self.export_json()).is_ok() {
            let _ = fs::rename(&tmp, &self.state_file);
        }
    }

    fn export_json(&self) -> String {
        let tasks_json = self
            .tasks
            .iter()
            .map(|t| {
                format!(
                    "{{\"id\":{},\"title\":{},\"url\":{},\"kind\":{},\"category\":{},\"outputPath\":{},\"status\":{},\"totalBytes\":{},\"downloadedBytes\":{},\"speedLimitBps\":{},\"streams\":{},\"createdAt\":{}}}",
                    t.id,
                    json_escape(&t.title),
                    json_escape(&t.url),
                    json_escape(&t.kind),
                    json_escape(&t.category),
                    json_escape(&t.output_path),
                    json_escape(&t.status),
                    t.total_bytes,
                    t.downloaded_bytes,
                    t.speed_limit_bps,
                    t.streams,
                    t.created_at
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        format!(
            "{{\"version\":1,\"secretsIncluded\":false,\"settings\":{{\"theme\":{},\"accent\":{},\"downloadDir\":{},\"organizeByCategory\":{},\"maxConcurrent\":{},\"defaultStreams\":{},\"hedgeEnabled\":{},\"globalSpeedLimitBps\":{},\"slowModeEnabled\":{},\"slowModeLimitBps\":{},\"allowanceEnabled\":{},\"allowancePeriod\":{},\"allowanceLimitBytes\":{},\"allowanceUsedBytes\":{},\"scheduleEnabled\":{},\"scheduleStartMinute\":{},\"scheduleEndMinute\":{},\"scheduleDaysMask\":{},\"captureMinBytes\":{},\"captureExcludedHosts\":{}}},\"tasks\":[{tasks_json}]}}",
            json_escape(self.settings.theme.as_str()),
            json_escape(self.settings.accent.as_str()),
            json_escape(&self.settings.download_dir),
            self.settings.organize_by_category,
            self.settings.max_concurrent,
            self.settings.default_streams,
            self.settings.hedge_enabled,
            self.settings.global_speed_limit_bps,
            self.settings.slow_mode.enabled,
            self.settings.slow_mode.limit_bytes_per_sec,
            self.settings.allowance.enabled,
            json_escape(self.settings.allowance.period.as_str()),
            self.settings.allowance.limit_bytes,
            self.settings.allowance.used_bytes,
            self.settings.schedule.enabled,
            self.settings.schedule.start_minute,
            self.settings.schedule.end_minute,
            self.settings.schedule.days_mask,
            self.settings.capture_min_bytes,
            json_escape(&self.settings.capture_excluded_hosts),
        )
    }

    fn load_from_disk(&mut self) {
        let Ok(raw) = fs::read_to_string(&self.state_file) else {
            return;
        };
        let Ok(root) = parse_json(&raw) else {
            return;
        };
        if let Some(st) = root.get("settings") {
            if let Some(v) = st.get("theme").and_then(|v| v.as_str()) {
                self.settings.theme = ThemeMode::from_str(v);
            }
            if let Some(v) = st.get("accent").and_then(|v| v.as_str()) {
                self.settings.accent = AccentColor::from_str(v);
            }
            if let Some(v) = st.get("downloadDir").and_then(|v| v.as_str()) {
                if !v.is_empty() {
                    self.settings.download_dir = v.to_string();
                }
            }
            if let Some(v) = st.get("organizeByCategory").and_then(|v| v.as_bool()) {
                self.settings.organize_by_category = v;
            }
            if let Some(v) = st.get("maxConcurrent").and_then(|v| v.as_u64()) {
                self.settings.max_concurrent = (v as usize).clamp(1, 16);
            }
            if let Some(v) = st.get("defaultStreams").and_then(|v| v.as_u64()) {
                self.settings.default_streams = (v as usize).min(16);
            }
            if let Some(v) = st.get("hedgeEnabled").and_then(|v| v.as_bool()) {
                self.settings.hedge_enabled = v;
            }
            if let Some(v) = st.get("globalSpeedLimitBps").and_then(|v| v.as_u64()) {
                self.settings.global_speed_limit_bps = v;
            }
            if let Some(v) = st.get("slowModeEnabled").and_then(|v| v.as_bool()) {
                self.settings.slow_mode.enabled = v;
            }
            if let Some(v) = st.get("slowModeLimitBps").and_then(|v| v.as_u64()) {
                self.settings.slow_mode.limit_bytes_per_sec = v.max(16 * 1024);
            }
            if let Some(v) = st.get("allowanceEnabled").and_then(|v| v.as_bool()) {
                self.settings.allowance.enabled = v;
            }
            if let Some(v) = st.get("allowancePeriod").and_then(|v| v.as_str()) {
                self.settings.allowance.period = match v {
                    "weekly" => AllowancePeriod::Weekly,
                    "monthly" => AllowancePeriod::Monthly,
                    _ => AllowancePeriod::Daily,
                };
            }
            if let Some(v) = st.get("allowanceLimitBytes").and_then(|v| v.as_u64()) {
                self.settings.allowance.limit_bytes = v;
            }
            if let Some(v) = st.get("allowanceUsedBytes").and_then(|v| v.as_u64()) {
                self.settings.allowance.used_bytes = v;
            }
            if let Some(v) = st.get("scheduleEnabled").and_then(|v| v.as_bool()) {
                self.settings.schedule.enabled = v;
            }
            if let Some(v) = st.get("scheduleStartMinute").and_then(|v| v.as_u64()) {
                self.settings.schedule.start_minute = (v as u16) % 1440;
            }
            if let Some(v) = st.get("scheduleEndMinute").and_then(|v| v.as_u64()) {
                self.settings.schedule.end_minute = (v as u16) % 1440;
            }
            if let Some(v) = st.get("scheduleDaysMask").and_then(|v| v.as_u64()) {
                self.settings.schedule.days_mask = (v as u8) & 0x7F;
            }
            if let Some(v) = st.get("captureMinBytes").and_then(|v| v.as_u64()) {
                self.settings.capture_min_bytes = v;
            }
            if let Some(v) = st.get("captureExcludedHosts").and_then(|v| v.as_str()) {
                self.settings.capture_excluded_hosts = v.to_string();
            }
        }
        if let Some(JsonValue::Array(arr)) = root.get("tasks") {
            let mut max_id = 0_u64;
            for item in arr {
                let id = item.get("id").and_then(|v| v.as_u64()).unwrap_or(0);
                if id == 0 {
                    continue;
                }
                max_id = max_id.max(id);
                let raw_status = item.get("status").and_then(|v| v.as_str()).unwrap_or("paused");
                let status = if raw_status == "downloading" {
                    "paused".to_string()
                } else {
                    raw_status.to_string()
                };
                self.tasks.push(DesktopTask {
                    id,
                    title: item.get("title").and_then(|v| v.as_str()).unwrap_or("Download").to_string(),
                    url: item.get("url").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                    kind: item.get("kind").and_then(|v| v.as_str()).unwrap_or("http").to_string(),
                    category: item.get("category").and_then(|v| v.as_str()).unwrap_or("Other").to_string(),
                    output_path: item.get("outputPath").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                    status,
                    status_message: "Restored".to_string(),
                    total_bytes: item.get("totalBytes").and_then(|v| v.as_u64()).unwrap_or(0),
                    downloaded_bytes: item.get("downloadedBytes").and_then(|v| v.as_u64()).unwrap_or(0),
                    speed_bps: 0,
                    speed_limit_bps: item.get("speedLimitBps").and_then(|v| v.as_u64()).unwrap_or(0),
                    streams: item.get("streams").and_then(|v| v.as_u64()).unwrap_or(0) as usize,
                    selected_networks: Vec::new(),
                    adapter_bytes: HashMap::new(),
                    chunk_states: Vec::new(),
                    cookies: String::new(),
                    referer: String::new(),
                    user_agent: String::new(),
                    files_preview: Vec::new(),
                    checked: false,
                    created_at: item.get("createdAt").and_then(|v| v.as_u64()).unwrap_or(0),
                });
            }
            self.next_id = max_id + 1;
        }
    }
}

struct BynoxApp {
    state: Arc<Mutex<CoreState>>,
    view: NavView,
    filter: FilterTab,
    search: String,
    active_detail_id: Option<u64>,
    relink_input: String,
    task_limit_kb_input: String,
    show_new_dialog: bool,
    new_url: String,
    new_filename: String,
    new_streams: usize,
    new_cookies: String,
    new_referer: String,
    new_selected_nets: Vec<String>,
    last_theme: Option<ThemeMode>,
    last_accent: Option<AccentColor>,
    logo_texture: Option<egui::TextureHandle>,
    has_curl: bool,
}

impl BynoxApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let state = Arc::new(Mutex::new(CoreState::new()));
        let default_nets: Vec<String> = state
            .lock()
            .unwrap()
            .adapters
            .iter()
            .filter(|a| a.enabled)
            .map(|a| a.id.clone())
            .collect();
        let img = egui::ColorImage::from_rgba_unmultiplied(
            [BYNOX_ICON_DIM as usize, BYNOX_ICON_DIM as usize],
            BYNOX_ICON_RGBA,
        );
        let logo_texture = Some(cc.egui_ctx.load_texture(
            "bynox_logo",
            img,
            egui::TextureOptions::LINEAR,
        ));
        spawn_capture_listener(Arc::clone(&state));
        Self {
            state,
            view: NavView::Transfers,
            filter: FilterTab::All,
            search: String::new(),
            active_detail_id: None,
            relink_input: String::new(),
            task_limit_kb_input: "0".to_string(),
            show_new_dialog: false,
            new_url: String::new(),
            new_filename: String::new(),
            new_streams: 0,
            new_cookies: String::new(),
            new_referer: String::new(),
            new_selected_nets: default_nets,
            last_theme: None,
            last_accent: None,
            logo_texture,
            has_curl: has_curl_binary(),
        }
    }

    fn open_detail(&mut self, task: &DesktopTask) {
        self.active_detail_id = Some(task.id);
        self.relink_input = task.url.clone();
        self.task_limit_kb_input = (task.speed_limit_bps / 1024).to_string();
    }
}

impl eframe::App for BynoxApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let (theme, accent) = {
            let st = self.state.lock().unwrap();
            (st.settings.theme, st.settings.accent)
        };
        let p = palette_for(theme, accent);
        if self.last_theme != Some(theme) || self.last_accent != Some(accent) {
            apply_egui_theme(ctx, p);
            self.last_theme = Some(theme);
            self.last_accent = Some(accent);
        }

        // Handle Esc key smoothly inside the native app
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            if self.show_new_dialog {
                self.show_new_dialog = false;
            } else if self.active_detail_id.is_some() {
                self.active_detail_id = None;
            } else if self.view != NavView::Transfers {
                self.view = NavView::Transfers;
            }
        }

        let (total_speed, eff_limit, total_tasks, enabled_nets, any_active, slow_on) = {
            let st = self.state.lock().unwrap();
            (
                st.tasks.iter().map(|t| t.speed_bps).sum::<u64>(),
                st.effective_global_limit(),
                st.tasks.len(),
                st.adapters.iter().filter(|a| a.enabled).count(),
                st.tasks.iter().any(|t| t.status == "downloading"),
                st.settings.slow_mode.enabled,
            )
        };
        if any_active {
            ctx.request_repaint_after(Duration::from_millis(250));
        } else {
            ctx.request_repaint_after(Duration::from_millis(1200));
        }

        // LEFT SIDEBAR
        egui::SidePanel::left("sidebar")
            .resizable(false)
            .exact_width(252.0)
            .frame(egui::Frame::none().fill(p.panel).inner_margin(18.0_f32).stroke(Stroke::new(1.0_f32, p.border)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if let Some(tex) = &self.logo_texture {
                        ui.image((tex.id(), Vec2::splat(40.0_f32)));
                    } else {
                        let (rect, _) = ui.allocate_exact_size(Vec2::splat(40.0_f32), egui::Sense::hover());
                        ui.painter().rect_filled(rect, Rounding::same(11.0_f32), p.accent);
                        ui.painter().text(
                            rect.center(),
                            egui::Align2::CENTER_CENTER,
                            "B",
                            egui::FontId::proportional(20.0_f32),
                            p.on_accent,
                        );
                    }
                    ui.add_space(4.0_f32);
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Bynox").size(20.0_f32).strong().color(p.text));
                        ui.label(RichText::new("Download Manager  •  v0.3").size(11.5_f32).color(p.muted));
                    });
                });
                ui.add_space(22.0_f32);

                let nav_items = [
                    (NavView::Transfers, format!("Transfers  ({total_tasks})")),
                    (NavView::Networks, format!("Networks  ({enabled_nets})")),
                    (NavView::Bandwidth, "Bandwidth & Schedule".to_string()),
                    (NavView::Browser, "Browser Capture".to_string()),
                    (NavView::Settings, "Settings & Backup".to_string()),
                ];
                for (view, label) in nav_items {
                    let selected = self.view == view;
                    let fill = if selected { p.accent.linear_multiply(0.18) } else { Color32::TRANSPARENT };
                    let stroke = if selected { Stroke::new(1.0_f32, p.accent.linear_multiply(0.55)) } else { Stroke::NONE };
                    let txt_color = if selected { p.text } else { p.muted };
                    let btn = egui::Button::new(
                        RichText::new(if selected { format!("▌  {label}") } else { format!("   {label}") })
                            .color(if selected { p.accent } else { txt_color })
                            .strong()
                            .size(14.0_f32),
                    )
                    .fill(fill)
                    .stroke(stroke)
                    .rounding(Rounding::same(11.0_f32))
                    .min_size(Vec2::new(ui.available_width(), 40.0_f32));
                    if ui.add(btn).clicked() {
                        self.view = view;
                    }
                    ui.add_space(4.0_f32);
                }

                ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                    // Quick Theme Switcher (OLED / Dim / Light)
                    ui.horizontal(|ui| {
                        let w = (ui.available_width() - 12.0_f32) / 3.0_f32;
                        for mode in [ThemeMode::Oled, ThemeMode::Dim, ThemeMode::Light] {
                            let active = theme == mode;
                            let b = egui::Button::new(
                                RichText::new(mode.label())
                                    .size(12.0_f32)
                                    .strong()
                                    .color(if active { p.on_accent } else { p.muted }),
                            )
                            .fill(if active { p.accent } else { p.card })
                            .stroke(Stroke::new(1.0_f32, if active { p.accent } else { p.border }))
                            .rounding(Rounding::same(9.0_f32))
                            .min_size(Vec2::new(w, 32.0_f32));
                            if ui.add(b).clicked() {
                                let mut st = self.state.lock().unwrap();
                                st.settings.theme = mode;
                                st.save_to_disk();
                            }
                        }
                    });
                    ui.add_space(8.0_f32);

                    // Slow Mode Toggle
                    let sm_btn = egui::Button::new(
                        RichText::new(if slow_on { "Slow Mode: ON" } else { "Slow Mode: OFF" })
                            .size(13.0_f32)
                            .strong()
                            .color(if slow_on { p.amber } else { p.text }),
                    )
                    .fill(if slow_on { p.amber.linear_multiply(0.16) } else { p.card })
                    .stroke(Stroke::new(1.0_f32, if slow_on { p.amber } else { p.border }))
                    .rounding(Rounding::same(11.0_f32))
                    .min_size(Vec2::new(ui.available_width(), 38.0_f32));
                    if ui.add(sm_btn).clicked() {
                        let mut st = self.state.lock().unwrap();
                        st.settings.slow_mode.enabled = !st.settings.slow_mode.enabled;
                        st.save_to_disk();
                    }
                    ui.add_space(8.0_f32);

                    // Combined Speed Card
                    egui::Frame::none()
                        .fill(p.card)
                        .stroke(Stroke::new(1.0_f32, p.border))
                        .rounding(Rounding::same(13.0_f32))
                        .inner_margin(14.0_f32)
                        .show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.label(RichText::new("COMBINED SPEED").size(10.5_f32).strong().color(p.muted));
                            ui.add_space(2.0_f32);
                            ui.label(RichText::new(format!("{}/s", fmt_bytes(total_speed))).size(20.0_f32).strong().color(p.accent));
                            ui.label(
                                RichText::new(if eff_limit == 0 {
                                    "Limit: Unlimited".to_string()
                                } else {
                                    format!("Limit: {}/s", fmt_bytes(eff_limit))
                                })
                                .size(11.5_f32)
                                .color(p.muted),
                            );
                        });
                });
            });

        // TOP BAR
        egui::TopBottomPanel::top("topbar")
            .frame(egui::Frame::none().fill(p.bg).inner_margin(egui::Margin::symmetric(26.0_f32, 16.0_f32)).stroke(Stroke::new(1.0_f32, p.border)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let title = match self.view {
                        NavView::Transfers => "Transfers",
                        NavView::Networks => "Networks",
                        NavView::Bandwidth => "Bandwidth & Schedule",
                        NavView::Browser => "Browser Capture",
                        NavView::Settings => "Settings & Backup",
                    };
                    ui.label(RichText::new(title).size(22.0_f32).strong().color(p.text));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let add_btn = egui::Button::new(RichText::new("+ New Download").size(14.0_f32).strong().color(p.on_accent))
                            .fill(p.accent)
                            .rounding(Rounding::same(10.0_f32))
                            .min_size(Vec2::new(152.0_f32, 38.0_f32));
                        if ui.add(add_btn).clicked() {
                            self.show_new_dialog = true;
                        }
                        if self.view == NavView::Transfers {
                            ui.add(
                                egui::TextEdit::singleline(&mut self.search)
                                    .hint_text("Filter downloads...")
                                    .desired_width(280.0_f32)
                                    .margin(egui::Margin::symmetric(12.0_f32, 8.0_f32)),
                            );
                        }
                    });
                });
            });

        // RIGHT DETAIL DRAWER
        if let Some(detail_id) = self.active_detail_id {
            self.render_detail_drawer(ctx, p, detail_id);
        }

        // MAIN CONTENT
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(p.bg).inner_margin(18.0))
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    match self.view {
                        NavView::Transfers => self.render_transfers(ui, p),
                        NavView::Networks => self.render_networks(ui, p),
                        NavView::Bandwidth => self.render_bandwidth(ui, p),
                        NavView::Browser => self.render_browser_capture(ui, p),
                        NavView::Settings => self.render_settings(ui, p),
                    }
                });
            });

        // NEW DOWNLOAD MODAL
        if self.show_new_dialog {
            self.render_new_dialog(ctx, p);
        }

        // TOAST
        let toast_msg = {
            let mut st = self.state.lock().unwrap();
            if let Some((ref msg, at)) = st.toast {
                if at.elapsed() < Duration::from_secs(3) {
                    Some(msg.clone())
                } else {
                    st.toast = None;
                    None
                }
            } else {
                None
            }
        };
        if let Some(msg) = toast_msg {
            egui::Area::new(egui::Id::new("toast_area"))
                .anchor(egui::Align2::RIGHT_BOTTOM, Vec2::new(-18.0, -18.0))
                .show(ctx, |ui| {
                    egui::Frame::none()
                        .fill(p.card)
                        .stroke(Stroke::new(1.0, p.accent))
                        .rounding(Rounding::same(10.0))
                        .inner_margin(10.0)
                        .show(ui, |ui| {
                            ui.label(RichText::new(msg).color(p.text).size(12.5));
                        });
                });
        }
    }
}

impl BynoxApp {
    fn render_transfers(&mut self, ui: &mut egui::Ui, p: Palette) {
        let (tasks_snapshot, adapters_snapshot) = {
            let st = self.state.lock().unwrap();
            (st.tasks.clone(), st.adapters.clone())
        };

        // Filter pills
        ui.horizontal_wrapped(|ui| {
            let tabs = [
                (FilterTab::All, "All", tasks_snapshot.len()),
                (FilterTab::Active, "Active", tasks_snapshot.iter().filter(|t| t.status == "downloading").count()),
                (FilterTab::Queued, "Queued", tasks_snapshot.iter().filter(|t| t.status == "queued").count()),
                (FilterTab::Paused, "Paused", tasks_snapshot.iter().filter(|t| t.status == "paused").count()),
                (FilterTab::Completed, "Done", tasks_snapshot.iter().filter(|t| t.status == "completed").count()),
                (FilterTab::Failed, "Failed", tasks_snapshot.iter().filter(|t| t.status == "failed").count()),
            ];
            for (tab, label, count) in tabs {
                let active = self.filter == tab;
                let btn = egui::Button::new(
                    RichText::new(format!("{label} ({count})"))
                        .size(12.0)
                        .color(if active { p.on_accent } else { p.muted }),
                )
                .fill(if active { p.accent } else { p.pill })
                .stroke(Stroke::new(1.0, if active { p.accent } else { p.border }))
                .rounding(Rounding::same(99.0));
                if ui.add(btn).clicked() {
                    self.filter = tab;
                }
            }
        });
        ui.add_space(8.0);

        // Bulk bar
        let selected_ids: Vec<u64> = tasks_snapshot.iter().filter(|t| t.checked).map(|t| t.id).collect();
        if !selected_ids.is_empty() {
            egui::Frame::none()
                .fill(p.accent.linear_multiply(0.12))
                .stroke(Stroke::new(1.0, p.accent))
                .rounding(Rounding::same(10.0))
                .inner_margin(8.0)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("{} selected", selected_ids.len())).strong().color(p.text));
                        if ui.button("Resume").clicked() {
                            for id in &selected_ids {
                                start_task_worker(Arc::clone(&self.state), *id);
                            }
                        }
                        if ui.button("Pause").clicked() {
                            pause_tasks(&self.state, &selected_ids);
                        }
                        if ui.button(RichText::new("Remove").color(p.coral)).clicked() {
                            remove_tasks(&self.state, &selected_ids, false);
                        }
                        if ui.button("Clear").clicked() {
                            let mut st = self.state.lock().unwrap();
                            for t in &mut st.tasks {
                                t.checked = false;
                            }
                        }
                    });
                });
            ui.add_space(8.0);
        }

        let q = self.search.trim().to_ascii_lowercase();
        let filtered: Vec<&DesktopTask> = tasks_snapshot
            .iter()
            .filter(|t| {
                let match_tab = match self.filter {
                    FilterTab::All => true,
                    FilterTab::Active => t.status == "downloading",
                    FilterTab::Queued => t.status == "queued",
                    FilterTab::Paused => t.status == "paused",
                    FilterTab::Completed => t.status == "completed",
                    FilterTab::Failed => t.status == "failed",
                };
                match_tab && (q.is_empty() || t.title.to_ascii_lowercase().contains(&q))
            })
            .collect();

        if filtered.is_empty() {
            ui.add_space(72.0_f32);
            ui.vertical_centered(|ui| {
                if let Some(tex) = &self.logo_texture {
                    ui.image((tex.id(), Vec2::splat(78.0_f32)));
                    ui.add_space(14.0_f32);
                }
                ui.label(RichText::new("No downloads yet").size(22.0_f32).strong().color(p.text));
                ui.add_space(4.0_f32);
                ui.label(
                    RichText::new("Combine Wi-Fi, Ethernet, and mobile tethering to download faster with pause, resume, and browser capture.")
                        .size(14.0_f32)
                        .color(p.muted),
                );
                ui.add_space(18.0_f32);
                let cta = egui::Button::new(RichText::new("+ Add First Download").size(14.5_f32).strong().color(p.on_accent))
                    .fill(p.accent)
                    .rounding(Rounding::same(11.0_f32))
                    .min_size(Vec2::new(210.0_f32, 42.0_f32));
                if ui.add(cta).clicked() {
                    self.show_new_dialog = true;
                }
                ui.add_space(20.0_f32);
                ui.horizontal(|ui| {
                    let total_w = 540.0_f32;
                    let pad = ((ui.available_width() - total_w) * 0.5_f32).max(0.0_f32);
                    ui.add_space(pad);
                    for feat in ["Multi-Network Boost", "Pause & Resume", "Torrents & NZB", "Browser Capture"] {
                        egui::Frame::none()
                            .fill(p.card)
                            .stroke(Stroke::new(1.0_f32, p.border))
                            .rounding(Rounding::same(99.0_f32))
                            .inner_margin(egui::Margin::symmetric(12.0_f32, 6.0_f32))
                            .show(ui, |ui| {
                                ui.label(RichText::new(feat).size(12.0_f32).color(p.muted));
                            });
                    }
                });
            });
            return;
        }

        for t in filtered {
            let pct = if t.total_bytes > 0 {
                (t.downloaded_bytes as f32 / t.total_bytes as f32).clamp(0.0, 1.0)
            } else if t.status == "completed" {
                1.0
            } else {
                0.0
            };
            egui::Frame::none()
                .fill(p.card)
                .stroke(Stroke::new(1.0, p.border))
                .rounding(Rounding::same(14.0))
                .inner_margin(14.0)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let mut chk = t.checked;
                        if ui.checkbox(&mut chk, "").changed() {
                            if let Some(real) = self.state.lock().unwrap().tasks.iter_mut().find(|x| x.id == t.id) {
                                real.checked = chk;
                            }
                        }
                        if ui.add(egui::Label::new(RichText::new(&t.title).strong().size(14.0).color(p.text)).sense(egui::Sense::click())).clicked() {
                            self.open_detail(t);
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("Folder").clicked() {
                                open_folder_reveal(&t.output_path);
                            }
                            if ui.button("↑").clicked() {
                                let mut st = self.state.lock().unwrap();
                                if let Some(pos) = st.tasks.iter().position(|x| x.id == t.id) {
                                    if pos > 0 {
                                        st.tasks.swap(pos, pos - 1);
                                        st.save_to_disk();
                                    }
                                }
                            }
                            if t.status == "downloading" {
                                if ui.button("Pause").clicked() {
                                    pause_tasks(&self.state, &[t.id]);
                                }
                            } else if t.status != "completed" {
                                let lbl = if t.status == "failed" { "Retry" } else { "Resume" };
                                if ui.add(egui::Button::new(RichText::new(lbl).color(p.on_accent)).fill(p.accent)).clicked() {
                                    start_task_worker(Arc::clone(&self.state), t.id);
                                }
                            }
                            let st_color = match t.status.as_str() {
                                "downloading" => p.cyan,
                                "completed" => p.lime,
                                "failed" => p.coral,
                                "queued" => p.amber,
                                _ => p.muted,
                            };
                            ui.label(RichText::new(t.status.to_uppercase()).size(10.5).strong().color(st_color));
                        });
                    });
                    ui.add_space(6.0);

                    // Native chunk heatmap bar or progress bar
                    let bar_w = ui.available_width();
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(bar_w, 7.0), egui::Sense::hover());
                    if !t.chunk_states.is_empty() {
                        let n = t.chunk_states.len();
                        let gap = 2.0;
                        let cw = ((rect.width() - gap * (n.saturating_sub(1) as f32)) / n as f32).max(2.0);
                        for (i, &cs) in t.chunk_states.iter().enumerate() {
                            let x = rect.min.x + i as f32 * (cw + gap);
                            let cr = egui::Rect::from_min_size(egui::pos2(x, rect.min.y), Vec2::new(cw, rect.height()));
                            let col = match cs {
                                2 => p.cyan,
                                1 => p.amber,
                                _ => p.pill,
                            };
                            ui.painter().rect_filled(cr, Rounding::same(2.0), col);
                        }
                    } else {
                        ui.painter().rect_filled(rect, Rounding::same(4.0), p.pill);
                        let fill_rect = egui::Rect::from_min_size(rect.min, Vec2::new(rect.width() * pct, rect.height()));
                        ui.painter().rect_filled(fill_rect, Rounding::same(4.0), p.cyan);
                    }

                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(format!("{} / {} ({:.1}%)", fmt_bytes(t.downloaded_bytes), fmt_bytes(t.total_bytes), pct * 100.0)).size(11.5).color(p.muted));
                        ui.label(RichText::new(format!("{}/s", fmt_bytes(t.speed_bps))).size(11.5).strong().color(p.cyan));
                        ui.label(RichText::new(format!("ETA: {}", fmt_eta(t))).size(11.5).color(p.muted));
                        ui.label(RichText::new(&t.category).size(11.0).color(p.accent));
                        ui.label(RichText::new(&t.status_message).size(11.5).color(p.muted));
                    });

                    if !t.adapter_bytes.is_empty() {
                        ui.add_space(4.0);
                        ui.horizontal_wrapped(|ui| {
                            for (aid, bytes) in &t.adapter_bytes {
                                let (name, col) = adapters_snapshot
                                    .iter()
                                    .find(|a| &a.id == aid)
                                    .map(|a| (a.display_name.clone(), parse_hex_color(&a.color_hex, p.accent)))
                                    .unwrap_or_else(|| (aid.clone(), p.accent));
                                ui.label(RichText::new(format!("● {name}: {}", fmt_bytes(*bytes))).size(11.0).color(col));
                            }
                        });
                    }
                });
            ui.add_space(8.0);
        }
    }

    fn render_networks(&mut self, ui: &mut egui::Ui, p: Palette) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Combine Wi-Fi, Ethernet, USB tethered phone & VPN adapters in parallel.").color(p.muted));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Refresh Adapters").clicked() {
                    let fresh = discover_adapters();
                    let mut st = self.state.lock().unwrap();
                    for f in fresh {
                        if let Some(ex) = st.adapters.iter_mut().find(|a| a.id == f.id) {
                            ex.ipv4 = f.ipv4;
                            ex.system_name = f.system_name;
                        } else {
                            st.adapters.push(f);
                        }
                    }
                    st.set_toast("Network adapters refreshed");
                }
            });
        });
        ui.add_space(10.0);

        let mut st = self.state.lock().unwrap();
        let mut changed = false;
        for a in &mut st.adapters {
            let col = parse_hex_color(&a.color_hex, p.accent);
            egui::Frame::none()
                .fill(p.card)
                .stroke(Stroke::new(1.0, p.border))
                .rounding(Rounding::same(14.0))
                .inner_margin(14.0)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("●").size(16.0).color(col));
                        ui.label(RichText::new(&a.display_name).strong().size(14.5).color(p.text));
                        ui.label(RichText::new(a.kind.to_uppercase()).size(10.5).color(p.muted));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.checkbox(&mut a.enabled, "Active").changed() {
                                changed = true;
                            }
                        });
                    });
                    ui.label(RichText::new(format!("System: {} • IPv4: {}", a.system_name, if a.ipv4.is_empty() { "auto" } else { &a.ipv4 })).size(11.5).color(p.muted));
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Name:").size(12.0).color(p.muted));
                        if ui.add(egui::TextEdit::singleline(&mut a.display_name).desired_width(180.0)).changed() {
                            changed = true;
                        }
                        let mut limit_kb = (a.speed_limit_bytes_per_sec / 1024).to_string();
                        ui.label(RichText::new("Limit (KB/s):").size(12.0).color(p.muted));
                        if ui.add(egui::TextEdit::singleline(&mut limit_kb).desired_width(90.0)).changed() {
                            if let Ok(kb) = limit_kb.trim().parse::<u64>() {
                                a.speed_limit_bytes_per_sec = kb * 1024;
                                changed = true;
                            }
                        }
                        let mut rgb = [col.r(), col.g(), col.b()];
                        if ui.color_edit_button_srgb(&mut rgb).changed() {
                            a.color_hex = format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2]);
                            changed = true;
                        }
                    });
                    ui.label(RichText::new(format!("Live: {}/s • Total: {}", fmt_bytes(a.live_speed_bytes_per_sec), fmt_bytes(a.downloaded_bytes))).size(11.5).color(col));
                });
            ui.add_space(8.0);
        }
        if changed {
            st.save_to_disk();
        }
        drop(st);

        egui::Frame::none()
            .fill(p.card)
            .stroke(Stroke::new(1.0, p.border))
            .rounding(Rounding::same(14.0))
            .inner_margin(14.0)
            .show(ui, |ui| {
                ui.label(RichText::new("Windows Multi-Network Tip").strong().color(p.text));
                ui.label(
                    RichText::new("If Windows turns off Wi-Fi when Ethernet is plugged in: open gpedit.msc → Computer Configuration → Administrative Templates → Network → Windows Connection Manager → set 'Minimize the number of simultaneous connections...' to Disabled.")
                        .size(12.0)
                        .color(p.muted),
                );
            });
    }

    fn render_bandwidth(&mut self, ui: &mut egui::Ui, p: Palette) {
        let mut st = self.state.lock().unwrap();
        let mut changed = false;

        egui::Frame::none()
            .fill(p.card)
            .stroke(Stroke::new(1.0, p.border))
            .rounding(Rounding::same(14.0))
            .inner_margin(16.0)
            .show(ui, |ui| {
                ui.label(RichText::new("Speed Limits & Engine").strong().size(15.0).color(p.text));
                ui.add_space(6.0);
                let mut g_kb = (st.settings.global_speed_limit_bps / 1024).to_string();
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Global limit (KB/s, 0 = Unlimited):").color(p.muted));
                    if ui.add(egui::TextEdit::singleline(&mut g_kb).desired_width(110.0)).changed() {
                        if let Ok(v) = g_kb.trim().parse::<u64>() {
                            st.settings.global_speed_limit_bps = v * 1024;
                            changed = true;
                        }
                    }
                });
                let mut s_kb = (st.settings.slow_mode.limit_bytes_per_sec / 1024).to_string();
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Slow Mode cap (KB/s):").color(p.muted));
                    if ui.add(egui::TextEdit::singleline(&mut s_kb).desired_width(110.0)).changed() {
                        if let Ok(v) = s_kb.trim().parse::<u64>() {
                            st.settings.slow_mode.limit_bytes_per_sec = v.max(16) * 1024;
                            changed = true;
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Max concurrent downloads:").color(p.muted));
                    if ui.add(egui::Slider::new(&mut st.settings.max_concurrent, 1..=12)).changed() {
                        changed = true;
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Default streams (0 = Auto):").color(p.muted));
                    if ui.add(egui::Slider::new(&mut st.settings.default_streams, 0..=16)).changed() {
                        changed = true;
                    }
                });
                if ui.checkbox(&mut st.settings.hedge_enabled, "Race slow tail chunks on idle connections (hedging)").changed() {
                    changed = true;
                }
                if ui.checkbox(&mut st.settings.organize_by_category, "Auto-organize direct downloads into category folders (Videos, Music, Archives...)").changed() {
                    changed = true;
                }
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Download folder:").color(p.muted));
                    if ui.add(egui::TextEdit::singleline(&mut st.settings.download_dir).desired_width(340.0)).changed() {
                        changed = true;
                    }
                    if ui.button("Browse...").clicked() {
                        if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                            st.settings.download_dir = dir.to_string_lossy().to_string();
                            changed = true;
                        }
                    }
                });
            });

        ui.add_space(12.0);
        egui::Frame::none()
            .fill(p.card)
            .stroke(Stroke::new(1.0, p.border))
            .rounding(Rounding::same(14.0))
            .inner_margin(16.0)
            .show(ui, |ui| {
                ui.label(RichText::new("Data Allowance & Schedule").strong().size(15.0).color(p.text));
                ui.add_space(6.0);
                if ui.checkbox(&mut st.settings.allowance.enabled, "Enable data allowance cap").changed() {
                    changed = true;
                }
                ui.horizontal(|ui| {
                    egui::ComboBox::from_id_salt("allow_period")
                        .selected_text(st.settings.allowance.period.as_str())
                        .show_ui(ui, |ui| {
                            for per in [AllowancePeriod::Daily, AllowancePeriod::Weekly, AllowancePeriod::Monthly] {
                                if ui.selectable_value(&mut st.settings.allowance.period, per, per.as_str()).changed() {
                                    changed = true;
                                }
                            }
                        });
                    let mut gb = (st.settings.allowance.limit_bytes / (1024 * 1024 * 1024)).max(1).to_string();
                    ui.label(RichText::new("Limit (GB):").color(p.muted));
                    if ui.add(egui::TextEdit::singleline(&mut gb).desired_width(80.0)).changed() {
                        if let Ok(v) = gb.trim().parse::<u64>() {
                            st.settings.allowance.limit_bytes = v.max(1) * 1024 * 1024 * 1024;
                            changed = true;
                        }
                    }
                });
                ui.label(RichText::new(format!("Used: {} / {}", fmt_bytes(st.settings.allowance.used_bytes), fmt_bytes(st.settings.allowance.limit_bytes))).size(12.0).color(p.muted));
                ui.separator();
                if ui.checkbox(&mut st.settings.schedule.enabled, "Schedule downloads by day & time window").changed() {
                    changed = true;
                }
                ui.horizontal(|ui| {
                    for (i, d) in DAY_NAMES.iter().enumerate() {
                        let bit = 1_u8 << i;
                        let on = (st.settings.schedule.days_mask & bit) != 0;
                        let b = egui::Button::new(RichText::new(*d).size(11.5).color(if on { p.on_accent } else { p.muted }))
                            .fill(if on { p.accent } else { p.pill });
                        if ui.add(b).clicked() {
                            st.settings.schedule.days_mask ^= bit;
                            changed = true;
                        }
                    }
                });
                ui.horizontal(|ui| {
                    let mut sh = st.settings.schedule.start_minute / 60;
                    let mut eh = st.settings.schedule.end_minute / 60;
                    ui.label(RichText::new("Start hour:").color(p.muted));
                    if ui.add(egui::Slider::new(&mut sh, 0..=23)).changed() {
                        st.settings.schedule.start_minute = sh * 60;
                        changed = true;
                    }
                    ui.label(RichText::new("End hour:").color(p.muted));
                    if ui.add(egui::Slider::new(&mut eh, 0..=23)).changed() {
                        st.settings.schedule.end_minute = eh * 60;
                        changed = true;
                    }
                });
            });

        if changed {
            st.save_to_disk();
        }
    }

    fn render_browser_capture(&mut self, ui: &mut egui::Ui, p: Palette) {
        let mut st = self.state.lock().unwrap();
        let mut changed = false;
        egui::Frame::none()
            .fill(p.card)
            .stroke(Stroke::new(1.0, p.border))
            .rounding(Rounding::same(14.0))
            .inner_margin(16.0)
            .show(ui, |ui| {
                ui.label(RichText::new("Browser Extension Capture").strong().size(15.0).color(p.text));
                ui.label(RichText::new("Load the included browser-extension/ folder in Chrome, Edge, Brave, or Firefox to capture downloads with authenticated cookies & referrer.").color(p.muted));
                ui.label(RichText::new(format!("Local endpoint: http://127.0.0.1:{CAPTURE_PORT}/api/capture")).color(p.cyan));
                ui.add_space(6.0);
                let mut min_kb = (st.settings.capture_min_bytes / 1024).to_string();
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Skip files smaller than (KB):").color(p.muted));
                    if ui.add(egui::TextEdit::singleline(&mut min_kb).desired_width(100.0)).changed() {
                        if let Ok(v) = min_kb.trim().parse::<u64>() {
                            st.settings.capture_min_bytes = v * 1024;
                            changed = true;
                        }
                    }
                });
                ui.label(RichText::new("Excluded domains (one per line):").color(p.muted));
                if ui.add(egui::TextEdit::multiline(&mut st.settings.capture_excluded_hosts).desired_rows(4).desired_width(380.0)).changed() {
                    changed = true;
                }
            });
        if changed {
            st.save_to_disk();
        }
    }

    fn render_settings(&mut self, ui: &mut egui::Ui, p: Palette) {
        egui::Frame::none()
            .fill(p.card)
            .stroke(Stroke::new(1.0_f32, p.border))
            .rounding(Rounding::same(16.0_f32))
            .inner_margin(20.0_f32)
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.label(RichText::new("Appearance").strong().size(17.0_f32).color(p.text));
                ui.add_space(10.0_f32);
                let (current_theme, current_accent) = {
                    let st = self.state.lock().unwrap();
                    (st.settings.theme, st.settings.accent)
                };

                ui.label(RichText::new("Theme").size(13.0_f32).strong().color(p.muted));
                ui.add_space(4.0_f32);
                egui::Frame::none()
                    .fill(p.bg)
                    .rounding(Rounding::same(12.0_f32))
                    .inner_margin(4.0_f32)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            for mode in [ThemeMode::Oled, ThemeMode::Dim, ThemeMode::Light] {
                                let active = current_theme == mode;
                                let b = egui::Button::new(
                                    RichText::new(mode.label())
                                        .size(13.5_f32)
                                        .strong()
                                        .color(if active { p.on_accent } else { p.muted }),
                                )
                                .fill(if active { p.accent } else { Color32::TRANSPARENT })
                                .stroke(Stroke::NONE)
                                .rounding(Rounding::same(9.0_f32))
                                .min_size(Vec2::new(112.0_f32, 36.0_f32));
                                if ui.add(b).clicked() {
                                    let mut st = self.state.lock().unwrap();
                                    st.settings.theme = mode;
                                    st.save_to_disk();
                                }
                            }
                        });
                    });

                ui.add_space(14.0_f32);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Accent color").size(13.0_f32).strong().color(p.muted));
                    ui.label(RichText::new(current_accent.label()).size(13.0_f32).strong().color(p.accent));
                });
                ui.add_space(6.0_f32);
                ui.horizontal_wrapped(|ui| {
                    for choice in AccentColor::ALL {
                        let is_selected = current_accent == choice;
                        let swatch = choice.color(p.is_dark);
                        let (rect, resp) = ui.allocate_exact_size(Vec2::splat(44.0_f32), egui::Sense::click());
                        if is_selected {
                            ui.painter().circle_filled(rect.center(), 20.0_f32, swatch.linear_multiply(0.26));
                            ui.painter().circle_stroke(rect.center(), 17.5_f32, Stroke::new(2.0_f32, p.text));
                        }
                        ui.painter().circle_filled(rect.center(), 14.0_f32, swatch);
                        if is_selected {
                            ui.painter().text(
                                rect.center(),
                                egui::Align2::CENTER_CENTER,
                                "✓",
                                egui::FontId::proportional(14.0_f32),
                                p.on_accent,
                            );
                        }
                        if resp.on_hover_text(choice.label()).clicked() {
                            let mut st = self.state.lock().unwrap();
                            st.settings.accent = choice;
                            st.save_to_disk();
                        }
                    }
                });
            });
        ui.add_space(14.0_f32);
        egui::Frame::none()
            .fill(p.card)
            .stroke(Stroke::new(1.0_f32, p.border))
            .rounding(Rounding::same(16.0_f32))
            .inner_margin(20.0_f32)
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.label(RichText::new("Backup & Diagnostics").strong().size(17.0_f32).color(p.text));
                ui.label(RichText::new("Exports settings, theme, accent color, schedules, and queue to JSON without API keys or cookies.").color(p.muted));
                ui.add_space(8.0_f32);
                if ui.add(egui::Button::new(RichText::new("Export backup.json...").strong().color(p.on_accent)).fill(p.accent).min_size(Vec2::new(175.0_f32, 36.0_f32))).clicked() {
                    if let Some(path) = rfd::FileDialog::new().set_file_name("bynox-backup.json").save_file() {
                        let json = self.state.lock().unwrap().export_json();
                        let _ = fs::write(path, json);
                        self.state.lock().unwrap().set_toast("Backup saved");
                    }
                }
                ui.add_space(8.0_f32);
                ui.label(
                    RichText::new(if self.has_curl {
                        "Multi-network HTTPS socket binding (curl --interface): Available"
                    } else {
                        "Using built-in HTTP/1.1 multi-segment engine"
                    })
                    .size(12.5_f32)
                    .color(p.cyan),
                );
            });
        ui.add_space(14.0_f32);
        egui::Frame::none()
            .fill(p.card)
            .stroke(Stroke::new(1.0_f32, p.border))
            .rounding(Rounding::same(16.0_f32))
            .inner_margin(20.0_f32)
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.label(RichText::new("About Bynox Desktop v0.3.0").strong().size(17.0_f32).color(p.text));
                ui.label(RichText::new("Native Rust desktop app (eframe/egui + bynox-core). GPL-3.0-or-later. No web app, no ads, no telemetry, no account.").color(p.muted));
            });
    }

    fn render_detail_drawer(&mut self, ctx: &egui::Context, p: Palette, id: u64) {
        let task_opt = self.state.lock().unwrap().tasks.iter().find(|t| t.id == id).cloned();
        let Some(t) = task_opt else {
            self.active_detail_id = None;
            return;
        };
        egui::SidePanel::right("detail_drawer")
            .resizable(false)
            .exact_width(360.0)
            .frame(egui::Frame::none().fill(p.panel).inner_margin(16.0).stroke(Stroke::new(1.0, p.border)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&t.title).strong().size(15.0).color(p.text));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Close").clicked() {
                            self.active_detail_id = None;
                        }
                    });
                });
                ui.separator();
                ui.label(RichText::new(format!("Status: {} • {} • {}", t.status.to_uppercase(), t.kind, t.category)).color(p.muted));
                ui.label(RichText::new(format!("{} / {} • {}/s • ETA {}", fmt_bytes(t.downloaded_bytes), fmt_bytes(t.total_bytes), fmt_bytes(t.speed_bps), fmt_eta(&t))).color(p.cyan));
                ui.label(RichText::new(format!("Saved: {}", t.output_path)).size(11.5).color(p.muted));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if t.status == "downloading" {
                        if ui.button("Pause").clicked() {
                            pause_tasks(&self.state, &[t.id]);
                        }
                    } else if t.status != "completed" && ui.add(egui::Button::new(RichText::new("Resume / Retry").color(p.on_accent)).fill(p.accent)).clicked() {
                        start_task_worker(Arc::clone(&self.state), t.id);
                    }
                    if ui.button("Open Folder").clicked() {
                        open_folder_reveal(&t.output_path);
                    }
                    if ui.button(RichText::new("Delete File").color(p.coral)).clicked() {
                        remove_tasks(&self.state, &[t.id], true);
                        self.active_detail_id = None;
                    }
                });
                ui.add_space(10.0);
                ui.label(RichText::new("Replace Expired Link (Relink)").strong().color(p.text));
                ui.add(egui::TextEdit::singleline(&mut self.relink_input).desired_width(f32::INFINITY));
                if ui.button("Update Link").clicked() {
                    let new_u = self.relink_input.trim().to_string();
                    if !new_u.is_empty() {
                        let mut st = self.state.lock().unwrap();
                        if let Some(real) = st.tasks.iter_mut().find(|x| x.id == t.id) {
                            real.url = new_u;
                            real.status = "paused".into();
                            real.status_message = "Link updated — press Resume".into();
                        }
                        st.save_to_disk();
                        st.set_toast("Link updated");
                    }
                }
                ui.add_space(10.0);
                ui.label(RichText::new("Speed Limit (KB/s, 0 = Unlimited)").strong().color(p.text));
                ui.add(egui::TextEdit::singleline(&mut self.task_limit_kb_input).desired_width(120.0));
                if ui.button("Apply Limit").clicked() {
                    if let Ok(kb) = self.task_limit_kb_input.trim().parse::<u64>() {
                        let mut st = self.state.lock().unwrap();
                        if let Some(real) = st.tasks.iter_mut().find(|x| x.id == t.id) {
                            real.speed_limit_bps = kb * 1024;
                        }
                        st.save_to_disk();
                        st.set_toast("Speed limit updated");
                    }
                }
                if !t.files_preview.is_empty() {
                    ui.add_space(10.0);
                    ui.label(RichText::new(format!("Files ({})", t.files_preview.len())).strong().color(p.text));
                    egui::ScrollArea::vertical().max_height(240.0).show(ui, |ui| {
                        for (path, size, _) in &t.files_preview {
                            ui.label(RichText::new(format!("• {path} ({})", fmt_bytes(*size))).size(11.5).color(p.muted));
                        }
                    });
                }
            });
    }

    fn render_new_dialog(&mut self, ctx: &egui::Context, p: Palette) {
        let adapters = self.state.lock().unwrap().adapters.clone();
        egui::Window::new("New Download")
            .collapsible(false)
            .resizable(false)
            .fixed_size(Vec2::new(500.0, 0.0))
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.label(RichText::new("URL, Magnet link, or local .torrent / .nzb path").size(12.0).color(p.muted));
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.new_url).hint_text("https://... or magnet:?xt=...").desired_width(370.0));
                    if ui.button("Pick file").clicked() {
                        if let Some(file) = rfd::FileDialog::new().add_filter("Torrent / NZB", &["torrent", "nzb"]).pick_file() {
                            self.new_url = file.to_string_lossy().to_string();
                        }
                    }
                });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Filename (optional):").size(12.0).color(p.muted));
                    ui.add(egui::TextEdit::singleline(&mut self.new_filename).hint_text("Auto-detect").desired_width(210.0));
                    ui.label(RichText::new("Streams:").size(12.0).color(p.muted));
                    egui::ComboBox::from_id_salt("new_streams")
                        .selected_text(if self.new_streams == 0 { "Auto".to_string() } else { self.new_streams.to_string() })
                        .show_ui(ui, |ui| {
                            for s in [0, 1, 2, 4, 8, 16] {
                                let lbl = if s == 0 { "Auto".to_string() } else { s.to_string() };
                                ui.selectable_value(&mut self.new_streams, s, lbl);
                            }
                        });
                });
                ui.add_space(6.0);
                ui.label(RichText::new("Networks to combine:").size(12.0).color(p.muted));
                ui.horizontal_wrapped(|ui| {
                    for a in &adapters {
                        let mut on = self.new_selected_nets.contains(&a.id);
                        if ui.checkbox(&mut on, &a.display_name).changed() {
                            if on {
                                if !self.new_selected_nets.contains(&a.id) {
                                    self.new_selected_nets.push(a.id.clone());
                                }
                            } else {
                                self.new_selected_nets.retain(|x| x != &a.id);
                            }
                        }
                    }
                });
                ui.collapsing("Optional Browser Session Headers", |ui| {
                    ui.label(RichText::new("Cookie:").size(11.5).color(p.muted));
                    ui.add(egui::TextEdit::singleline(&mut self.new_cookies).desired_width(f32::INFINITY));
                    ui.label(RichText::new("Referer:").size(11.5).color(p.muted));
                    ui.add(egui::TextEdit::singleline(&mut self.new_referer).desired_width(f32::INFINITY));
                });
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui.button("Cancel").clicked() {
                        self.show_new_dialog = false;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(egui::Button::new(RichText::new("Start Download").strong().color(p.on_accent)).fill(p.accent)).clicked() {
                            let res = create_task(
                                &self.state,
                                self.new_url.clone(),
                                Some(self.new_filename.clone()),
                                self.new_streams,
                                self.new_selected_nets.clone(),
                                self.new_cookies.clone(),
                                self.new_referer.clone(),
                                String::new(),
                                true,
                            );
                            match res {
                                Ok(_) => {
                                    self.new_url.clear();
                                    self.new_filename.clear();
                                    self.show_new_dialog = false;
                                    self.view = NavView::Transfers;
                                    self.state.lock().unwrap().set_toast("Download added");
                                }
                                Err(e) => {
                                    self.state.lock().unwrap().set_toast(format!("Error: {e}"));
                                }
                            }
                        }
                    });
                });
            });
    }
}

fn spawn_capture_listener(state: Arc<Mutex<CoreState>>) {
    thread::spawn(move || {
        let Ok(listener) = TcpListener::bind(("127.0.0.1", CAPTURE_PORT)) else {
            return;
        };
        for conn in listener.incoming() {
            let Ok(mut stream) = conn else { continue };
            let st_c = Arc::clone(&state);
            thread::spawn(move || {
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap_or(0) == 0 {
                    return;
                }
                let method = line.split_whitespace().next().unwrap_or("");
                let mut len = 0_usize;
                loop {
                    let mut h = String::new();
                    if reader.read_line(&mut h).unwrap_or(0) == 0 || h == "\r\n" || h == "\n" {
                        break;
                    }
                    if let Some(v) = h.to_ascii_lowercase().strip_prefix("content-length:") {
                        len = v.trim().parse().unwrap_or(0);
                    }
                }
                let mut buf = vec![0u8; len.min(1024 * 1024)];
                if len > 0 {
                    let _ = reader.read_exact(&mut buf);
                }
                if method == "OPTIONS" {
                    let _ = stream.write_all(b"HTTP/1.1 204 No Content\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Headers: Content-Type\r\nAccess-Control-Allow-Methods: POST, OPTIONS\r\nConnection: close\r\n\r\n");
                    return;
                }
                let body = String::from_utf8_lossy(&buf);
                let resp = if let Ok(json) = parse_json(&body) {
                    let url = json.get("url").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    let cookies = json.get("cookies").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    let referer = json.get("referer").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    let ua = json.get("userAgent").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    match create_task(&st_c, url, None, 0, Vec::new(), cookies, referer, ua, true) {
                        Ok(id) => {
                            st_c.lock().unwrap().set_toast("Captured download from browser");
                            format!("{{\"ok\":true,\"id\":{id}}}")
                        }
                        Err(e) => format!("{{\"ok\":false,\"error\":{}}}", json_escape(&e)),
                    }
                } else {
                    r#"{"ok":false,"error":"invalid json"}"#.to_string()
                };
                let http = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nAccess-Control-Allow-Origin: *\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{resp}",
                    resp.len()
                );
                let _ = stream.write_all(http.as_bytes());
            });
        }
    });
}

#[allow(clippy::too_many_arguments)]
fn create_task(
    state: &Arc<Mutex<CoreState>>,
    raw_url: String,
    override_name: Option<String>,
    streams: usize,
    selected_networks: Vec<String>,
    cookies: String,
    referer: String,
    user_agent: String,
    auto_start: bool,
) -> Result<u64, String> {
    let url = raw_url.trim().to_string();
    if url.is_empty() {
        return Err("missing url".into());
    }
    let clean_name = override_name.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());

    let (kind, title, files_preview) = if url.to_ascii_lowercase().starts_with("magnet:?") {
        let m = MagnetLink::parse(&url).map_err(|e| e.to_string())?;
        let name = clean_name
            .or(m.display_name)
            .unwrap_or_else(|| format!("Torrent_{}", &m.info_hash[..8.min(m.info_hash.len())]));
        ("magnet".into(), name, Vec::new())
    } else if url.to_ascii_lowercase().ends_with(".torrent") && Path::new(&url).exists() {
        let raw = fs::read(&url).map_err(|e| e.to_string())?;
        let meta = TorrentMetadata::from_bencode(&raw).map_err(|e| e.to_string())?;
        let files = meta.files.iter().map(|f| (f.path.clone(), f.length, f.selected)).collect();
        ("torrent".into(), clean_name.unwrap_or(meta.name), files)
    } else if url.to_ascii_lowercase().ends_with(".nzb") && Path::new(&url).exists() {
        let xml = fs::read_to_string(&url).map_err(|e| e.to_string())?;
        let doc = parse_nzb(&xml).map_err(|e| e.to_string())?;
        let files = doc.files.iter().map(|f| (f.filename.clone(), f.total_bytes, f.selected)).collect();
        let name = clean_name.unwrap_or_else(|| doc.files.first().map(|f| f.filename.clone()).unwrap_or_else(|| "Usenet".into()));
        ("nzb".into(), name, files)
    } else {
        let parsed = ParsedUrl::parse(&url).map_err(|e| e.to_string())?;
        let name = clean_name.unwrap_or_else(|| {
            if parsed.scheme == "http" {
                probe_http(&url, Duration::from_secs(5))
                    .map(|p| p.filename)
                    .unwrap_or_else(|_| parsed.suggested_filename())
            } else {
                parsed.suggested_filename()
            }
        });
        ("http".into(), name, Vec::new())
    };

    let id = {
        let mut st = state.lock().unwrap();
        let id = st.next_id;
        st.next_id += 1;
        let category = DownloadCategory::from_filename(&title).folder_name().to_string();
        let out_path = resolve_output_path(
            Path::new(&st.settings.download_dir),
            &title,
            st.settings.organize_by_category && kind == "http",
        );
        let eff_streams = if streams == 0 { st.settings.default_streams } else { streams };
        st.tasks.insert(
            0,
            DesktopTask {
                id,
                title,
                url,
                kind,
                category,
                output_path: out_path.to_string_lossy().to_string(),
                status: "queued".into(),
                status_message: "Queued".into(),
                total_bytes: 0,
                downloaded_bytes: 0,
                speed_bps: 0,
                speed_limit_bps: 0,
                streams: eff_streams,
                selected_networks,
                adapter_bytes: HashMap::new(),
                chunk_states: Vec::new(),
                cookies,
                referer,
                user_agent,
                files_preview,
                checked: false,
                created_at: now_secs(),
            },
        );
        st.save_to_disk();
        id
    };

    if auto_start {
        start_task_worker(Arc::clone(state), id);
    }
    Ok(id)
}

fn pause_tasks(state: &Arc<Mutex<CoreState>>, ids: &[u64]) {
    let mut st = state.lock().unwrap();
    for &id in ids {
        if let Some(rt) = st.runtimes.get(&id) {
            rt.cancel.store(true, Ordering::Relaxed);
        }
        if let Some(t) = st.tasks.iter_mut().find(|x| x.id == id) {
            t.status = "paused".into();
            t.status_message = "Paused".into();
            t.speed_bps = 0;
        }
    }
    st.save_to_disk();
}

fn remove_tasks(state: &Arc<Mutex<CoreState>>, ids: &[u64], delete_file: bool) {
    let mut st = state.lock().unwrap();
    for &id in ids {
        if let Some(rt) = st.runtimes.get(&id) {
            rt.cancel.store(true, Ordering::Relaxed);
        }
        if delete_file {
            if let Some(t) = st.tasks.iter().find(|x| x.id == id) {
                let _ = fs::remove_file(&t.output_path);
            }
        }
    }
    st.tasks.retain(|t| !ids.contains(&t.id));
    st.save_to_disk();
}

fn start_task_worker(state: Arc<Mutex<CoreState>>, task_id: u64) {
    let (task, adapters, hedge_enabled, cancel) = {
        let mut st = state.lock().unwrap();
        let active = st.tasks.iter().filter(|t| t.status == "downloading").count();
        if active >= st.settings.max_concurrent {
            if let Some(t) = st.tasks.iter_mut().find(|x| x.id == task_id) {
                t.status = "queued".into();
                t.status_message = "Queued (concurrency limit)".into();
            }
            return;
        }
        if !st.settings.allowance.can_transfer(1) {
            if let Some(t) = st.tasks.iter_mut().find(|x| x.id == task_id) {
                t.status = "paused".into();
                t.status_message = "Data allowance reached".into();
            }
            return;
        }
        let Some(t) = st.tasks.iter_mut().find(|x| x.id == task_id) else {
            return;
        };
        if t.kind != "http" {
            t.status = "paused".into();
            t.status_message = match t.kind.as_str() {
                "magnet" | "torrent" => "Metadata ready (connect librqbit for live P2P)".into(),
                "nzb" => "NZB parsed (add NNTP server to fetch)".into(),
                _ => "Queued".into(),
            };
            st.save_to_disk();
            return;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        t.status = "downloading".into();
        t.status_message = "Connecting across networks...".into();
        let snap = t.clone();
        st.runtimes.insert(task_id, RuntimeHandle { cancel: Arc::clone(&cancel) });
        let adapters: Vec<NetworkAdapter> = st
            .adapters
            .iter()
            .filter(|a| a.enabled && (snap.selected_networks.is_empty() || snap.selected_networks.contains(&a.id)))
            .cloned()
            .collect();
        (snap, adapters, st.settings.hedge_enabled, cancel)
    };

    thread::spawn(move || {
        let out_path = PathBuf::from(&task.output_path);
        if let Some(parent) = out_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let result = if has_curl_binary() && (task.url.starts_with("https://") || adapters.len() > 1 || !task.cookies.is_empty()) {
            run_curl_multinet(&state, &task, &out_path, &adapters, hedge_enabled, &cancel)
        } else {
            let limit = {
                let st = state.lock().unwrap();
                let g = st.effective_global_limit();
                match (task.speed_limit_bps, g) {
                    (0, x) => x,
                    (x, 0) => x,
                    (a, b) => a.min(b),
                }
            };
            let conns = if task.streams > 0 { task.streams.min(16) as u8 } else { 4 };
            let opts = DownloadOptions { connections: conns, speed_limit_bytes_per_sec: limit, resume: true, timeout: Duration::from_secs(30) };
            let started = Instant::now();
            let st_c = Arc::clone(&state);
            let tid = task.id;
            let cb = Arc::new(move |done: u64, total: Option<u64>| {
                let elapsed = started.elapsed().as_millis().max(1) as u64;
                let speed = (done * 1000) / elapsed;
                if let Ok(mut st) = st_c.lock() {
                    if let Some(t) = st.tasks.iter_mut().find(|x| x.id == tid) {
                        t.downloaded_bytes = done;
                        if let Some(tot) = total { t.total_bytes = tot; }
                        t.speed_bps = speed;
                    }
                }
            });
            download_http(&task.url, &out_path, &opts, SpeedLimiter::new(limit), Arc::clone(&cancel), Some(cb))
                .map(|r| r.total_bytes)
                .map_err(|e| if cancel.load(Ordering::Relaxed) { "PAUSED".into() } else { e.to_string() })
        };

        let mut next_q = None;
        {
            let mut st = state.lock().unwrap();
            st.runtimes.remove(&task_id);
            for a in &mut st.adapters { a.live_speed_bytes_per_sec = 0; }
            if let Some(t) = st.tasks.iter_mut().find(|x| x.id == task_id) {
                t.speed_bps = 0;
                match result {
                    Ok(total) => {
                        t.status = "completed".into();
                        t.status_message = "Completed".into();
                        t.total_bytes = total;
                        t.downloaded_bytes = total;
                        t.chunk_states = vec![2; t.chunk_states.len().max(1)];
                        st.settings.allowance.record(total);
                    }
                    Err(msg) if cancel.load(Ordering::Relaxed) || msg == "PAUSED" => {
                        t.status = "paused".into();
                        t.status_message = "Paused".into();
                    }
                    Err(msg) => {
                        t.status = "failed".into();
                        t.status_message = msg;
                    }
                }
            }
            st.save_to_disk();
            if st.tasks.iter().filter(|t| t.status == "downloading").count() < st.settings.max_concurrent {
                next_q = st.tasks.iter().find(|t| t.status == "queued" && t.kind == "http").map(|t| t.id);
            }
        }
        if let Some(nid) = next_q {
            start_task_worker(Arc::clone(&state), nid);
        }
    });
}

fn run_curl_multinet(
    state: &Arc<Mutex<CoreState>>,
    task: &DesktopTask,
    out_path: &Path,
    adapters: &[NetworkAdapter],
    hedge_enabled: bool,
    cancel: &Arc<AtomicBool>,
) -> Result<u64, String> {
    let bin = if cfg!(target_os = "windows") { "curl.exe" } else { "curl" };
    let mut probe = Command::new(bin);
    probe.args(["-sSLI", "--max-time", "20", &task.url]);
    if !task.cookies.is_empty() { probe.args(["-H", &format!("Cookie: {}", task.cookies)]); }
    if !task.referer.is_empty() { probe.args(["-e", &task.referer]); }
    let (mut content_len, mut accepts_ranges) = (None, false);
    if let Ok(out) = probe.output() {
        for line in String::from_utf8_lossy(&out.stdout).lines() {
            let lower = line.to_ascii_lowercase();
            if lower.starts_with("http/") {
                content_len = None;
                accepts_ranges = false;
            } else if let Some(v) = lower.strip_prefix("content-length:") {
                content_len = v.trim().parse::<u64>().ok();
            } else if let Some(v) = lower.strip_prefix("accept-ranges:") {
                accepts_ranges = v.contains("bytes");
            } else if lower.starts_with("content-disposition:") {
                if let Some((_, val)) = line.split_once(':') {
                    if let Some(name) = parse_content_disposition(val.trim()) {
                        if let Ok(mut st) = state.lock() {
                            if let Some(t) = st.tasks.iter_mut().find(|x| x.id == task.id) {
                                t.title = name.clone();
                                t.category = DownloadCategory::from_filename(&name).folder_name().to_string();
                            }
                        }
                    }
                }
            }
        }
    }

    let Some(total_bytes) = content_len.filter(|&v| v > 0 && accepts_ranges) else {
        let mut cmd = Command::new(bin);
        cmd.args(["-sSL", "-C", "-", "--output", &out_path.to_string_lossy()]);
        if let Some(a) = adapters.first() {
            if !a.ipv4.is_empty() { cmd.args(["--interface", &a.ipv4]); }
        }
        if !task.cookies.is_empty() { cmd.args(["-H", &format!("Cookie: {}", task.cookies)]); }
        if !task.referer.is_empty() { cmd.args(["-e", &task.referer]); }
        cmd.arg(&task.url);
        let status = cmd.status().map_err(|e| e.to_string())?;
        if cancel.load(Ordering::Relaxed) { return Err("PAUSED".into()); }
        if !status.success() { return Err(format!("curl exited {status}")); }
        return Ok(fs::metadata(out_path).map(|m| m.len()).unwrap_or(0));
    };

    OpenOptions::new().create(true).write(true).open(out_path).map_err(|e| e.to_string())?.set_len(total_bytes).map_err(|e| e.to_string())?;
    let workers = if task.streams > 0 { task.streams.clamp(1, 16) } else { (adapters.len().max(1) * 2).clamp(2, 8) };
    let planner = Arc::new(Mutex::new(ChunkPlanner::new(total_bytes, workers, hedge_enabled)));
    {
        let p = planner.lock().unwrap();
        let mut st = state.lock().unwrap();
        if let Some(t) = st.tasks.iter_mut().find(|x| x.id == task.id) {
            t.total_bytes = total_bytes;
            t.chunk_states = vec![0; p.chunks.len().min(64)];
            t.status_message = format!("Combining {} network(s)", adapters.len().max(1));
        }
    }
    let active_adapters = if adapters.is_empty() {
        vec![NetworkAdapter { id: "default".into(), system_name: "Default".into(), display_name: "Default".into(), ipv4: String::new(), color_hex: "#B4A5F8".into(), enabled: true, speed_limit_bytes_per_sec: 0, live_speed_bytes_per_sec: 0, downloaded_bytes: 0, latency_ms: None, kind: "other".into() }]
    } else {
        adapters.to_vec()
    };

    let started = Instant::now();
    let first_err: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let mut handles = Vec::new();
    for w in 0..workers {
        let adapter = active_adapters[w % active_adapters.len()].clone();
        let p_c = Arc::clone(&planner);
        let st_c = Arc::clone(state);
        let cancel_c = Arc::clone(cancel);
        let err_c = Arc::clone(&first_err);
        let url_c = task.url.clone();
        let out_c = out_path.to_path_buf();
        let cookies = task.cookies.clone();
        let referer = task.referer.clone();
        let tid = task.id;
        let t_limit = task.speed_limit_bps;
        handles.push(thread::spawn(move || loop {
            if cancel_c.load(Ordering::Relaxed) { return; }
            let next = {
                let mut p = p_c.lock().unwrap();
                if p.all_completed() { return; }
                p.claim_next(&adapter.id)
            };
            let Some(chunk) = next else {
                thread::sleep(Duration::from_millis(80));
                if p_c.lock().unwrap().all_completed() { return; }
                continue;
            };
            let tmp = out_c.with_extension(format!("part.{}.{}", chunk.index, w));
            let mut cmd = Command::new(bin);
            cmd.args(["-sSL", "--fail", "-r", &format!("{}-{}", chunk.start, chunk.end), "--output", &tmp.to_string_lossy()]);
            if !adapter.ipv4.is_empty() { cmd.args(["--interface", &adapter.ipv4]); }
            let eff = if adapter.speed_limit_bytes_per_sec > 0 { adapter.speed_limit_bytes_per_sec } else { t_limit };
            if eff > 0 { cmd.args(["--limit-rate", &eff.to_string()]); }
            if !cookies.is_empty() { cmd.args(["-H", &format!("Cookie: {cookies}")]); }
            if !referer.is_empty() { cmd.args(["-e", &referer]); }
            cmd.arg(&url_c);
            match cmd.status() {
                Ok(s) if s.success() && !cancel_c.load(Ordering::Relaxed) => {
                    if let (Ok(mut src), Ok(mut dst)) = (File::open(&tmp), OpenOptions::new().write(true).open(&out_c)) {
                        let _ = dst.seek(SeekFrom::Start(chunk.start));
                        let mut buf = [0u8; 64 * 1024];
                        while let Ok(n) = src.read(&mut buf) {
                            if n == 0 { break; }
                            let _ = dst.write_all(&buf[..n]);
                        }
                    }
                    let _ = fs::remove_file(&tmp);
                    let (done, by_ad, sampled) = {
                        let mut p = p_c.lock().unwrap();
                        p.mark_completed(chunk.index, &adapter.id);
                        (
                            p.chunks.iter().map(|c| c.downloaded).sum::<u64>(),
                            p.bytes_by_adapter(),
                            p.chunks.iter().take(64).map(|c| match c.status { ChunkStatus::Pending => 0, ChunkStatus::InProgress => 1, ChunkStatus::Completed => 2 }).collect::<Vec<_>>(),
                        )
                    };
                    let elapsed = started.elapsed().as_millis().max(1) as u64;
                    if let Ok(mut st) = st_c.lock() {
                        for (aid, b) in &by_ad {
                            if let Some(a) = st.adapters.iter_mut().find(|a| &a.id == aid) {
                                a.downloaded_bytes = a.downloaded_bytes.max(*b);
                                a.live_speed_bytes_per_sec = (*b * 1000) / elapsed;
                            }
                        }
                        if let Some(t) = st.tasks.iter_mut().find(|x| x.id == tid) {
                            t.downloaded_bytes = done;
                            t.speed_bps = (done * 1000) / elapsed;
                            t.adapter_bytes = by_ad;
                            t.chunk_states = sampled;
                        }
                    }
                }
                Ok(s) => {
                    let _ = fs::remove_file(&tmp);
                    if !cancel_c.load(Ordering::Relaxed) {
                        *err_c.lock().unwrap() = Some(format!("chunk {} failed ({s})", chunk.index));
                        cancel_c.store(true, Ordering::Relaxed);
                    }
                    return;
                }
                Err(e) => {
                    let _ = fs::remove_file(&tmp);
                    *err_c.lock().unwrap() = Some(e.to_string());
                    cancel_c.store(true, Ordering::Relaxed);
                    return;
                }
            }
        }));
    }
    for h in handles { let _ = h.join(); }
    if cancel.load(Ordering::Relaxed) {
        if let Some(e) = first_err.lock().unwrap().clone() { return Err(e); }
        return Err("PAUSED".into());
    }
    Ok(total_bytes)
}

fn config_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    if let Ok(appdata) = env::var("APPDATA") { return PathBuf::from(appdata).join("Bynox"); }
    if let Ok(home) = env::var("HOME") { return PathBuf::from(home).join(".config").join("bynox"); }
    env::temp_dir().join("bynox")
}

fn default_downloads_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    if let Ok(p) = env::var("USERPROFILE") { return PathBuf::from(p).join("Downloads").join("Bynox"); }
    if let Ok(h) = env::var("HOME") { return PathBuf::from(h).join("Downloads").join("Bynox"); }
    env::temp_dir().join("BynoxDownloads")
}

fn has_curl_binary() -> bool {
    let bin = if cfg!(target_os = "windows") { "curl.exe" } else { "curl" };
    Command::new(bin).arg("--version").output().map(|o| o.status.success()).unwrap_or(false)
}

fn open_folder_reveal(path: &str) {
    #[cfg(target_os = "windows")]
    {
        let target = Path::new(path);
        if target.exists() {
            let _ = Command::new("explorer.exe").args(["/select,", &target.to_string_lossy()]).spawn();
        } else if let Some(parent) = target.parent() {
            let _ = Command::new("explorer.exe").arg(parent).spawn();
        }
    }
    #[cfg(target_os = "linux")]
    {
        let dir = Path::new(path).parent().unwrap_or(Path::new("."));
        let _ = Command::new("xdg-open").arg(dir).spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("open").args(["-R", path]).spawn();
    }
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn fmt_bytes(b: u64) -> String {
    if b == 0 { return "0 B".into(); }
    let mut val = b as f64;
    for u in ["B", "KB", "MB", "GB", "TB"] {
        if val < 1024.0 || u == "TB" {
            return if u == "B" { format!("{b} B") } else { format!("{val:.1} {u}") };
        }
        val /= 1024.0;
    }
    format!("{b} B")
}

fn fmt_eta(t: &DesktopTask) -> String {
    if t.total_bytes == 0 || t.speed_bps == 0 || t.downloaded_bytes >= t.total_bytes {
        return "--".into();
    }
    let sec = (t.total_bytes - t.downloaded_bytes) / t.speed_bps;
    if sec < 60 { format!("{sec}s") } else if sec < 3600 { format!("{}m {}s", sec / 60, sec % 60) } else { format!("{}h {}m", sec / 3600, (sec % 3600) / 60) }
}

fn parse_hex_color(hex: &str, fallback: Color32) -> Color32 {
    let h = hex.trim_start_matches('#');
    if h.len() != 6 { return fallback; }
    let r = u8::from_str_radix(&h[0..2], 16).ok();
    let g = u8::from_str_radix(&h[2..4], 16).ok();
    let b = u8::from_str_radix(&h[4..6], 16).ok();
    match (r, g, b) {
        (Some(r), Some(g), Some(b)) => Color32::from_rgb(r, g, b),
        _ => fallback,
    }
}

fn main() -> eframe::Result<()> {
    let icon = egui::IconData {
        rgba: BYNOX_ICON_RGBA.to_vec(),
        width: BYNOX_ICON_DIM,
        height: BYNOX_ICON_DIM,
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Bynox")
            .with_icon(Arc::new(icon))
            .with_inner_size([1360.0_f32, 860.0_f32])
            .with_min_inner_size([980.0_f32, 640.0_f32]),
        ..Default::default()
    };
    eframe::run_native(
        "Bynox",
        options,
        Box::new(|cc| Ok(Box::new(BynoxApp::new(cc)))),
    )
}
