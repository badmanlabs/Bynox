use std::collections::HashMap;
use std::process::Command;

/// Represents a physical or virtual network adapter available for parallel downloads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NetworkAdapter {
    pub id: String,
    pub system_name: String,
    pub display_name: String,
    pub ipv4: String,
    pub color_hex: String,
    pub enabled: bool,
    pub speed_limit_bytes_per_sec: u64,
    pub live_speed_bytes_per_sec: u64,
    pub downloaded_bytes: u64,
    pub latency_ms: Option<u32>,
    pub kind: String, // "wifi", "ethernet", "cellular", "vpn", "other"
}

const DEFAULT_ADAPTER_COLORS: &[&str] = &[
    "#B4A5F8", // lavender
    "#2DD4BF", // cyan
    "#A3E635", // lime
    "#F59E0B", // amber
    "#FB7185", // rose
    "#38BDF8", // sky
];

pub fn default_color_for(index: usize) -> String {
    DEFAULT_ADAPTER_COLORS[index % DEFAULT_ADAPTER_COLORS.len()].to_string()
}

/// Discovers active local IPv4 network adapters on Windows, Linux, or macOS.
/// Always falls back to a default system adapter entry if OS probing yields none.
pub fn discover_adapters() -> Vec<NetworkAdapter> {
    let mut adapters;
    #[cfg(target_os = "windows")]
    {
        adapters = discover_windows_adapters();
    }
    #[cfg(target_os = "linux")]
    {
        adapters = discover_linux_adapters();
    }
    #[cfg(target_os = "macos")]
    {
        adapters = discover_macos_adapters();
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
    {
        adapters = Vec::new();
    }

    if adapters.is_empty() {
        adapters.push(NetworkAdapter {
            id: "default".to_string(),
            system_name: "System Default".to_string(),
            display_name: "Default Network".to_string(),
            ipv4: String::new(),
            color_hex: default_color_for(0),
            enabled: true,
            speed_limit_bytes_per_sec: 0,
            live_speed_bytes_per_sec: 0,
            downloaded_bytes: 0,
            latency_ms: None,
            kind: "other".to_string(),
        });
    }
    adapters
}

#[cfg(target_os = "windows")]
fn discover_windows_adapters() -> Vec<NetworkAdapter> {
    let output = Command::new("powershell")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "Get-NetIPAddress -AddressFamily IPv4 | Where-Object { $_.IPAddress -ne '127.0.0.1' -and $_.IPAddress -notlike '169.254.*' -and $_.InterfaceAlias -notlike '*Loopback*' } | ForEach-Object { \"$($_.InterfaceAlias)|$($_.IPAddress)\" }",
        ])
        .output();
    let Ok(out) = output else {
        return Vec::new();
    };
    let text = String::from_utf8_lossy(&out.stdout);
    let mut result = Vec::new();
    for line in text.lines() {
        let Some((name, ip)) = line.trim().split_once('|') else {
            continue;
        };
        let name = name.trim();
        let ip = ip.trim();
        if name.is_empty() || ip.is_empty() {
            continue;
        }
        let idx = result.len();
        result.push(NetworkAdapter {
            id: sanitize_id(name),
            system_name: name.to_string(),
            display_name: name.to_string(),
            ipv4: ip.to_string(),
            color_hex: default_color_for(idx),
            enabled: true,
            speed_limit_bytes_per_sec: 0,
            live_speed_bytes_per_sec: 0,
            downloaded_bytes: 0,
            latency_ms: None,
            kind: classify_adapter_kind(name),
        });
    }
    result
}

#[cfg(target_os = "linux")]
fn discover_linux_adapters() -> Vec<NetworkAdapter> {
    let output = Command::new("ip")
        .args(["-4", "-o", "addr", "show", "scope", "global"])
        .output();
    let Ok(out) = output else {
        return Vec::new();
    };
    let text = String::from_utf8_lossy(&out.stdout);
    let mut result = Vec::new();
    for line in text.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() < 4 {
            continue;
        }
        let name = parts[1];
        let ip = parts[3].split('/').next().unwrap_or("");
        if name.is_empty() || ip.is_empty() || name.starts_with("lo") {
            continue;
        }
        let idx = result.len();
        result.push(NetworkAdapter {
            id: sanitize_id(name),
            system_name: name.to_string(),
            display_name: name.to_string(),
            ipv4: ip.to_string(),
            color_hex: default_color_for(idx),
            enabled: true,
            speed_limit_bytes_per_sec: 0,
            live_speed_bytes_per_sec: 0,
            downloaded_bytes: 0,
            latency_ms: None,
            kind: classify_adapter_kind(name),
        });
    }
    result
}

