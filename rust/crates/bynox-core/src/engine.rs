use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::error::{BynoxError, ErrorCode, Result};
use crate::filters::AdblockEngine;
use crate::http_dl::{download_http, DownloadOptions, DownloadReport, ParsedUrl, SpeedLimiter};
use crate::media::classify_media_url;
use crate::policy::{DeviceState, TransferPolicy};
use crate::rss::FeedSubscription;
use crate::storage::{export_backup_json, restore_tasks_from_backup_json, WeeklyStats};
use crate::torrent::MagnetLink;
use crate::types::{
    AudioFormat, DownloadTask, EngineSnapshot, FilterCategory, FilterPillCount, TransferId,
    TransferKind, TransferPriority, TransferStatus, UiPreferences,
};

struct ActiveRuntime {
    cancel: Arc<AtomicBool>,
    limiter: SpeedLimiter,
}

pub struct BynoxEngine {
    next_id: TransferId,
    tasks: Vec<DownloadTask>,
    runtimes: HashMap<TransferId, ActiveRuntime>,
    pub policy: TransferPolicy,
    pub ui: UiPreferences,
    pub adblock: AdblockEngine,
    pub feeds: Vec<FeedSubscription>,
    pub stats: WeeklyStats,
}

impl Default for BynoxEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl BynoxEngine {
    pub fn new() -> Self {
        Self {
            next_id: 1,
            tasks: Vec::new(),
            runtimes: HashMap::new(),
            policy: TransferPolicy::default(),
            ui: UiPreferences::default(),
            adblock: AdblockEngine::new(),
            feeds: Vec::new(),
            stats: WeeklyStats::default(),
        }
    }

