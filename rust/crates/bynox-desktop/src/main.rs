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
use bynox_core::storage::{json_escape, parse_json};
use bynox_core::torrent::{MagnetLink, TorrentMetadata};

const UI_HTML: &str = include_str!("ui.html");
const DEFAULT_PORT: u16 = 47621;

#[derive(Debug, Clone)]
struct DesktopSettings {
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
    capture_excluded_hosts: Vec<String>,
}

impl Default for DesktopSettings {
    fn default() -> Self {
        Self {
            download_dir: default_downloads_dir().to_string_lossy().to_string(),
            organize_by_category: true,
            max_concurrent: 3,
            default_streams: 0, // Auto
            hedge_enabled: true,
            global_speed_limit_bps: 0,
            slow_mode: SlowModeConfig::default(),
            allowance: DataAllowance::default(),
            schedule: DayTimeSchedule::default(),
            capture_min_bytes: 1024 * 1024, // 1 MB
            capture_excluded_hosts: Vec::new(),
        }
    }
}

#[derive(Debug, Clone)]
struct DesktopTask {
    id: u64,
    title: String,
    url: String,
    kind: String, // "http", "magnet", "torrent", "nzb"
    category: String,
    output_path: String,
    status: String, // "queued", "downloading", "paused", "completed", "failed", "scheduled"
    status_message: String,
    total_bytes: u64,
    downloaded_bytes: u64,
    speed_bps: u64,
    speed_limit_bps: u64,
    streams: usize, // 0 = Auto
    supports_range: bool,
    selected_networks: Vec<String>,
    adapter_bytes: HashMap<String, u64>,
    adapter_speeds: HashMap<String, u64>,
    chunk_states: Vec<u8>, // 0=pending, 1=active, 2=done (sampled <= 64 bars)
    cookies: String,
    referer: String,
    user_agent: String,
    files_preview: Vec<(String, u64, bool)>, // (path, size, selected)
    created_at: u64,
}

struct RuntimeHandle {
    cancel: Arc<AtomicBool>,
}

struct AppState {
    next_id: u64,
    settings: DesktopSettings,
    adapters: Vec<NetworkAdapter>,
    tasks: Vec<DesktopTask>,
    runtimes: HashMap<u64, RuntimeHandle>,
    state_file: PathBuf,
}

impl AppState {
    fn new() -> Self {
        let state_file = config_dir().join("state.json");
        let adapters = discover_adapters();
        let mut s = Self {
            next_id: 1,
            settings: DesktopSettings::default(),
            adapters,
            tasks: Vec::new(),
            runtimes: HashMap::new(),
            state_file,
        };
        s.load_from_disk();
        s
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
        let json = self.export_backup_json(true);
        let tmp = self.state_file.with_extension("json.tmp");
        if fs::write(&tmp, json).is_ok() {
            let _ = fs::rename(&tmp, &self.state_file);
        }
    }

    fn load_from_disk(&mut self) {
        let Ok(raw) = fs::read_to_string(&self.state_file) else {
            return;
        };
        let Ok(root) = parse_json(&raw) else {
            return;
        };
        if let Some(st) = root.get("settings") {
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
                self.settings.slow_mode.limit_bytes_per_sec = v.max(1024);
            }
            if let Some(v) = st.get("allowanceEnabled").and_then(|v| v.as_bool()) {
                self.settings.allowance.enabled = v;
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
            if let Some(bynox_core::storage::JsonValue::Array(arr)) = st.get("captureExcludedHosts")
            {
                self.settings.capture_excluded_hosts = arr
                    .iter()
                    .filter_map(|i| i.as_str().map(|s| s.to_string()))
                    .collect();
            }
        }
        if let Some(bynox_core::storage::JsonValue::Array(arr)) = root.get("tasks") {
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
                    supports_range: item.get("supportsRange").and_then(|v| v.as_bool()).unwrap_or(false),
                    selected_networks: Vec::new(),
                    adapter_bytes: HashMap::new(),
                    adapter_speeds: HashMap::new(),
                    chunk_states: Vec::new(),
                    cookies: String::new(),
                    referer: String::new(),
                    user_agent: String::new(),
                    files_preview: Vec::new(),
                    created_at: item.get("createdAt").and_then(|v| v.as_u64()).unwrap_or(0),
                });
            }
            self.next_id = max_id + 1;
        }
    }

    fn export_backup_json(&self, include_local_state: bool) -> String {
        let excluded = self
            .settings
            .capture_excluded_hosts
            .iter()
            .map(|h| json_escape(h))
            .collect::<Vec<_>>()
            .join(",");
        let tasks_json = self
            .tasks
            .iter()
            .map(|t| task_json(t, include_local_state))
            .collect::<Vec<_>>()
            .join(",");
        let adapters_json = self
            .adapters
            .iter()
            .map(adapter_json)
            .collect::<Vec<_>>()
            .join(",");
        format!(
            "{{\"version\":1,\"secretsIncluded\":false,\"platform\":{},\"settings\":{{\"downloadDir\":{},\"organizeByCategory\":{},\"maxConcurrent\":{},\"defaultStreams\":{},\"hedgeEnabled\":{},\"globalSpeedLimitBps\":{},\"slowModeEnabled\":{},\"slowModeLimitBps\":{},\"allowanceEnabled\":{},\"allowancePeriod\":{},\"allowanceLimitBytes\":{},\"allowanceUsedBytes\":{},\"scheduleEnabled\":{},\"scheduleStartMinute\":{},\"scheduleEndMinute\":{},\"scheduleDaysMask\":{},\"captureMinBytes\":{},\"captureExcludedHosts\":[{excluded}]}},\"adapters\":[{adapters_json}],\"tasks\":[{tasks_json}]}}",
            json_escape(env::consts::OS),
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
        )
    }

    fn snapshot_json(&self) -> String {
        let total_speed: u64 = self.tasks.iter().map(|t| t.speed_bps).sum();
        let active_count = self.tasks.iter().filter(|t| t.status == "downloading").count();
        let queued_count = self.tasks.iter().filter(|t| t.status == "queued").count();
        let completed_count = self.tasks.iter().filter(|t| t.status == "completed").count();
        let tasks_json = self
            .tasks
            .iter()
            .map(|t| task_json(t, false))
            .collect::<Vec<_>>()
            .join(",");
        let adapters_json = self
            .adapters
            .iter()
            .map(adapter_json)
            .collect::<Vec<_>>()
            .join(",");
        let excluded = self
            .settings
            .capture_excluded_hosts
            .iter()
            .map(|h| json_escape(h))
            .collect::<Vec<_>>()
            .join(",");
        format!(
            "{{\"platform\":{},\"totalSpeedBps\":{total_speed},\"effectiveGlobalLimitBps\":{},\"activeCount\":{active_count},\"queuedCount\":{queued_count},\"completedCount\":{completed_count},\"hasCurl\":{},\"settings\":{{\"downloadDir\":{},\"organizeByCategory\":{},\"maxConcurrent\":{},\"defaultStreams\":{},\"hedgeEnabled\":{},\"globalSpeedLimitBps\":{},\"slowModeEnabled\":{},\"slowModeLimitBps\":{},\"allowanceEnabled\":{},\"allowancePeriod\":{},\"allowanceLimitBytes\":{},\"allowanceUsedBytes\":{},\"scheduleEnabled\":{},\"scheduleStartMinute\":{},\"scheduleEndMinute\":{},\"scheduleDaysMask\":{},\"captureMinBytes\":{},\"captureExcludedHosts\":[{excluded}]}},\"adapters\":[{adapters_json}],\"tasks\":[{tasks_json}]}}",
            json_escape(env::consts::OS),
            self.effective_global_limit(),
            has_curl_binary(),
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
        )
    }
}