#[cfg(target_os = "macos")]
fn discover_macos_adapters() -> Vec<NetworkAdapter> {
    let output = Command::new("ifconfig").output();
    let Ok(out) = output else {
        return Vec::new();
    };
    let text = String::from_utf8_lossy(&out.stdout);
    let mut current = String::new();
    let mut result = Vec::new();
    for line in text.lines() {
        if !line.starts_with('\t') && !line.starts_with(' ') {
            current = line.split(':').next().unwrap_or("").trim().to_string();
        } else if let Some(rest) = line.trim().strip_prefix("inet ") {
            let ip = rest.split_whitespace().next().unwrap_or("");
            if !current.is_empty()
                && current != "lo0"
                && !ip.is_empty()
                && ip != "127.0.0.1"
                && !ip.starts_with("169.254.")
            {
                let idx = result.len();
                result.push(NetworkAdapter {
                    id: sanitize_id(&current),
                    system_name: current.clone(),
                    display_name: current.clone(),
                    ipv4: ip.to_string(),
                    color_hex: default_color_for(idx),
                    enabled: true,
                    speed_limit_bytes_per_sec: 0,
                    live_speed_bytes_per_sec: 0,
                    downloaded_bytes: 0,
                    latency_ms: None,
                    kind: classify_adapter_kind(&current),
                });
            }
        }
    }
    result
}

fn sanitize_id(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect::<String>()
        .trim_matches('-')
        .to_string()
}

fn classify_adapter_kind(name: &str) -> String {
    let lower = name.to_ascii_lowercase();
    if lower.contains("wi-fi") || lower.contains("wifi") || lower.contains("wlan") {
        "wifi".to_string()
    } else if lower.contains("eth") || lower.contains("enp") || lower.contains("eno") {
        "ethernet".to_string()
    } else if lower.contains("rndis")
        || lower.contains("usb")
        || lower.contains("wwan")
        || lower.contains("cell")
        || lower.contains("mobile")
    {
        "cellular".to_string()
    } else if lower.contains("tun")
        || lower.contains("tap")
        || lower.contains("wg")
        || lower.contains("vpn")
        || lower.contains("tailscale")
    {
        "vpn".to_string()
    } else {
        "other".to_string()
    }
}

/// Chunk state for multi-network parallel downloading and tail-chunk racing (hedging).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChunkStatus {
    Pending,
    InProgress,
    Completed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadChunk {
    pub index: usize,
    pub start: u64,
    pub end: u64, // inclusive
    pub downloaded: u64,
    pub status: ChunkStatus,
    pub adapter_id: Option<String>,
    pub hedged: bool,
}

impl DownloadChunk {
    pub fn len(&self) -> u64 {
        self.end.saturating_sub(self.start) + 1
    }

    pub fn is_empty(&self) -> bool {
        self.downloaded >= self.len()
    }
}

/// Shared dynamic chunk queue: faster networks naturally pull more chunks,
/// and idle connections can hedge/race slow remaining chunks near the end of a file.
#[derive(Debug, Clone)]
pub struct ChunkPlanner {
    pub total_bytes: u64,
    pub chunk_size: u64,
    pub chunks: Vec<DownloadChunk>,
    pub hedge_enabled: bool,
}

impl ChunkPlanner {
    pub fn new(total_bytes: u64, target_streams: usize, hedge_enabled: bool) -> Self {
        if total_bytes == 0 {
            return Self {
                total_bytes: 0,
                chunk_size: 0,
                chunks: Vec::new(),
                hedge_enabled,
            };
        }
        let min_chunk = 256 * 1024_u64;
        let max_chunk = 4 * 1024 * 1024_u64;
        let target_parts = (target_streams.max(1) * 4) as u64;
        let chunk_size = (total_bytes / target_parts).clamp(min_chunk, max_chunk);
        let mut chunks = Vec::new();
        let mut start = 0_u64;
        let mut index = 0_usize;
        while start < total_bytes {
            let end = (start + chunk_size - 1).min(total_bytes - 1);
            chunks.push(DownloadChunk {
                index,
                start,
                end,
                downloaded: 0,
                status: ChunkStatus::Pending,
                adapter_id: None,
                hedged: false,
            });
            start = end + 1;
            index += 1;
        }
        Self {
            total_bytes,
            chunk_size,
            chunks,
            hedge_enabled,
        }
    }

    /// Assigns the next pending chunk to an adapter, or returns a slow tail chunk to race.
    pub fn claim_next(&mut self, adapter_id: &str) -> Option<DownloadChunk> {
        if let Some(chunk) = self
            .chunks
            .iter_mut()
            .find(|c| c.status == ChunkStatus::Pending)
        {
            chunk.status = ChunkStatus::InProgress;
            chunk.adapter_id = Some(adapter_id.to_string());
            return Some(chunk.clone());
        }
        if self.hedge_enabled {
            // Only race tail chunks when no pending chunks remain.
            if let Some(slow) = self
                .chunks
                .iter_mut()
                .filter(|c| c.status == ChunkStatus::InProgress && !c.hedged)
                .min_by_key(|c| c.downloaded)
            {
                slow.hedged = true;
                return Some(slow.clone());
            }
        }
        None
    }

