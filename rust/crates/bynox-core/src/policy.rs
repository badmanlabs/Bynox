use crate::types::TransferStatus;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScheduleWindow {
    pub enabled: bool,
    pub start_minute: u16, // 0..1439
    pub end_minute: u16,   // 0..1439 (supports wrap past midnight, e.g., 23:00 -> 06:00)
}

impl Default for ScheduleWindow {
    fn default() -> Self {
        Self {
            enabled: false,
            start_minute: 23 * 60,
            end_minute: 6 * 60,
        }
    }
}

impl ScheduleWindow {
    pub fn allows_minute(&self, minute_of_day: u16) -> bool {
        if !self.enabled {
            return true;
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
pub struct BoostModeConfig {
    /// Off by default: combines Wi-Fi and mobile data together when enabled.
    pub enabled: bool,
    pub mobile_data_limit_bytes: u64,
    pub mobile_data_used_bytes: u64,
}

impl Default for BoostModeConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            mobile_data_limit_bytes: 500 * 1024 * 1024, // 500 MB default cap
            mobile_data_used_bytes: 0,
        }
    }
}

impl BoostModeConfig {
    pub fn can_use_mobile_boost(&self) -> bool {
        self.enabled && self.mobile_data_used_bytes < self.mobile_data_limit_bytes
    }

    pub fn record_mobile_bytes(&mut self, bytes: u64) {
        self.mobile_data_used_bytes = self.mobile_data_used_bytes.saturating_add(bytes);
    }

    pub fn remaining_mobile_bytes(&self) -> u64 {
        self.mobile_data_limit_bytes
            .saturating_sub(self.mobile_data_used_bytes)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransferPolicy {
    pub wifi_only: bool,
    pub charging_only: bool,
    pub min_battery_pct: u8,
    pub min_free_storage_bytes: u64,
    pub max_concurrent_downloads: u8,
    pub global_speed_limit_bytes_per_sec: u64,
    pub schedule: ScheduleWindow,
    pub boost: BoostModeConfig,
}

impl Default for TransferPolicy {
    fn default() -> Self {
        Self {
            wifi_only: false,
            charging_only: false,
            min_battery_pct: 15,
            min_free_storage_bytes: 256 * 1024 * 1024,
            max_concurrent_downloads: 3,
            global_speed_limit_bytes_per_sec: 0,
            schedule: ScheduleWindow::default(),
            boost: BoostModeConfig::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeviceState {
    pub on_wifi: bool,
    pub on_cellular: bool,
    pub is_charging: bool,
    pub battery_pct: u8,
    pub free_storage_bytes: u64,
    pub minute_of_day: u16,
}

impl TransferPolicy {
    /// Returns `Ok(())` if downloads may run, or `Err(waiting_status)` describing why they are gated.
    pub fn evaluate_gate(&self, state: DeviceState, required_bytes: u64) -> Result<(), TransferStatus> {
        if !self.schedule.allows_minute(state.minute_of_day) {
            return Err(TransferStatus::WaitingSchedule);
        }
        let has_allowed_network = if self.wifi_only && !self.boost.can_use_mobile_boost() {
            state.on_wifi
        } else {
            state.on_wifi || state.on_cellular
        };
        if !has_allowed_network {
            return Err(TransferStatus::WaitingNetwork);
        }
        if self.charging_only && !state.is_charging {
            return Err(TransferStatus::WaitingPower);
        }
        if !state.is_charging && state.battery_pct < self.min_battery_pct {
            return Err(TransferStatus::WaitingPower);
        }
        let floor = self.min_free_storage_bytes.saturating_add(required_bytes);
        if state.free_storage_bytes < floor {
            return Err(TransferStatus::Failed);
        }
        Ok(())
    }
}