fn adapter_json(a: &NetworkAdapter) -> String {
    format!(
        "{{\"id\":{},\"systemName\":{},\"displayName\":{},\"ipv4\":{},\"colorHex\":{},\"enabled\":{},\"speedLimitBps\":{},\"liveSpeedBps\":{},\"downloadedBytes\":{},\"kind\":{}}}",
        json_escape(&a.id),
        json_escape(&a.system_name),
        json_escape(&a.display_name),
        json_escape(&a.ipv4),
        json_escape(&a.color_hex),
        a.enabled,
        a.speed_limit_bytes_per_sec,
        a.live_speed_bytes_per_sec,
        a.downloaded_bytes,
        json_escape(&a.kind),
    )
}

fn task_json(t: &DesktopTask, _include_state: bool) -> String {
    let net_bytes = t
        .adapter_bytes
        .iter()
        .map(|(k, v)| format!("{}:{v}", json_escape(k)))
        .collect::<Vec<_>>()
        .join(",");
    let net_speeds = t
        .adapter_speeds
        .iter()
        .map(|(k, v)| format!("{}:{v}", json_escape(k)))
        .collect::<Vec<_>>()
        .join(",");
    let sel_nets = t
        .selected_networks
        .iter()
        .map(|n| json_escape(n))
        .collect::<Vec<_>>()
        .join(",");
    let chunks = t
        .chunk_states
        .iter()
        .map(|c| c.to_string())
        .collect::<Vec<_>>()
        .join(",");
    let files = t
        .files_preview
        .iter()
        .map(|(p, s, sel)| format!("{{\"path\":{},\"size\":{s},\"selected\":{sel}}}", json_escape(p)))
        .collect::<Vec<_>>()
        .join(",");
    format!(
        "{{\"id\":{},\"title\":{},\"url\":{},\"kind\":{},\"category\":{},\"outputPath\":{},\"status\":{},\"statusMessage\":{},\"totalBytes\":{},\"downloadedBytes\":{},\"speedBps\":{},\"speedLimitBps\":{},\"streams\":{},\"supportsRange\":{},\"selectedNetworks\":[{sel_nets}],\"adapterBytes\":{{{net_bytes}}},\"adapterSpeeds\":{{{net_speeds}}},\"chunkStates\":[{chunks}],\"files\":[{files}],\"createdAt\":{}}}",
        t.id,
        json_escape(&t.title),
        json_escape(&t.url),
        json_escape(&t.kind),
        json_escape(&t.category),
        json_escape(&t.output_path),
        json_escape(&t.status),
        json_escape(&t.status_message),
        t.total_bytes,
        t.downloaded_bytes,
        t.speed_bps,
        t.speed_limit_bps,
        t.streams,
        t.supports_range,
        t.created_at,
    )
}

fn config_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        if let Ok(appdata) = env::var("APPDATA") {
            return PathBuf::from(appdata).join("Bynox");
        }
    }
    if let Ok(home) = env::var("HOME") {
        return PathBuf::from(home).join(".config").join("bynox");
    }
    env::temp_dir().join("bynox")
}

fn default_downloads_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        if let Ok(profile) = env::var("USERPROFILE") {
            return PathBuf::from(profile).join("Downloads").join("Bynox");
        }
    }
    if let Ok(home) = env::var("HOME") {
        return PathBuf::from(home).join("Downloads").join("Bynox");
    }
    env::temp_dir().join("BynoxDownloads")
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn has_curl_binary() -> bool {
    let bin = if cfg!(target_os = "windows") {
        "curl.exe"
    } else {
        "curl"
    };
    Command::new(bin)
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn curl_bin() -> &'static str {
    if cfg!(target_os = "windows") {
        "curl.exe"
    } else {
        "curl"
    }
}