    fn alloc_id(&mut self) -> TransferId {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    fn now_secs() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)
    }

    pub fn add_task(
        &mut self,
        url: impl Into<String>,
        output_path: impl Into<String>,
        title_override: Option<String>,
    ) -> Result<TransferId> {
        let url_s = url.into().trim().to_string();
        if url_s.is_empty() {
            return Err(BynoxError::invalid_url("URL cannot be empty"));
        }
        let lower = url_s.to_ascii_lowercase();
        let (kind, default_title) = if lower.starts_with("magnet:?") {
            let magnet = MagnetLink::parse(&url_s)?;
            (
                TransferKind::Magnet,
                magnet
                    .display_name
                    .unwrap_or_else(|| format!("Torrent {}", &magnet.info_hash[..8.min(magnet.info_hash.len())])),
            )
        } else if lower.ends_with(".torrent") {
            (TransferKind::Torrent, "Torrent download".to_string())
        } else if lower.contains(".m3u8") {
            (TransferKind::StreamHls, "HLS Stream".to_string())
        } else if lower.contains(".mpd") {
            (TransferKind::StreamDash, "DASH Stream".to_string())
        } else {
            let media = classify_media_url(&url_s);
            if media.platform != crate::media::MediaPlatform::GenericWeb {
                let title = match &media.media_id {
                    Some(id) => format!("{} ({id})", media.platform.as_str()),
                    None => format!("{} media", media.platform.as_str()),
                };
                (TransferKind::VideoMedia, title)
            } else {
                let parsed = ParsedUrl::parse(&url_s)?;
                (TransferKind::Http, parsed.suggested_filename())
            }
        };

        let id = self.alloc_id();
        let now = Self::now_secs();
        self.tasks.push(DownloadTask {
            id,
            title: title_override.unwrap_or(default_title),
            url: url_s,
            output_path: output_path.into(),
            kind,
            status: TransferStatus::Queued,
            priority: TransferPriority::Normal,
            total_bytes: None,
            downloaded_bytes: 0,
            speed_bytes_per_sec: 0,
            speed_limit_bytes_per_sec: self.policy.global_speed_limit_bytes_per_sec,
            max_connections: 4,
            supports_range: false,
            selected_files: Vec::new(),
            selected_audio_format: None,
            subtitle_paths: Vec::new(),
            last_error: None,
            created_unix_secs: now,
            updated_unix_secs: now,
        });
        Ok(id)
    }

    pub fn task(&self, id: TransferId) -> Option<&DownloadTask> {
        self.tasks.iter().find(|t| t.id == id)
    }

    pub fn tasks(&self) -> &[DownloadTask] {
        &self.tasks
    }

    pub fn toggle_pause_or_retry(&mut self, id: TransferId) -> Result<TransferStatus> {
        let task = self
            .tasks
            .iter_mut()
            .find(|t| t.id == id)
            .ok_or_else(|| BynoxError::not_found(format!("task {id} not found")))?;
        match task.status {
            TransferStatus::Downloading | TransferStatus::Resolving | TransferStatus::Queued => {
                if let Some(rt) = self.runtimes.get(&id) {
                    rt.cancel.store(true, Ordering::Relaxed);
                }
                task.status = TransferStatus::Paused;
                task.speed_bytes_per_sec = 0;
            }
            TransferStatus::Paused
            | TransferStatus::Failed
            | TransferStatus::WaitingNetwork
            | TransferStatus::WaitingPower
            | TransferStatus::WaitingSchedule => {
                task.status = TransferStatus::Queued;
                task.last_error = None;
            }
            TransferStatus::Completed => {}
        }
        task.updated_unix_secs = Self::now_secs();
        Ok(task.status)
    }

    /// Replaces an expired URL while keeping already-downloaded bytes intact.
    pub fn update_task_link(&mut self, id: TransferId, new_url: impl Into<String>) -> Result<()> {
        let new_url_s = new_url.into().trim().to_string();
        if !new_url_s.starts_with("magnet:?") {
            let _ = ParsedUrl::parse(&new_url_s)?;
        }
        let task = self
            .tasks
            .iter_mut()
            .find(|t| t.id == id)
            .ok_or_else(|| BynoxError::not_found(format!("task {id} not found")))?;
        task.url = new_url_s;
        task.last_error = None;
        if task.status == TransferStatus::Failed {
            task.status = TransferStatus::Paused;
        }
        task.updated_unix_secs = Self::now_secs();
        Ok(())
    }

    /// Updates speed limit both on task metadata and on any live running limiter.
    pub fn update_speed_limit(&mut self, id: TransferId, limit_bytes_per_sec: u64) -> Result<()> {
        let task = self
            .tasks
            .iter_mut()
            .find(|t| t.id == id)
            .ok_or_else(|| BynoxError::not_found(format!("task {id} not found")))?;
        task.speed_limit_bytes_per_sec = limit_bytes_per_sec;
        task.updated_unix_secs = Self::now_secs();
        if let Some(rt) = self.runtimes.get(&id) {
            rt.limiter.set_limit(limit_bytes_per_sec);
        }
        Ok(())
    }

    pub fn set_audio_format(&mut self, id: TransferId, format: AudioFormat) -> Result<()> {
        let task = self
            .tasks
            .iter_mut()
            .find(|t| t.id == id)
            .ok_or_else(|| BynoxError::not_found(format!("task {id} not found")))?;
        task.selected_audio_format = Some(format);
        task.updated_unix_secs = Self::now_secs();
        Ok(())
    }

    pub fn attach_subtitle(&mut self, id: TransferId, subtitle_path: impl Into<String>) -> Result<()> {
        let task = self
            .tasks
            .iter_mut()
            .find(|t| t.id == id)
            .ok_or_else(|| BynoxError::not_found(format!("task {id} not found")))?;
        let path_s = subtitle_path.into();
        if !task.subtitle_paths.contains(&path_s) {
            task.subtitle_paths.push(path_s);
        }
        task.updated_unix_secs = Self::now_secs();
        Ok(())
    }

    pub fn run_http_task(
        &mut self,
        id: TransferId,
        device_state: Option<DeviceState>,
    ) -> Result<DownloadReport> {
        if let Some(state) = device_state {
            if let Err(wait_status) = self.policy.evaluate_gate(state, 0) {
                if let Some(task) = self.tasks.iter_mut().find(|t| t.id == id) {
                    task.status = wait_status;
                    task.updated_unix_secs = Self::now_secs();
                }
                return Err(BynoxError::new(
                    ErrorCode::PolicyBlocked,
                    format!("blocked by policy: {}", wait_status.as_str()),
                ));
            }
        }

        let (url, output_path, connections, limit, kind) = {
            let task = self
                .tasks
                .iter_mut()
                .find(|t| t.id == id)
                .ok_or_else(|| BynoxError::not_found(format!("task {id} not found")))?;
            task.status = TransferStatus::Downloading;
            task.last_error = None;
            task.updated_unix_secs = Self::now_secs();
            (
                task.url.clone(),
                task.output_path.clone(),
                task.max_connections,
                task.speed_limit_bytes_per_sec,
                task.kind,
            )
        };

        let cancel = Arc::new(AtomicBool::new(false));
        let limiter = SpeedLimiter::new(limit);
        self.runtimes.insert(
            id,
            ActiveRuntime {
                cancel: Arc::clone(&cancel),
                limiter: limiter.clone(),
            },
        );

        let opts = DownloadOptions {
            connections,
            speed_limit_bytes_per_sec: limit,
            resume: true,
            ..DownloadOptions::default()
        };
        let result = download_http(&url, Path::new(&output_path), &opts, limiter, cancel, None);
        self.runtimes.remove(&id);

        match result {
            Ok(report) => {
                if let Some(task) = self.tasks.iter_mut().find(|t| t.id == id) {
                    task.status = TransferStatus::Completed;
                    task.total_bytes = Some(report.total_bytes);
                    task.downloaded_bytes = report.total_bytes;
                    task.supports_range = report.segments_used > 1;
                    task.speed_bytes_per_sec = if report.elapsed_ms > 0 {
                        (report.downloaded_this_run * 1000) / (report.elapsed_ms as u64)
                    } else {
                        report.downloaded_this_run
                    };
                    task.updated_unix_secs = Self::now_secs();
                }
                self.stats.record_completion(0, kind, report.total_bytes);
                Ok(report)
            }
            Err(err) => {
                if let Some(task) = self.tasks.iter_mut().find(|t| t.id == id) {
                    task.status = if err.code == ErrorCode::Paused {
                        TransferStatus::Paused
                    } else {
                        TransferStatus::Failed
                    };
                    task.speed_bytes_per_sec = 0;
                    task.last_error = Some(err.to_string());
                    task.updated_unix_secs = Self::now_secs();
                }
                Err(err)
            }
        }
    }

    pub fn snapshot(&self) -> EngineSnapshot {
        let categories = [
            FilterCategory::All,
            FilterCategory::Active,
            FilterCategory::Queued,
            FilterCategory::Paused,
            FilterCategory::Completed,
            FilterCategory::Failed,
            FilterCategory::Torrents,
            FilterCategory::Videos,
            FilterCategory::Files,
        ];
        let filter_pills = categories
            .iter()
            .map(|cat| FilterPillCount {
                label: cat.label().to_string(),
                count: self.tasks.iter().filter(|t| cat.matches(t)).count(),
            })
            .collect();
        let total_speed_bytes_per_sec = self.tasks.iter().map(|t| t.speed_bytes_per_sec).sum();
        let active_count = self.tasks.iter().filter(|t| t.status.is_active()).count();
        let completed_count = self
            .tasks
            .iter()
            .filter(|t| t.status == TransferStatus::Completed)
            .count();
        EngineSnapshot {
            tasks: self.tasks.clone(),
            filter_pills,
            total_speed_bytes_per_sec,
            active_count,
            completed_count,
        }
    }

    pub fn export_backup(&self) -> String {
        export_backup_json(&self.tasks, &self.policy, &self.ui)
    }

    pub fn restore_backup(&mut self, json_str: &str) -> Result<usize> {
        let restored = restore_tasks_from_backup_json(json_str)?;
        let count = restored.len();
        let mut max_id = self.next_id.saturating_sub(1);
        for task in restored {
            if task.id > max_id {
                max_id = task.id;
            }
            if !self.tasks.iter().any(|existing| existing.id == task.id) {
                self.tasks.push(task);
            }
        }
        self.next_id = max_id + 1;
        Ok(count)
    }
}
