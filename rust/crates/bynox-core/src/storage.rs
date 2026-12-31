use std::collections::BTreeMap;

use crate::error::{BynoxError, Result};
use crate::policy::TransferPolicy;
use crate::types::{DownloadTask, TransferKind, TransferPriority, TransferStatus, UiPreferences};

/// Minimal JSON escape helper for zero-dependency RFC 8259 output.
pub fn json_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 2);
    out.push('"');
    for ch in input.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Minimal JSON value tree for zero-dependency parsing of backup & JNI command payloads.
#[derive(Debug, Clone, PartialEq)]
pub enum JsonValue {
    Null,
    Bool(bool),
    Number(f64),
    String(String),
    Array(Vec<JsonValue>),
    Object(BTreeMap<String, JsonValue>),
}

impl JsonValue {
    pub fn as_str(&self) -> Option<&str> {
        match self {
            JsonValue::String(s) => Some(s.as_str()),
            _ => None,
        }
    }

    pub fn as_u64(&self) -> Option<u64> {
        match self {
            JsonValue::Number(n) if *n >= 0.0 => Some(*n as u64),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            JsonValue::Bool(b) => Some(*b),
            _ => None,
        }
    }

    pub fn get(&self, key: &str) -> Option<&JsonValue> {
        match self {
            JsonValue::Object(map) => map.get(key),
            _ => None,
        }
    }
}

pub fn parse_json(input: &str) -> Result<JsonValue> {
    let chars: Vec<char> = input.chars().collect();
    let mut pos = 0_usize;
    let val = parse_val(&chars, &mut pos)?;
    skip_ws(&chars, &mut pos);
    if pos != chars.len() {
        return Err(BynoxError::parse("trailing characters after JSON value"));
    }
    Ok(val)
}

fn skip_ws(chars: &[char], pos: &mut usize) {
    while *pos < chars.len() && chars[*pos].is_whitespace() {
        *pos += 1;
    }
}

fn parse_val(chars: &[char], pos: &mut usize) -> Result<JsonValue> {
    skip_ws(chars, pos);
    let ch = *chars
        .get(*pos)
        .ok_or_else(|| BynoxError::parse("unexpected end of JSON"))?;
    match ch {
        '{' => parse_obj(chars, pos),
        '[' => parse_arr(chars, pos),
        '"' => Ok(JsonValue::String(parse_str(chars, pos)?)),
        't' => expect_lit(chars, pos, "true", JsonValue::Bool(true)),
        'f' => expect_lit(chars, pos, "false", JsonValue::Bool(false)),
        'n' => expect_lit(chars, pos, "null", JsonValue::Null),
        '-' | '0'..='9' => parse_num(chars, pos),
        other => Err(BynoxError::parse(format!("unexpected JSON character: {other}"))),
    }
}

fn expect_lit(chars: &[char], pos: &mut usize, lit: &str, value: JsonValue) -> Result<JsonValue> {
    for expected in lit.chars() {
        if chars.get(*pos) != Some(&expected) {
            return Err(BynoxError::parse(format!("expected JSON literal '{lit}'")));
        }
        *pos += 1;
    }
    Ok(value)
}

fn parse_str(chars: &[char], pos: &mut usize) -> Result<String> {
    if chars.get(*pos) != Some(&'"') {
        return Err(BynoxError::parse("expected '\"'"));
    }
    *pos += 1;
    let mut out = String::new();
    while let Some(&ch) = chars.get(*pos) {
        *pos += 1;
        if ch == '"' {
            return Ok(out);
        }
        if ch == '\\' {
            let esc = *chars
                .get(*pos)
                .ok_or_else(|| BynoxError::parse("unterminated JSON escape"))?;
            *pos += 1;
            match esc {
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                '/' => out.push('/'),
                'b' => out.push('\u{0008}'),
                'f' => out.push('\u{000C}'),
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                'u' => {
                    let mut hex = String::new();
                    for _ in 0..4 {
                        hex.push(
                            *chars
                                .get(*pos)
                                .ok_or_else(|| BynoxError::parse("incomplete unicode escape"))?,
                        );
                        *pos += 1;
                    }
                    let code = u32::from_str_radix(&hex, 16)
                        .map_err(|_| BynoxError::parse("invalid unicode escape"))?;
                    if let Some(c) = char::from_u32(code) {
                        out.push(c);
                    }
                }
                _ => return Err(BynoxError::parse(format!("unknown JSON escape: \\{esc}"))),
            }
        } else {
            out.push(ch);
        }
    }
    Err(BynoxError::parse("unterminated JSON string"))
}