fn start_task_worker(state: Arc<Mutex<AppState>>, task_id: u64) {
    let (task, adapters, settings, cancel) = {
        let mut st = state.lock().unwrap();
        let active = st.tasks.iter().filter(|t| t.status == "downloading").count();
        if active >= st.settings.max_concurrent {
            if let Some(t) = st.tasks.iter_mut().find(|t| t.id == task_id) {
                t.status = "queued".to_string();
                t.status_message = "Queued (concurrency limit)".to_string();
            }
            return;
        }
        if !st.settings.allowance.can_transfer(1) {
            if let Some(t) = st.tasks.iter_mut().find(|t| t.id == task_id) {
                t.status = "paused".to_string();
                t.status_message = "Data allowance reached".to_string();
            }
            return;
        }
        let Some(t) = st.tasks.iter_mut().find(|t| t.id == task_id) else {
            return;
        };
        if t.kind != "http" {
            t.status = "paused".to_string();
            t.status_message = match t.kind.as_str() {
                "magnet" | "torrent" => "Metadata ready (connect librqbit for live P2P)".to_string(),
                "nzb" => "NZB parsed (configure NNTP news server to fetch)".to_string(),
                _ => "Queued".to_string(),
            };
            st.save_to_disk();
            return;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        t.status = "downloading".to_string();
        t.status_message = "Connecting across networks...".to_string();
        let task_snapshot = t.clone();
        st.runtimes.insert(
            task_id,
            RuntimeHandle {
                cancel: Arc::clone(&cancel),
            },
        );
        let adapters: Vec<NetworkAdapter> = st
            .adapters
            .iter()
            .filter(|a| {
                a.enabled
                    && (task_snapshot.selected_networks.is_empty()
                        || task_snapshot.selected_networks.contains(&a.id))
            })
            .cloned()
            .collect();
        (task_snapshot, adapters, st.settings.clone(), cancel)
    };

    thread::spawn(move || {
        let out_path = PathBuf::from(&task.output_path);
        if let Some(parent) = out_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let result = if has_curl_binary() && (task.url.starts_with("https://") || adapters.len() > 1 || !task.cookies.is_empty()) {
            run_curl_multinet(&state, &task, &out_path, &adapters, &settings, &cancel)
        } else {
            run_std_http(&state, &task, &out_path, &adapters, &settings, &cancel)
        };

        let mut next_queued = None;
        {
            let mut st = state.lock().unwrap();
            st.runtimes.remove(&task_id);
            for a in &mut st.adapters {
                a.live_speed_bytes_per_sec = 0;
            }
            if let Some(t) = st.tasks.iter_mut().find(|t| t.id == task_id) {
                t.speed_bps = 0;
                t.adapter_speeds.clear();
                match result {
                    Ok(total) => {
                        t.status = "completed".to_string();
                        t.status_message = "Completed".to_string();
                        t.total_bytes = total;
                        t.downloaded_bytes = total;
                        t.chunk_states = vec![2; t.chunk_states.len().max(1)];
                        st.settings.allowance.record(total);
                    }
                    Err(msg) if cancel.load(Ordering::Relaxed) || msg == "PAUSED" => {
                        t.status = "paused".to_string();
                        t.status_message = "Paused".to_string();
                    }
                    Err(msg) => {
                        t.status = "failed".to_string();
                        t.status_message = msg;
                    }
                }
            }
            st.save_to_disk();
            if st.tasks.iter().filter(|t| t.status == "downloading").count() < st.settings.max_concurrent {
                next_queued = st
                    .tasks
                    .iter()
                    .find(|t| t.status == "queued" && t.kind == "http")
                    .map(|t| t.id);
            }
        }
        if let Some(next_id) = next_queued {
            start_task_worker(Arc::clone(&state), next_id);
        }
    });
}

fn run_std_http(
    state: &Arc<Mutex<AppState>>,
    task: &DesktopTask,
    out_path: &Path,
    adapters: &[NetworkAdapter],
    settings: &DesktopSettings,
    cancel: &Arc<AtomicBool>,
) -> Result<u64, String> {
    let conns = if task.streams > 0 {
        task.streams.min(16) as u8
    } else {
        (adapters.len().max(1) * 2).min(8) as u8
    };
    let limit = {
        let st = state.lock().unwrap();
        let g = st.effective_global_limit();
        match (task.speed_limit_bps, g) {
            (0, x) => x,
            (x, 0) => x,
            (a, b) => a.min(b),
        }
    };
    let opts = DownloadOptions {
        connections: conns,
        speed_limit_bytes_per_sec: limit,
        resume: true,
        timeout: Duration::from_secs(30),
    };
    let started = Instant::now();
    let state_c = Arc::clone(state);
    let task_id = task.id;
    let first_adapter = adapters.first().map(|a| a.id.clone()).unwrap_or_else(|| "default".into());
    let cb = Arc::new(move |done: u64, total: Option<u64>| {
        let elapsed_ms = started.elapsed().as_millis().max(1) as u64;
        let speed = (done * 1000) / elapsed_ms;
        if let Ok(mut st) = state_c.lock() {
            if let Some(t) = st.tasks.iter_mut().find(|t| t.id == task_id) {
                t.downloaded_bytes = done;
                if let Some(tot) = total {
                    t.total_bytes = tot;
                    t.supports_range = true;
                }
                t.speed_bps = speed;
                t.status_message = "Downloading (multi-segment)".to_string();
                t.adapter_bytes.insert(first_adapter.clone(), done);
                t.adapter_speeds.insert(first_adapter.clone(), speed);
                let pct = total.filter(|&v| v > 0).map(|v| (done * 32) / v).unwrap_or(0) as usize;
                t.chunk_states = (0..32)
                    .map(|i| if i < pct { 2 } else if i == pct { 1 } else { 0 })
                    .collect();
            }
        }
    });
    let _ = settings;
    match download_http(&task.url, out_path, &opts, SpeedLimiter::new(limit), Arc::clone(cancel), Some(cb)) {
        Ok(report) => Ok(report.total_bytes),
        Err(_e) if cancel.load(Ordering::Relaxed) => Err("PAUSED".to_string()),
        Err(e) => Err(e.to_string()),
    }
}

fn curl_probe(url: &str, task: &DesktopTask) -> (Option<u64>, bool, Option<String>) {
    let mut cmd = Command::new(curl_bin());
    cmd.args(["-sSLI", "--max-time", "20", url]);
    if !task.user_agent.is_empty() {
        cmd.args(["-A", &task.user_agent]);
    }
    if !task.referer.is_empty() {
        cmd.args(["-e", &task.referer]);
    }
    if !task.cookies.is_empty() {
        cmd.args(["-H", &format!("Cookie: {}", task.cookies)]);
    }
    let Ok(out) = cmd.output() else {
        return (None, false, None);
    };
    let text = String::from_utf8_lossy(&out.stdout);
    let mut content_len = None;
    let mut accepts_ranges = false;
    let mut filename = None;
    for line in text.lines() {
        let lower = line.to_ascii_lowercase();
        if lower.starts_with("http/") {
            // Reset per redirect hop
            content_len = None;
            accepts_ranges = false;
            filename = None;
        } else if let Some(v) = lower.strip_prefix("content-length:") {
            content_len = v.trim().parse::<u64>().ok();
        } else if let Some(v) = lower.strip_prefix("accept-ranges:") {
            accepts_ranges = v.to_ascii_lowercase().contains("bytes");
        } else if lower.starts_with("content-disposition:") {
            if let Some((_, val)) = line.split_once(':') {
                filename = parse_content_disposition(val.trim());
            }
        }
    }
    (content_len, accepts_ranges, filename)
}

/// Real multi-network chunk downloader using system `curl` (`curl.exe` on Windows)
/// with `--interface <adapter-ipv4>` socket binding and dynamic weighted chunk queue + hedging.
fn run_curl_multinet(
    state: &Arc<Mutex<AppState>>,
    task: &DesktopTask,
    out_path: &Path,
    adapters: &[NetworkAdapter],
    settings: &DesktopSettings,
    cancel: &Arc<AtomicBool>,
) -> Result<u64, String> {
    let (content_len, accepts_ranges, detected_name) = curl_probe(&task.url, task);
    if let Some(name) = detected_name {
        if let Ok(mut st) = state.lock() {
            if let Some(t) = st.tasks.iter_mut().find(|t| t.id == task.id) {
                t.title = name.clone();
                t.category = DownloadCategory::from_filename(&name).folder_name().to_string();
            }
        }
    }

    // Single-stream fallback when size unknown or Range unsupported
    let Some(total_bytes) = content_len.filter(|&v| v > 0 && accepts_ranges) else {
        let mut cmd = Command::new(curl_bin());
        cmd.args(["-sSL", "-C", "-", "--output", &out_path.to_string_lossy()]);
        if let Some(a) = adapters.first() {
            if !a.ipv4.is_empty() {
                cmd.args(["--interface", &a.ipv4]);
            }
        }
        let limit = task.speed_limit_bps;
        if limit > 0 {
            cmd.args(["--limit-rate", &limit.to_string()]);
        }
        if !task.cookies.is_empty() {
            cmd.args(["-H", &format!("Cookie: {}", task.cookies)]);
        }
        if !task.referer.is_empty() {
            cmd.args(["-e", &task.referer]);
        }
        cmd.arg(&task.url);
        let status = cmd.status().map_err(|e| format!("curl launch failed: {e}"))?;
        if cancel.load(Ordering::Relaxed) {
            return Err("PAUSED".to_string());
        }
        if !status.success() {
            return Err(format!("curl exited with status {status}"));
        }
        return Ok(fs::metadata(out_path).map(|m| m.len()).unwrap_or(0));
    };

    // Pre-allocate destination file
    {
        let f = OpenOptions::new()
            .create(true)
            .write(true)
            .open(out_path)
            .map_err(|e| e.to_string())?;
        f.set_len(total_bytes).map_err(|e| e.to_string())?;
    }

    let worker_count = if task.streams > 0 {
        task.streams.clamp(1, 16)
    } else {
        (adapters.len().max(1) * 2).clamp(2, 8)
    };
    let planner = Arc::new(Mutex::new(ChunkPlanner::new(
        total_bytes,
        worker_count,
        settings.hedge_enabled,
    )));
    {
        let p = planner.lock().unwrap();
        let mut st = state.lock().unwrap();
        if let Some(t) = st.tasks.iter_mut().find(|t| t.id == task.id) {
            t.total_bytes = total_bytes;
            t.supports_range = true;
            t.chunk_states = vec![0; p.chunks.len().min(64)];
            t.status_message = format!("Combining {} network(s)", adapters.len().max(1));
        }
    }

    let active_adapters: Vec<NetworkAdapter> = if adapters.is_empty() {
        vec![NetworkAdapter {
            id: "default".into(),
            system_name: "Default".into(),
            display_name: "Default".into(),
            ipv4: String::new(),
            color_hex: "#B4A5F8".into(),
            enabled: true,
            speed_limit_bytes_per_sec: 0,
            live_speed_bytes_per_sec: 0,
            downloaded_bytes: 0,
            latency_ms: None,
            kind: "other".into(),
        }]
    } else {
        adapters.to_vec()
    };

    let started = Instant::now();
    let mut handles = Vec::new();
    let first_err: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));

    for w in 0..worker_count {
        let adapter = active_adapters[w % active_adapters.len()].clone();
        let planner_c = Arc::clone(&planner);
        let state_c = Arc::clone(state);
        let cancel_c = Arc::clone(cancel);
        let err_c = Arc::clone(&first_err);
        let url_c = task.url.clone();
        let out_c = out_path.to_path_buf();
        let cookies = task.cookies.clone();
        let referer = task.referer.clone();
        let ua = task.user_agent.clone();
        let task_id = task.id;
        let task_limit = task.speed_limit_bps;

        handles.push(thread::spawn(move || {
            loop {
                if cancel_c.load(Ordering::Relaxed) {
                    return;
                }
                let next = {
                    let mut p = planner_c.lock().unwrap();
                    if p.all_completed() {
                        return;
                    }
                    p.claim_next(&adapter.id)
                };
                let Some(chunk) = next else {
                    thread::sleep(Duration::from_millis(80));
                    let done = planner_c.lock().unwrap().all_completed();
                    if done {
                        return;
                    }
                    continue;
                };

                let tmp_chunk = out_c.with_extension(format!("part.{}.{}", chunk.index, w));
                let mut cmd = Command::new(curl_bin());
                cmd.args([
                    "-sSL",
                    "--fail",
                    "--max-time",
                    "120",
                    "-r",
                    &format!("{}-{}", chunk.start, chunk.end),
                    "--output",
                    &tmp_chunk.to_string_lossy(),
                ]);
                if !adapter.ipv4.is_empty() {
                    cmd.args(["--interface", &adapter.ipv4]);
                }
                let eff_limit = if adapter.speed_limit_bytes_per_sec > 0 {
                    adapter.speed_limit_bytes_per_sec
                } else {
                    task_limit
                };
                if eff_limit > 0 {
                    cmd.args(["--limit-rate", &eff_limit.to_string()]);
                }
                if !cookies.is_empty() {
                    cmd.args(["-H", &format!("Cookie: {cookies}")]);
                }
                if !referer.is_empty() {
                    cmd.args(["-e", &referer]);
                }
                if !ua.is_empty() {
                    cmd.args(["-A", &ua]);
                }
                cmd.arg(&url_c);

                let status = cmd.status();
                if cancel_c.load(Ordering::Relaxed) {
                    let _ = fs::remove_file(&tmp_chunk);
                    return;
                }
                match status {
                    Ok(st_ok) if st_ok.success() => {
                        let written = (|| -> std::io::Result<()> {
                            let mut src = File::open(&tmp_chunk)?;
                            let mut dst = OpenOptions::new().write(true).open(&out_c)?;
                            dst.seek(SeekFrom::Start(chunk.start))?;
                            let mut buf = [0u8; 64 * 1024];
                            loop {
                                let n = src.read(&mut buf)?;
                                if n == 0 {
                                    break;
                                }
                                dst.write_all(&buf[..n])?;
                            }
                            Ok(())
                        })();
                        let _ = fs::remove_file(&tmp_chunk);
                        if let Err(e) = written {
                            *err_c.lock().unwrap() = Some(format!("disk write failed: {e}"));
                            cancel_c.store(true, Ordering::Relaxed);
                            return;
                        }
                        let (done_bytes, by_adapter, sampled_chunks) = {
                            let mut p = planner_c.lock().unwrap();
                            p.mark_completed(chunk.index, &adapter.id);
                            let done_bytes: u64 = p.chunks.iter().map(|c| c.downloaded).sum();
                            let by_adapter = p.bytes_by_adapter();
                            let sampled: Vec<u8> = p
                                .chunks
                                .iter()
                                .take(64)
                                .map(|c| match c.status {
                                    ChunkStatus::Pending => 0,
                                    ChunkStatus::InProgress => 1,
                                    ChunkStatus::Completed => 2,
                                })
                                .collect();
                            (done_bytes, by_adapter, sampled)
                        };
                        let elapsed_ms = started.elapsed().as_millis().max(1) as u64;
                        let speed = (done_bytes * 1000) / elapsed_ms;
                        if let Ok(mut st) = state_c.lock() {
                            for (aid, bytes) in &by_adapter {
                                if let Some(a) = st.adapters.iter_mut().find(|a| &a.id == aid) {
                                    a.downloaded_bytes = a.downloaded_bytes.max(*bytes);
                                    a.live_speed_bytes_per_sec = (*bytes * 1000) / elapsed_ms;
                                }
                            }
                            if let Some(t) = st.tasks.iter_mut().find(|t| t.id == task_id) {
                                t.downloaded_bytes = done_bytes;
                                t.speed_bps = speed;
                                t.adapter_bytes = by_adapter;
                                t.chunk_states = sampled_chunks;
                            }
                        }
                    }
                    Ok(st_err) => {
                        let _ = fs::remove_file(&tmp_chunk);
                        *err_c.lock().unwrap() = Some(format!("chunk {} failed ({st_err})", chunk.index));
                        cancel_c.store(true, Ordering::Relaxed);
                        return;
                    }
                    Err(e) => {
                        let _ = fs::remove_file(&tmp_chunk);
                        *err_c.lock().unwrap() = Some(format!("curl error: {e}"));
                        cancel_c.store(true, Ordering::Relaxed);
                        return;
                    }
                }
            }
        }));
    }

    for h in handles {
        let _ = h.join();
    }
    if cancel.load(Ordering::Relaxed) {
        if let Some(err) = first_err.lock().unwrap().clone() {
            return Err(err);
        }
        return Err("PAUSED".to_string());
    }
    Ok(total_bytes)
}

