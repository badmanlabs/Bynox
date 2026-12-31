pub type TransferId = u64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransferKind {
    Http,
    Torrent,
    Magnet,
    StreamHls,
    StreamDash,
    VideoMedia,
    PhotoPost,
    Debrid,
}

impl TransferKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            TransferKind::Http => "http",
            TransferKind::Torrent => "torrent",
            TransferKind::Magnet => "magnet",
            TransferKind::StreamHls => "stream_hls",
            TransferKind::StreamDash => "stream_dash",
            TransferKind::VideoMedia => "video_media",
            TransferKind::PhotoPost => "photo_post",
            TransferKind::Debrid => "debrid",
        }
    }

    pub fn from_str_lossy(value: &str) -> Self {
        match value.to_ascii_lowercase().as_str() {
            "torrent" => TransferKind::Torrent,
            "magnet" => TransferKind::Magnet,
            "stream_hls" | "hls" => TransferKind::StreamHls,
            "stream_dash" | "dash" => TransferKind::StreamDash,
            "video_media" | "video" => TransferKind::VideoMedia,
            "photo_post" | "photo" => TransferKind::PhotoPost,
            "debrid" => TransferKind::Debrid,
            _ => TransferKind::Http,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransferStatus {
    Queued,
    Resolving,
    Downloading,
    Paused,
    Completed,
    Failed,
    WaitingNetwork,
    WaitingPower,
    WaitingSchedule,
}

impl TransferStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            TransferStatus::Queued => "queued",
            TransferStatus::Resolving => "resolving",
            TransferStatus::Downloading => "downloading",
            TransferStatus::Paused => "paused",
            TransferStatus::Completed => "completed",
            TransferStatus::Failed => "failed",
            TransferStatus::WaitingNetwork => "waiting_network",
            TransferStatus::WaitingPower => "waiting_power",
            TransferStatus::WaitingSchedule => "waiting_schedule",
        }
    }

    pub fn is_active(&self) -> bool {
        matches!(self, TransferStatus::Resolving | TransferStatus::Downloading)
    }

    pub fn from_str_lossy(value: &str) -> Self {
        match value.to_ascii_lowercase().as_str() {
            "resolving" => TransferStatus::Resolving,
            "downloading" => TransferStatus::Downloading,
            "paused" => TransferStatus::Paused,
            "completed" => TransferStatus::Completed,
            "failed" => TransferStatus::Failed,
            "waiting_network" => TransferStatus::WaitingNetwork,
            "waiting_power" => TransferStatus::WaitingPower,
            "waiting_schedule" => TransferStatus::WaitingSchedule,
            _ => TransferStatus::Queued,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransferPriority {
    Low = 0,
    Normal = 1,
    High = 2,
}

impl TransferPriority {
    pub fn as_str(&self) -> &'static str {
        match self {
            TransferPriority::Low => "low",
            TransferPriority::Normal => "normal",
            TransferPriority::High => "high",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioFormat {
    Mp3,
    M4a,
    Opus,
}

impl AudioFormat {
    pub fn as_str(&self) -> &'static str {
        match self {
            AudioFormat::Mp3 => "mp3",
            AudioFormat::M4a => "m4a",
            AudioFormat::Opus => "opus",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadTask {
    pub id: TransferId,
    pub title: String,
    pub url: String,
    pub output_path: String,
    pub kind: TransferKind,
    pub status: TransferStatus,
    pub priority: TransferPriority,
    pub total_bytes: Option<u64>,
    pub downloaded_bytes: u64,
    pub speed_bytes_per_sec: u64,
    pub speed_limit_bytes_per_sec: u64,
    pub max_connections: u8,
    pub supports_range: bool,
    pub selected_files: Vec<usize>,
    pub selected_audio_format: Option<AudioFormat>,
    pub subtitle_paths: Vec<String>,
    pub last_error: Option<String>,
    pub created_unix_secs: u64,
    pub updated_unix_secs: u64,
}

impl DownloadTask {
    pub fn progress_ratio(&self) -> f64 {
        match self.total_bytes {
            Some(total) if total > 0 => (self.downloaded_bytes as f64 / total as f64).min(1.0),
            _ if self.status == TransferStatus::Completed => 1.0,
            _ => 0.0,
        }
    }

    pub fn eta_seconds(&self) -> Option<u64> {
        let total = self.total_bytes?;
        if self.downloaded_bytes >= total {
            return Some(0);
        }
        if self.speed_bytes_per_sec == 0 {
            return None;
        }
        Some((total - self.downloaded_bytes) / self.speed_bytes_per_sec)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilterCategory {
    All,
    Active,
    Queued,
    Paused,
    Completed,
    Failed,
    Torrents,
    Videos,
    Files,
}

impl FilterCategory {
    pub fn label(&self) -> &'static str {
        match self {
            FilterCategory::All => "All",
            FilterCategory::Active => "Active",
            FilterCategory::Queued => "Queued",
            FilterCategory::Paused => "Paused",
            FilterCategory::Completed => "Done",
            FilterCategory::Failed => "Failed",
            FilterCategory::Torrents => "Torrents",
            FilterCategory::Videos => "Videos",
            FilterCategory::Files => "Files",
        }
    }

    pub fn matches(&self, task: &DownloadTask) -> bool {
        match self {
            FilterCategory::All => true,
            FilterCategory::Active => task.status.is_active(),
            FilterCategory::Queued => matches!(
                task.status,
                TransferStatus::Queued
                    | TransferStatus::WaitingNetwork
                    | TransferStatus::WaitingPower
                    | TransferStatus::WaitingSchedule
            ),
            FilterCategory::Paused => task.status == TransferStatus::Paused,
            FilterCategory::Completed => task.status == TransferStatus::Completed,
            FilterCategory::Failed => task.status == TransferStatus::Failed,
            FilterCategory::Torrents => {
                matches!(task.kind, TransferKind::Torrent | TransferKind::Magnet)
            }
            FilterCategory::Videos => matches!(
                task.kind,
                TransferKind::VideoMedia
                    | TransferKind::StreamHls
                    | TransferKind::StreamDash
                    | TransferKind::PhotoPost
            ),
            FilterCategory::Files => matches!(task.kind, TransferKind::Http | TransferKind::Debrid),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilterPillCount {
    pub label: String,
    pub count: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeMode {
    Oled,
    Dim,
    Light,
}

impl ThemeMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            ThemeMode::Oled => "oled",
            ThemeMode::Dim => "dim",
            ThemeMode::Light => "light",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FontStyle {
    System,
    Rounded,
    Mono,
}

impl FontStyle {
    pub fn as_str(&self) -> &'static str {
        match self {
            FontStyle::System => "system",
            FontStyle::Rounded => "rounded",
            FontStyle::Mono => "mono",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UiPreferences {
    pub theme: ThemeMode,
    pub accent_hex: String,
    pub font_style: FontStyle,
    pub hide_private_tab_previews: bool,
    pub send_global_privacy_control: bool,
}

impl Default for UiPreferences {
    fn default() -> Self {
        Self {
            theme: ThemeMode::Oled,
            accent_hex: "#4C8DFF".to_string(),
            font_style: FontStyle::System,
            hide_private_tab_previews: true,
            send_global_privacy_control: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineSnapshot {
    pub tasks: Vec<DownloadTask>,
    pub filter_pills: Vec<FilterPillCount>,
    pub total_speed_bytes_per_sec: u64,
    pub active_count: usize,
    pub completed_count: usize,
}