fn parse_num(chars: &[char], pos: &mut usize) -> Result<JsonValue> {
    let start = *pos;
    if chars.get(*pos) == Some(&'-') {
        *pos += 1;
    }
    while let Some(&ch) = chars.get(*pos) {
        if ch.is_ascii_digit() || matches!(ch, '.' | 'e' | 'E' | '+' | '-') {
            *pos += 1;
        } else {
            break;
        }
    }
    let s: String = chars[start..*pos].iter().collect();
    let n = s
        .parse::<f64>()
        .map_err(|_| BynoxError::parse(format!("invalid JSON number: {s}")))?;
    Ok(JsonValue::Number(n))
}

fn parse_arr(chars: &[char], pos: &mut usize) -> Result<JsonValue> {
    *pos += 1; // '['
    let mut items = Vec::new();
    skip_ws(chars, pos);
    if chars.get(*pos) == Some(&']') {
        *pos += 1;
        return Ok(JsonValue::Array(items));
    }
    loop {
        items.push(parse_val(chars, pos)?);
        skip_ws(chars, pos);
        match chars.get(*pos) {
            Some(&',') => *pos += 1,
            Some(&']') => {
                *pos += 1;
                return Ok(JsonValue::Array(items));
            }
            _ => return Err(BynoxError::parse("expected ',' or ']' in JSON array")),
        }
    }
}

fn parse_obj(chars: &[char], pos: &mut usize) -> Result<JsonValue> {
    *pos += 1; // '{'
    let mut map = BTreeMap::new();
    skip_ws(chars, pos);
    if chars.get(*pos) == Some(&'}') {
        *pos += 1;
        return Ok(JsonValue::Object(map));
    }
    loop {
        skip_ws(chars, pos);
        let key = parse_str(chars, pos)?;
        skip_ws(chars, pos);
        if chars.get(*pos) != Some(&':') {
            return Err(BynoxError::parse("expected ':' in JSON object"));
        }
        *pos += 1;
        let val = parse_val(chars, pos)?;
        map.insert(key, val);
        skip_ws(chars, pos);
        match chars.get(*pos) {
            Some(&',') => *pos += 1,
            Some(&'}') => {
                *pos += 1;
                return Ok(JsonValue::Object(map));
            }
            _ => return Err(BynoxError::parse("expected ',' or '}' in JSON object")),
        }
    }
}

pub fn task_to_json(task: &DownloadTask) -> String {
    let total = task
        .total_bytes
        .map(|v| v.to_string())
        .unwrap_or_else(|| "null".to_string());
    let err = task
        .last_error
        .as_deref()
        .map(json_escape)
        .unwrap_or_else(|| "null".to_string());
    format!(
        "{{\"id\":{},\"title\":{},\"url\":{},\"outputPath\":{},\"kind\":{},\"status\":{},\"priority\":{},\"totalBytes\":{total},\"downloadedBytes\":{},\"speedBytesPerSec\":{},\"speedLimitBytesPerSec\":{},\"maxConnections\":{},\"supportsRange\":{},\"lastError\":{err}}}",
        task.id,
        json_escape(&task.title),
        json_escape(&task.url),
        json_escape(&task.output_path),
        json_escape(task.kind.as_str()),
        json_escape(task.status.as_str()),
        json_escape(task.priority.as_str()),
        task.downloaded_bytes,
        task.speed_bytes_per_sec,
        task.speed_limit_bytes_per_sec,
        task.max_connections,
        task.supports_range,
    )
}