fn open_desktop_window(url: &str) {
    #[cfg(target_os = "windows")]
    {
        // Try Edge app mode first for a clean borderless desktop app feel, else default browser.
        let edge_paths = [
            r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
            r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
        ];
        for p in edge_paths {
            if Path::new(p).exists() {
                if Command::new(p)
                    .arg(format!("--app={url}"))
                    .arg("--window-size=1220,780")
                    .spawn()
                    .is_ok()
                {
                    return;
                }
            }
        }
        let _ = Command::new("cmd").args(["/C", "start", "", url]).spawn();
    }
    #[cfg(target_os = "linux")]
    {
        let _ = Command::new("xdg-open").arg(url).spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("open").arg(url).spawn();
    }
}

fn open_folder_reveal(path: &str) {
    #[cfg(target_os = "windows")]
    {
        let target = Path::new(path);
        if target.exists() {
            let _ = Command::new("explorer.exe")
                .args(["/select,", &target.to_string_lossy()])
                .spawn();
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

fn create_task_from_json(state: &Arc<Mutex<AppState>>, body: &str, auto_start: bool) -> Result<u64, String> {
    let json = parse_json(body).map_err(|e| e.to_string())?;
    let url = json
        .get("url")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if url.is_empty() {
        return Err("missing url".to_string());
    }
    let override_name = json
        .get("filename")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let streams = json.get("streams").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let cookies = json.get("cookies").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let referer = json.get("referer").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let user_agent = json.get("userAgent").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let selected_networks: Vec<String> = match json.get("networks") {
        Some(bynox_core::storage::JsonValue::Array(arr)) => arr
            .iter()
            .filter_map(|v| v.as_str().map(|s| s.to_string()))
            .collect(),
        _ => Vec::new(),
    };

    let (kind, title, files_preview) = if url.to_ascii_lowercase().starts_with("magnet:?") {
        let m = MagnetLink::parse(&url).map_err(|e| e.to_string())?;
        let name = override_name
            .or(m.display_name)
            .unwrap_or_else(|| format!("Torrent_{}", &m.info_hash[..8.min(m.info_hash.len())]));
        ("magnet".to_string(), name, Vec::new())
    } else if url.to_ascii_lowercase().ends_with(".torrent") && Path::new(&url).exists() {
        let raw = fs::read(&url).map_err(|e| e.to_string())?;
        let meta = TorrentMetadata::from_bencode(&raw).map_err(|e| e.to_string())?;
        let files = meta
            .files
            .iter()
            .map(|f| (f.path.clone(), f.length, f.selected))
            .collect();
        ("torrent".to_string(), override_name.unwrap_or(meta.name), files)
    } else if url.to_ascii_lowercase().ends_with(".nzb") && Path::new(&url).exists() {
        let xml = fs::read_to_string(&url).map_err(|e| e.to_string())?;
        let doc = parse_nzb(&xml).map_err(|e| e.to_string())?;
        let files = doc
            .files
            .iter()
            .map(|f| (f.filename.clone(), f.total_bytes, f.selected))
            .collect();
        let name = override_name.unwrap_or_else(|| {
            doc.files
                .first()
                .map(|f| f.filename.clone())
                .unwrap_or_else(|| "Usenet_Download".into())
        });
        ("nzb".to_string(), name, files)
    } else {
        let parsed = ParsedUrl::parse(&url).map_err(|e| e.to_string())?;
        let name = override_name.unwrap_or_else(|| {
            if parsed.scheme == "http" {
                probe_http(&url, Duration::from_secs(5))
                    .map(|p| p.filename)
                    .unwrap_or_else(|_| parsed.suggested_filename())
            } else {
                parsed.suggested_filename()
            }
        });
        ("http".to_string(), name, Vec::new())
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
        let eff_streams = if streams == 0 {
            st.settings.default_streams
        } else {
            streams
        };
        st.tasks.insert(
            0,
            DesktopTask {
                id,
                title,
                url,
                kind,
                category,
                output_path: out_path.to_string_lossy().to_string(),
                status: "queued".to_string(),
                status_message: "Queued".to_string(),
                total_bytes: 0,
                downloaded_bytes: 0,
                speed_bps: 0,
                speed_limit_bps: 0,
                streams: eff_streams,
                supports_range: false,
                selected_networks,
                adapter_bytes: HashMap::new(),
                adapter_speeds: HashMap::new(),
                chunk_states: Vec::new(),
                cookies,
                referer,
                user_agent,
                files_preview,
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

fn handle_client(mut stream: TcpStream, state: Arc<Mutex<AppState>>) {
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let mut request_line = String::new();
    if reader.read_line(&mut request_line).unwrap_or(0) == 0 {
        return;
    }
    let parts: Vec<&str> = request_line.split_whitespace().collect();
    if parts.len() < 2 {
        return;
    }
    let method = parts[0];
    let path = parts[1].split('?').next().unwrap_or("/");

    let mut content_length = 0_usize;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" || line == "\n" {
            break;
        }
        if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
            content_length = v.trim().parse().unwrap_or(0);
        }
    }
    let mut body_bytes = vec![0u8; content_length.min(4 * 1024 * 1024)];
    if content_length > 0 {
        let _ = reader.read_exact(&mut body_bytes);
    }
    let body = String::from_utf8_lossy(&body_bytes).to_string();

    if method == "OPTIONS" {
        let _ = write_http(&mut stream, 204, "text/plain", "");
        return;
    }

    let (status, content_type, resp) = route_request(&state, method, path, &body);
    let _ = write_http(&mut stream, status, content_type, &resp);
}

fn route_request(
    state: &Arc<Mutex<AppState>>,
    method: &str,
    path: &str,
    body: &str,
) -> (u16, &'static str, String) {
    match (method, path) {
        ("GET", "/") | ("GET", "/index.html") => (200, "text/html; charset=utf-8", UI_HTML.to_string()),
        ("GET", "/api/state") => {
            let st = state.lock().unwrap();
            (200, "application/json", st.snapshot_json())
        }
        ("POST", "/api/networks/refresh") => {
            let fresh = discover_adapters();
            let mut st = state.lock().unwrap();
            for f in fresh {
                if let Some(existing) = st.adapters.iter_mut().find(|a| a.id == f.id) {
                    existing.ipv4 = f.ipv4;
                    existing.system_name = f.system_name;
                } else {
                    st.adapters.push(f);
                }
            }
            (200, "application/json", st.snapshot_json())
        }
        ("POST", "/api/networks/update") => {
            let Ok(json) = parse_json(body) else {
                return (400, "application/json", r#"{"ok":false,"error":"invalid json"}"#.into());
            };
            let Some(id) = json.get("id").and_then(|v| v.as_str()) else {
                return (400, "application/json", r#"{"ok":false,"error":"missing id"}"#.into());
            };
            let mut st = state.lock().unwrap();
            if let Some(a) = st.adapters.iter_mut().find(|a| a.id == id) {
                if let Some(v) = json.get("enabled").and_then(|v| v.as_bool()) {
                    a.enabled = v;
                }
                if let Some(v) = json.get("displayName").and_then(|v| v.as_str()) {
                    if !v.trim().is_empty() {
                        a.display_name = v.trim().to_string();
                    }
                }
                if let Some(v) = json.get("colorHex").and_then(|v| v.as_str()) {
                    if v.starts_with('#') {
                        a.color_hex = v.to_string();
                    }
                }
                if let Some(v) = json.get("speedLimitBps").and_then(|v| v.as_u64()) {
                    a.speed_limit_bytes_per_sec = v;
                }
            }
            st.save_to_disk();
            (200, "application/json", r#"{"ok":true}"#.into())
        }
        ("POST", "/api/tasks") | ("POST", "/api/capture") => {
            match create_task_from_json(state, body, true) {
                Ok(id) => (200, "application/json", format!("{{\"ok\":true,\"id\":{id}}}")),
                Err(e) => (400, "application/json", format!("{{\"ok\":false,\"error\":{}}}", json_escape(&e))),
            }
        }
        ("POST", "/api/tasks/action") => {
            let Ok(json) = parse_json(body) else {
                return (400, "application/json", r#"{"ok":false,"error":"invalid json"}"#.into());
            };
            let action = json.get("action").and_then(|v| v.as_str()).unwrap_or("");
            let id = json.get("id").and_then(|v| v.as_u64()).unwrap_or(0);
            match action {
                "pause" => {
                    let mut st = state.lock().unwrap();
                    if let Some(rt) = st.runtimes.get(&id) {
                        rt.cancel.store(true, Ordering::Relaxed);
                    }
                    if let Some(t) = st.tasks.iter_mut().find(|t| t.id == id) {
                        t.status = "paused".into();
                        t.status_message = "Paused".into();
                        t.speed_bps = 0;
                    }
                    st.save_to_disk();
                    (200, "application/json", r#"{"ok":true}"#.into())
                }
                "resume" | "retry" => {
                    start_task_worker(Arc::clone(state), id);
                    (200, "application/json", r#"{"ok":true}"#.into())
                }
                "relink" => {
                    let new_url = json.get("newUrl").and_then(|v| v.as_str()).unwrap_or("").trim();
                    if new_url.is_empty() {
                        return (400, "application/json", r#"{"ok":false,"error":"missing newUrl"}"#.into());
                    }
                    let mut st = state.lock().unwrap();
                    if let Some(t) = st.tasks.iter_mut().find(|t| t.id == id) {
                        t.url = new_url.to_string();
                        t.status = "paused".into();
                        t.status_message = "Link updated — press Resume".into();
                    }
                    st.save_to_disk();
                    (200, "application/json", r#"{"ok":true}"#.into())
                }
                "limit" => {
                    let limit = json.get("limitBps").and_then(|v| v.as_u64()).unwrap_or(0);
                    let mut st = state.lock().unwrap();
                    if let Some(t) = st.tasks.iter_mut().find(|t| t.id == id) {
                        t.speed_limit_bps = limit;
                    }
                    st.save_to_disk();
                    (200, "application/json", r#"{"ok":true}"#.into())
                }
                "remove" => {
                    let delete_file = json.get("deleteFile").and_then(|v| v.as_bool()).unwrap_or(false);
                    let mut st = state.lock().unwrap();
                    if let Some(rt) = st.runtimes.get(&id) {
                        rt.cancel.store(true, Ordering::Relaxed);
                    }
                    if delete_file {
                        if let Some(t) = st.tasks.iter().find(|t| t.id == id) {
                            let _ = fs::remove_file(&t.output_path);
                        }
                    }
                    st.tasks.retain(|t| t.id != id);
                    st.save_to_disk();
                    (200, "application/json", r#"{"ok":true}"#.into())
                }
                "moveUp" => {
                    let mut st = state.lock().unwrap();
                    if let Some(pos) = st.tasks.iter().position(|t| t.id == id) {
                        if pos > 0 {
                            st.tasks.swap(pos, pos - 1);
                        }
                    }
                    st.save_to_disk();
                    (200, "application/json", r#"{"ok":true}"#.into())
                }
                "moveDown" => {
                    let mut st = state.lock().unwrap();
                    if let Some(pos) = st.tasks.iter().position(|t| t.id == id) {
                        if pos + 1 < st.tasks.len() {
                            st.tasks.swap(pos, pos + 1);
                        }
                    }
                    st.save_to_disk();
                    (200, "application/json", r#"{"ok":true}"#.into())
                }
                "openFolder" => {
                    let path_opt = state
                        .lock()
                        .unwrap()
                        .tasks
                        .iter()
                        .find(|t| t.id == id)
                        .map(|t| t.output_path.clone());
                    if let Some(p) = path_opt {
                        open_folder_reveal(&p);
                    }
                    (200, "application/json", r#"{"ok":true}"#.into())
                }
                _ => (400, "application/json", r#"{"ok":false,"error":"unknown action"}"#.into()),
            }
        }
        ("POST", "/api/settings") => {
            let Ok(json) = parse_json(body) else {
                return (400, "application/json", r#"{"ok":false,"error":"invalid json"}"#.into());
            };
            let mut st = state.lock().unwrap();
            if let Some(v) = json.get("downloadDir").and_then(|v| v.as_str()) {
                if !v.trim().is_empty() {
                    st.settings.download_dir = v.trim().to_string();
                }
            }
            if let Some(v) = json.get("organizeByCategory").and_then(|v| v.as_bool()) {
                st.settings.organize_by_category = v;
            }
            if let Some(v) = json.get("maxConcurrent").and_then(|v| v.as_u64()) {
                st.settings.max_concurrent = (v as usize).clamp(1, 16);
            }
            if let Some(v) = json.get("defaultStreams").and_then(|v| v.as_u64()) {
                st.settings.default_streams = (v as usize).min(16);
            }
            if let Some(v) = json.get("hedgeEnabled").and_then(|v| v.as_bool()) {
                st.settings.hedge_enabled = v;
            }
            if let Some(v) = json.get("globalSpeedLimitBps").and_then(|v| v.as_u64()) {
                st.settings.global_speed_limit_bps = v;
            }
            if let Some(v) = json.get("slowModeEnabled").and_then(|v| v.as_bool()) {
                st.settings.slow_mode.enabled = v;
            }
            if let Some(v) = json.get("slowModeLimitBps").and_then(|v| v.as_u64()) {
                st.settings.slow_mode.limit_bytes_per_sec = v.max(1024);
            }
            if let Some(v) = json.get("allowanceEnabled").and_then(|v| v.as_bool()) {
                st.settings.allowance.enabled = v;
            }
            if let Some(v) = json.get("allowancePeriod").and_then(|v| v.as_str()) {
                st.settings.allowance.period = match v {
                    "weekly" => AllowancePeriod::Weekly,
                    "monthly" => AllowancePeriod::Monthly,
                    _ => AllowancePeriod::Daily,
                };
            }
            if let Some(v) = json.get("allowanceLimitBytes").and_then(|v| v.as_u64()) {
                st.settings.allowance.limit_bytes = v;
            }
            if let Some(v) = json.get("scheduleEnabled").and_then(|v| v.as_bool()) {
                st.settings.schedule.enabled = v;
            }
            if let Some(v) = json.get("scheduleStartMinute").and_then(|v| v.as_u64()) {
                st.settings.schedule.start_minute = (v as u16) % 1440;
            }
            if let Some(v) = json.get("scheduleEndMinute").and_then(|v| v.as_u64()) {
                st.settings.schedule.end_minute = (v as u16) % 1440;
            }
            if let Some(v) = json.get("scheduleDaysMask").and_then(|v| v.as_u64()) {
                st.settings.schedule.days_mask = (v as u8) & 0x7F;
            }
            if let Some(v) = json.get("captureMinBytes").and_then(|v| v.as_u64()) {
                st.settings.capture_min_bytes = v;
            }
            if let Some(bynox_core::storage::JsonValue::Array(arr)) = json.get("captureExcludedHosts")
            {
                st.settings.capture_excluded_hosts = arr
                    .iter()
                    .filter_map(|i| i.as_str().map(|s| s.trim().to_string()))
                    .filter(|s| !s.is_empty())
                    .collect();
            }
            st.save_to_disk();
            (200, "application/json", r#"{"ok":true}"#.into())
        }
        ("GET", "/api/backup") => {
            let st = state.lock().unwrap();
            (200, "application/json", st.export_backup_json(false))
        }
        _ => (404, "application/json", r#"{"ok":false,"error":"not found"}"#.into()),
    }
}

fn write_http(stream: &mut TcpStream, status: u16, content_type: &str, body: &str) -> std::io::Result<()> {
    let reason = match status {
        200 => "OK",
        204 => "No Content",
        400 => "Bad Request",
        404 => "Not Found",
        _ => "Error",
    };
    let resp = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Methods: GET, POST, OPTIONS\r\nAccess-Control-Allow-Headers: Content-Type\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(resp.as_bytes())?;
    stream.flush()
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let headless = args.iter().any(|a| a == "--headless" || a == "--no-window");
    let custom_port = args
        .windows(2)
        .find(|w| w[0] == "--port")
        .and_then(|w| w[1].parse::<u16>().ok());
    let preferred_port = custom_port.unwrap_or(DEFAULT_PORT);

    let listener = TcpListener::bind(("127.0.0.1", preferred_port))
        .or_else(|_| TcpListener::bind(("127.0.0.1", 0)))
        .expect("failed to bind local Bynox Desktop UI port");
    let port = listener.local_addr().unwrap().port();
    let url = format!("http://127.0.0.1:{port}");
    println!("Bynox Desktop running at {url}");

    let state = Arc::new(Mutex::new(AppState::new()));
    if !headless {
        let launch_url = url.clone();
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(250));
            open_desktop_window(&launch_url);
        });
    }

    for stream in listener.incoming() {
        if let Ok(conn) = stream {
            let st_c = Arc::clone(&state);
            thread::spawn(move || handle_client(conn, st_c));
        }
    }
}