    pub fn mark_completed(&mut self, index: usize, adapter_id: &str) -> bool {
        if let Some(chunk) = self.chunks.get_mut(index) {
            if chunk.status != ChunkStatus::Completed {
                chunk.status = ChunkStatus::Completed;
                chunk.downloaded = chunk.len();
                chunk.adapter_id = Some(adapter_id.to_string());
                return true;
            }
        }
        false
    }

    pub fn all_completed(&self) -> bool {
        self.chunks.iter().all(|c| c.status == ChunkStatus::Completed)
    }

    pub fn bytes_by_adapter(&self) -> HashMap<String, u64> {
        let mut out = HashMap::new();
        for c in &self.chunks {
            if let Some(ref id) = c.adapter_id {
                *out.entry(id.clone()).or_insert(0) += c.downloaded;
            }
        }
        out
    }
}

/// Auto-tunes parallel stream count based on observed throughput and disk backpressure.
pub fn tune_stream_count(
    current: usize,
    speed_bps: u64,
    prev_speed_bps: u64,
    disk_wait_ratio: f64,
    min_streams: usize,
    max_streams: usize,
) -> usize {
    let min_s = min_streams.max(1);
    let max_s = max_streams.max(min_s);
    if disk_wait_ratio > 0.35 {
        return current.saturating_sub(1).max(min_s);
    }
    if prev_speed_bps == 0 {
        return current.clamp(min_s, max_s);
    }
    if speed_bps > (prev_speed_bps as f64 * 1.12) as u64 {
        (current + 1).min(max_s)
    } else if speed_bps < (prev_speed_bps as f64 * 0.85) as u64 {
        current.saturating_sub(1).max(min_s)
    } else {
        current.clamp(min_s, max_s)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AllowancePeriod {
    Daily,
    Weekly,
    Monthly,
}

impl AllowancePeriod {
    pub fn as_str(&self) -> &'static str {
        match self {
            AllowancePeriod::Daily => "daily",
            AllowancePeriod::Weekly => "weekly",
            AllowancePeriod::Monthly => "monthly",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataAllowance {
    pub enabled: bool,
    pub period: AllowancePeriod,
    pub limit_bytes: u64,
    pub used_bytes: u64,
}

impl Default for DataAllowance {
    fn default() -> Self {
        Self {
            enabled: false,
            period: AllowancePeriod::Daily,
            limit_bytes: 5 * 1024 * 1024 * 1024, // 5 GB
            used_bytes: 0,
        }
    }
}

impl DataAllowance {
    pub fn can_transfer(&self, extra_bytes: u64) -> bool {
        !self.enabled || self.used_bytes.saturating_add(extra_bytes) <= self.limit_bytes
    }

    pub fn record(&mut self, bytes: u64) {
        self.used_bytes = self.used_bytes.saturating_add(bytes);
    }

    pub fn remaining(&self) -> u64 {
        self.limit_bytes.saturating_sub(self.used_bytes)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DayTimeSchedule {
    pub enabled: bool,
    /// Bitmask for weekdays: bit 0 = Mon .. bit 6 = Sun.
    pub days_mask: u8,
    pub start_minute: u16,
    pub end_minute: u16,
}

impl Default for DayTimeSchedule {
    fn default() -> Self {
        Self {
            enabled: false,
            days_mask: 0b0111_1111, // every day
            start_minute: 23 * 60,
            end_minute: 7 * 60,
        }
    }
}

impl DayTimeSchedule {
    pub fn allows(&self, weekday_0_mon: u8, minute_of_day: u16) -> bool {
        if !self.enabled {
            return true;
        }
        let bit = 1_u8 << (weekday_0_mon % 7);
        if (self.days_mask & bit) == 0 {
            return false;
        }
        let m = minute_of_day % 1440;
        if self.start_minute <= self.end_minute {
            m >= self.start_minute && m < self.end_minute
        } else {
            m >= self.start_minute || m < self.end_minute
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlowModeConfig {
    pub enabled: bool,
    pub limit_bytes_per_sec: u64,
}

impl Default for SlowModeConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            limit_bytes_per_sec: 512 * 1024, // 512 KB/s for calls & streaming
        }
    }
}

impl SlowModeConfig {
    pub fn effective_limit(&self, normal_limit: u64) -> u64 {
        if self.enabled {
            if normal_limit == 0 {
                self.limit_bytes_per_sec
            } else {
                normal_limit.min(self.limit_bytes_per_sec)
            }
        } else {
            normal_limit
        }
    }
}