/// Serializes backup JSON containing settings and tasks while strictly excluding API keys/secrets.
pub fn export_backup_json(
    tasks: &[DownloadTask],
    policy: &TransferPolicy,
    prefs: &UiPreferences,
) -> String {
    let tasks_json = tasks
        .iter()
        .map(task_to_json)
        .collect::<Vec<_>>()
        .join(",");
    format!(
        "{{\"version\":1,\"secretsIncluded\":false,\"policy\":{{\"wifiOnly\":{},\"chargingOnly\":{},\"minBatteryPct\":{},\"maxConcurrentDownloads\":{},\"globalSpeedLimitBytesPerSec\":{},\"scheduleEnabled\":{},\"boostEnabled\":{},\"boostMobileLimitBytes\":{}}},\"ui\":{{\"theme\":{},\"accentHex\":{},\"fontStyle\":{},\"hidePrivateTabPreviews\":{},\"sendGlobalPrivacyControl\":{}}},\"tasks\":[{tasks_json}]}}",
        policy.wifi_only,
        policy.charging_only,
        policy.min_battery_pct,
        policy.max_concurrent_downloads,
        policy.global_speed_limit_bytes_per_sec,
        policy.schedule.enabled,
        policy.boost.enabled,
        policy.boost.mobile_data_limit_bytes,
        json_escape(prefs.theme.as_str()),
        json_escape(&prefs.accent_hex),
        json_escape(prefs.font_style.as_str()),
        prefs.hide_private_tab_previews,
        prefs.send_global_privacy_control,
    )
}

pub fn restore_tasks_from_backup_json(json_str: &str) -> Result<Vec<DownloadTask>> {
    let root = parse_json(json_str)?;
    let arr = match root.get("tasks") {
        Some(JsonValue::Array(items)) => items,
        _ => return Err(BynoxError::parse("backup JSON missing tasks array")),
    };
    let mut tasks = Vec::with_capacity(arr.len());
    for item in arr {
        let id = item.get("id").and_then(|v| v.as_u64()).unwrap_or(0);
        let title = item
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or("Untitled")
            .to_string();
        let url = item
            .get("url")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let output_path = item
            .get("outputPath")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let kind = item
            .get("kind")
            .and_then(|v| v.as_str())
            .map(TransferKind::from_str_lossy)
            .unwrap_or(TransferKind::Http);
        let status = item
            .get("status")
            .and_then(|v| v.as_str())
            .map(TransferStatus::from_str_lossy)
            .unwrap_or(TransferStatus::Paused);
        let total_bytes = item.get("totalBytes").and_then(|v| v.as_u64());
        let downloaded_bytes = item
            .get("downloadedBytes")
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        let speed_limit_bytes_per_sec = item
            .get("speedLimitBytesPerSec")
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        let max_connections = item
            .get("maxConnections")
            .and_then(|v| v.as_u64())
            .unwrap_or(4) as u8;
        let supports_range = item
            .get("supportsRange")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        tasks.push(DownloadTask {
            id,
            title,
            url,
            output_path,
            kind,
            status,
            priority: TransferPriority::Normal,
            total_bytes,
            downloaded_bytes,
            speed_bytes_per_sec: 0,
            speed_limit_bytes_per_sec,
            max_connections,
            supports_range,
            selected_files: Vec::new(),
            selected_audio_format: None,
            subtitle_paths: Vec::new(),
            last_error: None,
            created_unix_secs: 0,
            updated_unix_secs: 0,
        });
    }
    Ok(tasks)
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WeeklyStats {
    pub daily_bytes: [u64; 7],
    pub total_files_completed: u64,
    pub total_torrents_completed: u64,
    pub total_videos_completed: u64,
}

impl WeeklyStats {
    pub fn record_completion(&mut self, day_index: usize, kind: TransferKind, bytes: u64) {
        let day = day_index % 7;
        self.daily_bytes[day] = self.daily_bytes[day].saturating_add(bytes);
        match kind {
            TransferKind::Torrent | TransferKind::Magnet => self.total_torrents_completed += 1,
            TransferKind::VideoMedia
            | TransferKind::StreamHls
            | TransferKind::StreamDash
            | TransferKind::PhotoPost => self.total_videos_completed += 1,
            TransferKind::Http | TransferKind::Debrid => self.total_files_completed += 1,
        }
    }

    pub fn weekly_total_bytes(&self) -> u64 {
        self.daily_bytes.iter().copied().sum()
    }
}
