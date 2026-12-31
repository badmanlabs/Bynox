use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use crate::error::{BynoxError, ErrorCode, Result};

const DEFAULT_USER_AGENT: &str = "Bynox/0.1 (Rust HTTP Engine)";
const MAX_REDIRECTS: usize = 8;
const IO_CHUNK_BYTES: usize = 32 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedUrl {
    pub scheme: String,
    pub host: String,
    pub port: u16,
    pub path_and_query: String,
}

impl ParsedUrl {
    pub fn parse(raw: &str) -> Result<Self> {
        let trimmed = raw.trim();
        let (scheme, rest) = trimmed
            .split_once("://")
            .ok_or_else(|| BynoxError::invalid_url("missing URL scheme (expected http:// or https://)"))?;
        let scheme = scheme.to_ascii_lowercase();
        let default_port = match scheme.as_str() {
            "http" => 80,
            "https" => 443,
            other => {
                return Err(BynoxError::invalid_url(format!(
                    "unsupported URL scheme: {other}"
                )));
            }
        };

        let (authority, path_part) = match rest.find('/') {
            Some(idx) => (&rest[..idx], &rest[idx..]),
            None => match rest.find('?') {
                Some(qidx) => (&rest[..qidx], &rest[qidx..]),
                None => (rest, "/"),
            },
        };
        if authority.is_empty() {
            return Err(BynoxError::invalid_url("missing host in URL"));
        }

        // Strip fragment if present
        let path_no_frag = path_part.split('#').next().unwrap_or("/");
        let path_and_query = if path_no_frag.starts_with('/') {
            path_no_frag.to_string()
        } else {
            format!("/{path_no_frag}")
        };

        // Support IPv6 literals like [::1]:8080
        let (host, port) = if authority.starts_with('[') {
            let end = authority
                .find(']')
                .ok_or_else(|| BynoxError::invalid_url("unclosed IPv6 host bracket"))?;
            let host = authority[1..end].to_string();
            let tail = &authority[end + 1..];
            let port = if let Some(port_str) = tail.strip_prefix(':') {
                port_str
                    .parse::<u16>()
                    .map_err(|_| BynoxError::invalid_url("invalid port number"))?
            } else {
                default_port
            };
            (host, port)
        } else if let Some((h, p)) = authority.rsplit_once(':') {
            let port = p
                .parse::<u16>()
                .map_err(|_| BynoxError::invalid_url("invalid port number"))?;
            (h.to_string(), port)
        } else {
            (authority.to_string(), default_port)
        };

        if host.is_empty() {
            return Err(BynoxError::invalid_url("empty host in URL"));
        }

        Ok(Self {
            scheme,
            host,
            port,
            path_and_query,
        })
    }

    pub fn host_header(&self) -> String {
        let is_default = (self.scheme == "http" && self.port == 80)
            || (self.scheme == "https" && self.port == 443);
        let formatted_host = if self.host.contains(':') {
            format!("[{}]", self.host)
        } else {
            self.host.clone()
        };
        if is_default {
            formatted_host
        } else {
            format!("{formatted_host}:{}", self.port)
        }
    }

    pub fn socket_addr(&self) -> String {
        if self.host.contains(':') {
            format!("[{}]:{}", self.host, self.port)
        } else {
            format!("{}:{}", self.host, self.port)
        }
    }

    pub fn resolve_redirect(&self, location: &str) -> Result<String> {
        let loc = location.trim();
        if loc.starts_with("http://") || loc.starts_with("https://") {
            return Ok(loc.to_string());
        }
        if loc.starts_with("//") {
            return Ok(format!("{}:{}", self.scheme, loc));
        }
        let base = format!("{}://{}", self.scheme, self.host_header());
        if loc.starts_with('/') {
            return Ok(format!("{base}{loc}"));
        }
        let base_path = self.path_and_query.split('?').next().unwrap_or("/");
        let dir = match base_path.rfind('/') {
            Some(idx) => &base_path[..=idx],
            None => "/",
        };
        Ok(format!("{base}{dir}{loc}"))
    }

    pub fn suggested_filename(&self) -> String {
        let path_only = self.path_and_query.split('?').next().unwrap_or("/");
        let candidate = path_only.rsplit('/').next().unwrap_or("");
        let decoded = percent_decode(candidate);
        let cleaned = sanitize_filename(&decoded);
        if cleaned.is_empty() {
            "download.bin".to_string()
        } else {
            cleaned
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProbeInfo {
    pub final_url: String,
    pub status: u16,
    pub content_length: Option<u64>,
    pub accepts_ranges: bool,
    pub content_type: Option<String>,
    pub filename: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SegmentState {
    pub start: u64,
    pub end: u64, // inclusive
    pub done: u64,
}

impl SegmentState {
    pub fn len(&self) -> u64 {
        self.end - self.start + 1
    }

    pub fn is_complete(&self) -> bool {
        self.done >= self.len()
    }

    pub fn next_offset(&self) -> u64 {
        self.start + self.done
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartSidecar {
    pub url: String,
    pub total_bytes: Option<u64>,
    pub accepts_ranges: bool,
    pub segments: Vec<SegmentState>,
}

impl PartSidecar {
    pub fn sidecar_path(output_path: &Path) -> PathBuf {
        let mut s = output_path.as_os_str().to_os_string();
        s.push(".bynox.part");
        PathBuf::from(s)
    }

    pub fn total_downloaded(&self) -> u64 {
        self.segments.iter().map(|s| s.done).sum()
    }

    pub fn is_complete(&self) -> bool {
        match self.total_bytes {
            Some(total) => self.total_downloaded() >= total,
            None => false,
        }
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        let mut out = String::new();
        out.push_str(&format!("url={}\n", self.url));
        out.push_str(&format!(
            "total={}\n",
            self.total_bytes
                .map(|v| v.to_string())
                .unwrap_or_else(|| "none".to_string())
        ));
        out.push_str(&format!("ranges={}\n", self.accepts_ranges));
        for seg in &self.segments {
            out.push_str(&format!("seg={},{},{}\n", seg.start, seg.end, seg.done));
        }
        let tmp = path.with_extension("part.tmp");
        fs::write(&tmp, out)?;
        fs::rename(&tmp, path)?;
        Ok(())
    }

    pub fn load(path: &Path) -> Result<Self> {
        let text = fs::read_to_string(path)?;
        let mut url = String::new();
        let mut total_bytes = None;
        let mut accepts_ranges = false;
        let mut segments = Vec::new();
        for line in text.lines() {
            if let Some(v) = line.strip_prefix("url=") {
                url = v.to_string();
            } else if let Some(v) = line.strip_prefix("total=") {
                total_bytes = if v == "none" { None } else { v.parse::<u64>().ok() };
            } else if let Some(v) = line.strip_prefix("ranges=") {
                accepts_ranges = v == "true";
            } else if let Some(v) = line.strip_prefix("seg=") {
                let parts: Vec<&str> = v.split(',').collect();
                if parts.len() == 3 {
                    let start = parts[0]
                        .parse::<u64>()
                        .map_err(|_| BynoxError::parse("invalid segment start"))?;
                    let end = parts[1]
                        .parse::<u64>()
                        .map_err(|_| BynoxError::parse("invalid segment end"))?;
                    let done = parts[2]
                        .parse::<u64>()
                        .map_err(|_| BynoxError::parse("invalid segment done"))?;
                    segments.push(SegmentState { start, end, done });
                }
            }
        }
        if url.is_empty() {
            return Err(BynoxError::parse("missing url in .bynox.part sidecar"));
        }
        Ok(Self {
            url,
            total_bytes,
            accepts_ranges,
            segments,
        })
    }
}

/// Thread-safe token bucket allowing dynamic speed-limit changes mid-download.
#[derive(Clone)]
pub struct SpeedLimiter {
    bytes_per_sec: Arc<AtomicU64>,
    state: Arc<Mutex<(Instant, f64)>>,
}

impl SpeedLimiter {
    pub fn new(bytes_per_sec: u64) -> Self {
        Self {
            bytes_per_sec: Arc::new(AtomicU64::new(bytes_per_sec)),
            state: Arc::new(Mutex::new((Instant::now(), 0.0))),
        }
    }

    pub fn set_limit(&self, bytes_per_sec: u64) {
        self.bytes_per_sec.store(bytes_per_sec, Ordering::Relaxed);
    }

    pub fn get_limit(&self) -> u64 {
        self.bytes_per_sec.load(Ordering::Relaxed)
    }

    pub fn acquire(&self, bytes: usize, cancel: &AtomicBool) -> bool {
        let rate = self.bytes_per_sec.load(Ordering::Relaxed);
        if rate == 0 || bytes == 0 {
            return !cancel.load(Ordering::Relaxed);
        }
        loop {
            if cancel.load(Ordering::Relaxed) {
                return false;
            }
            let wait_dur = {
                let mut guard = self.state.lock().unwrap();
                let now = Instant::now();
                let elapsed = now.duration_since(guard.0).as_secs_f64();
                let rate_f = rate as f64;
                // Cap burst at 0.5 seconds of data (minimum 32 KB) so throttling feels smooth.
                let max_burst = (rate_f * 0.5).max(IO_CHUNK_BYTES as f64);
                guard.1 = (guard.1 + elapsed * rate_f).min(max_burst);
                guard.0 = now;

                let need = bytes as f64;
                if guard.1 >= need {
                    guard.1 -= need;
                    return true;
                }
                let deficit = need - guard.1;
                Duration::from_secs_f64((deficit / rate_f).min(0.25))
            };
            thread::sleep(wait_dur);
        }
    }
}

#[derive(Debug, Clone)]
pub struct DownloadOptions {
    pub connections: u8,
    pub speed_limit_bytes_per_sec: u64,
    pub resume: bool,
    pub timeout: Duration,
}

impl Default for DownloadOptions {
    fn default() -> Self {
        Self {
            connections: 4,
            speed_limit_bytes_per_sec: 0,
            resume: true,
            timeout: Duration::from_secs(30),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadReport {
    pub final_url: String,
    pub output_path: PathBuf,
    pub total_bytes: u64,
    pub downloaded_this_run: u64,
    pub segments_used: usize,
    pub resumed: bool,
    pub elapsed_ms: u128,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShareHostHint {
    GoogleDriveWarning { file_id: Option<String> },
    GoogleDriveQuotaExceeded,
    MediaFirePage,
    DirectFile,
}

pub fn recognise_share_host(url: &str, body_preview: &str) -> ShareHostHint {
    let lower_url = url.to_ascii_lowercase();
    let lower_body = body_preview.to_ascii_lowercase();
    if lower_url.contains("drive.google.com") || lower_url.contains("docs.google.com") {
        if lower_body.contains("too many users have viewed or downloaded")
            || lower_body.contains("quota exceeded")
        {
            return ShareHostHint::GoogleDriveQuotaExceeded;
        }
        if lower_body.contains("virus scan") || lower_body.contains("uc-download-link") {
            let file_id = extract_query_param(url, "id");
            return ShareHostHint::GoogleDriveWarning { file_id };
        }
    }
    if lower_url.contains("mediafire.com/file/") {
        return ShareHostHint::MediaFirePage;
    }
    ShareHostHint::DirectFile
}

pub fn parse_content_disposition(header: &str) -> Option<String> {
    // Priority 1: RFC 5987 filename*=UTF-8''...
    for part in header.split(';') {
        let trimmed = part.trim();
        let lower = trimmed.to_ascii_lowercase();
        if let Some(rest) = lower.strip_prefix("filename*=") {
            let orig_rest = &trimmed[trimmed.len() - rest.len()..];
            let unquoted = orig_rest.trim().trim_matches('"');
            let encoded = match unquoted.split("''").nth(1) {
                Some(v) => v,
                None => unquoted,
            };
            let decoded = sanitize_filename(&percent_decode(encoded));
            if !decoded.is_empty() {
                return Some(decoded);
            }
        }
    }
    // Priority 2: filename="..."
    for part in header.split(';') {
        let trimmed = part.trim();
        let lower = trimmed.to_ascii_lowercase();
        if let Some(rest) = lower.strip_prefix("filename=") {
            let orig_rest = &trimmed[trimmed.len() - rest.len()..];
            let unquoted = orig_rest.trim().trim_matches('"');
            let decoded = sanitize_filename(&percent_decode(unquoted));
            if !decoded.is_empty() {
                return Some(decoded);
            }
        }
    }
    None
}

pub fn sanitize_filename(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let mut out = String::with_capacity(base.len());
    for ch in base.chars() {
        if ch.is_control() || matches!(ch, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
            out.push('_');
        } else {
            out.push(ch);
        }
    }
    out.trim().trim_matches('.').to_string()
}

pub fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(h), Some(l)) = (from_hex(bytes[i + 1]), from_hex(bytes[i + 2])) {
                out.push((h << 4) | l);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn from_hex(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn extract_query_param(url: &str, key: &str) -> Option<String> {
    let query = url.split_once('?')?.1.split('#').next()?;
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == key {
                return Some(percent_decode(v));
            }
        }
    }
    None
}

fn plan_segments(total_bytes: u64, connections: u8) -> Vec<SegmentState> {
    if total_bytes == 0 {
        return Vec::new();
    }
    let min_segment_size = 64 * 1024_u64;
    let max_parts = (total_bytes / min_segment_size).max(1) as usize;
    let parts = (connections.max(1) as usize).min(max_parts).min(16);
    let chunk = total_bytes / parts as u64;
    let mut segments = Vec::with_capacity(parts);
    let mut start = 0_u64;
    for idx in 0..parts {
        let end = if idx + 1 == parts {
            total_bytes - 1
        } else {
            start + chunk - 1
        };
        segments.push(SegmentState {
            start,
            end,
            done: 0,
        });
        start = end + 1;
    }
    segments
}

struct HttpResponseHead {
    status: u16,
    headers: HashMap<String, String>,
    reader: BufReader<TcpStream>,
}

fn open_http_request(
    url_str: &str,
    method: &str,
    extra_headers: &[(&str, String)],
    timeout: Duration,
) -> Result<(ParsedUrl, HttpResponseHead)> {
    let mut current = url_str.to_string();
    for _ in 0..=MAX_REDIRECTS {
        let parsed = ParsedUrl::parse(&current)?;
        if parsed.scheme == "https" {
            return Err(BynoxError::new(
                ErrorCode::TlsRequired,
                "HTTPS requires rustls/reqwest feature (enable Cargo.android.toml.example when crates.io is available)",
            ));
        }

        let stream = TcpStream::connect(parsed.socket_addr())
            .map_err(|e| BynoxError::network(format!("connect {}: {e}", parsed.socket_addr())))?;
        let _ = stream.set_read_timeout(Some(timeout));
        let _ = stream.set_write_timeout(Some(timeout));

        let mut req = format!(
            "{method} {} HTTP/1.1\r\nHost: {}\r\nUser-Agent: {DEFAULT_USER_AGENT}\r\nConnection: close\r\n",
            parsed.path_and_query,
            parsed.host_header()
        );
        for (k, v) in extra_headers {
            req.push_str(&format!("{k}: {v}\r\n"));
        }
        req.push_str("\r\n");

        let mut writer = stream.try_clone()?;
        writer.write_all(req.as_bytes())?;
        writer.flush()?;

        let mut reader = BufReader::new(stream);
        let mut status_line = String::new();
        reader.read_line(&mut status_line)?;
        if status_line.is_empty() {
            return Err(BynoxError::network("empty HTTP response"));
        }
        let status = status_line
            .split_whitespace()
            .nth(1)
            .and_then(|s| s.parse::<u16>().ok())
            .ok_or_else(|| BynoxError::parse(format!("invalid HTTP status line: {status_line}")))?;

        let mut headers = HashMap::new();
        loop {
            let mut line = String::new();
            let n = reader.read_line(&mut line)?;
            if n == 0 || line == "\r\n" || line == "\n" {
                break;
            }
            if let Some((k, v)) = line.split_once(':') {
                headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
            }
        }

        if matches!(status, 301 | 302 | 303 | 307 | 308) {
            if let Some(location) = headers.get("location") {
                current = parsed.resolve_redirect(location)?;
                continue;
            }
        }

        return Ok((
            parsed,
            HttpResponseHead {
                status,
                headers,
                reader,
            },
        ));
    }
    Err(BynoxError::new(
        ErrorCode::RedirectLimit,
        "exceeded maximum HTTP redirects",
    ))
}

/// Probes an HTTP URL using HEAD (falling back to ranged GET if HEAD fails with 405/403).
pub fn probe_http(url: &str, timeout: Duration) -> Result<ProbeInfo> {
    let (parsed, head) = match open_http_request(url, "HEAD", &[], timeout) {
        Ok((_, h)) if matches!(h.status, 405 | 403 | 501) => {
            open_http_request(url, "GET", &[("Range", "bytes=0-0".to_string())], timeout)?
        }
        Ok(ok) => ok,
        Err(e) => return Err(e),
    };

    if head.status >= 400 {
        return Err(BynoxError::new(
            ErrorCode::HttpStatus(head.status),
            format!("HTTP server returned {}", head.status),
        ));
    }

    let content_range_total = head
        .headers
        .get("content-range")
        .and_then(|v| v.rsplit('/').next())
        .and_then(|s| if s == "*" { None } else { s.parse::<u64>().ok() });

    let content_length = content_range_total.or_else(|| {
        head.headers
            .get("content-length")
            .and_then(|v| v.parse::<u64>().ok())
    });

    let accepts_ranges = head.status == 206
        || head
            .headers
            .get("accept-ranges")
            .map(|v| v.to_ascii_lowercase().contains("bytes"))
            .unwrap_or(false);

    let filename = head
        .headers
        .get("content-disposition")
        .and_then(|v| parse_content_disposition(v))
        .unwrap_or_else(|| parsed.suggested_filename());

    Ok(ProbeInfo {
        final_url: format!("{}://{}{}", parsed.scheme, parsed.host_header(), parsed.path_and_query),
        status: head.status,
        content_length,
        accepts_ranges,
        content_type: head.headers.get("content-type").cloned(),
        filename,
    })
}

/// Real multi-segment HTTP downloader with pause/resume sidecar and live speed limit.
pub fn download_http(
    url: &str,
    output_path: &Path,
    options: &DownloadOptions,
    limiter: SpeedLimiter,
    cancel: Arc<AtomicBool>,
    progress_cb: Option<Arc<dyn Fn(u64, Option<u64>) + Send + Sync>>,
) -> Result<DownloadReport> {
    let started = Instant::now();
    let probe = probe_http(url, options.timeout)?;
    let sidecar_path = PartSidecar::sidecar_path(output_path);

    if let Some(parent) = output_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }

    let mut resumed = false;
    let sidecar = if options.resume && sidecar_path.exists() && output_path.exists() {
        match PartSidecar::load(&sidecar_path) {
            Ok(mut sc) => {
                // Allow link swap/relink when total size matches!
                let size_matches = match (sc.total_bytes, probe.content_length) {
                    (Some(a), Some(b)) => a == b,
                    _ => sc.url == probe.final_url,
                };
                if size_matches && probe.accepts_ranges && !sc.segments.is_empty() {
                    sc.url = probe.final_url.clone();
                    resumed = true;
                    sc
                } else {
                    PartSidecar {
                        url: probe.final_url.clone(),
                        total_bytes: probe.content_length,
                        accepts_ranges: probe.accepts_ranges,
                        segments: probe
                            .content_length
                            .map(|n| plan_segments(n, if probe.accepts_ranges { options.connections } else { 1 }))
                            .unwrap_or_default(),
                    }
                }
            }
            Err(_) => PartSidecar {
                url: probe.final_url.clone(),
                total_bytes: probe.content_length,
                accepts_ranges: probe.accepts_ranges,
                segments: probe
                    .content_length
                    .map(|n| plan_segments(n, if probe.accepts_ranges { options.connections } else { 1 }))
                    .unwrap_or_default(),
            },
        }
    } else {
        PartSidecar {
            url: probe.final_url.clone(),
            total_bytes: probe.content_length,
            accepts_ranges: probe.accepts_ranges,
            segments: probe
                .content_length
                .map(|n| plan_segments(n, if probe.accepts_ranges { options.connections } else { 1 }))
                .unwrap_or_default(),
        }
    };

    // Single-stream fallback when size is unknown or Range is unsupported
    if sidecar.total_bytes.is_none() || !sidecar.accepts_ranges {
        let (_, mut head) = open_http_request(&probe.final_url, "GET", &[], options.timeout)?;
        if head.status >= 400 {
            return Err(BynoxError::new(
                ErrorCode::HttpStatus(head.status),
                format!("HTTP server returned {}", head.status),
            ));
        }
        let mut file = File::create(output_path)?;
        let mut buf = [0u8; IO_CHUNK_BYTES];
        let mut downloaded = 0_u64;
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err(BynoxError::new(ErrorCode::Paused, "download paused by caller"));
            }
            let n = head.reader.read(&mut buf)?;
            if n == 0 {
                break;
            }
            if !limiter.acquire(n, &cancel) {
                return Err(BynoxError::new(ErrorCode::Paused, "download paused by caller"));
            }
            file.write_all(&buf[..n])?;
            downloaded += n as u64;
            if let Some(cb) = &progress_cb {
                cb(downloaded, probe.content_length);
            }
        }
        file.flush()?;
        let _ = fs::remove_file(&sidecar_path);
        return Ok(DownloadReport {
            final_url: probe.final_url,
            output_path: output_path.to_path_buf(),
            total_bytes: downloaded,
            downloaded_this_run: downloaded,
            segments_used: 1,
            resumed: false,
            elapsed_ms: started.elapsed().as_millis(),
        });
    }

    let total_bytes = sidecar.total_bytes.unwrap();
    let initial_done = sidecar.total_downloaded();
    {
        let file = OpenOptions::new()
            .create(true)
            .write(true)
            .read(true)
            .truncate(!resumed)
            .open(output_path)?;
        file.set_len(total_bytes)?;
    }
    sidecar.save(&sidecar_path)?;

    let shared_sidecar = Arc::new(Mutex::new(sidecar.clone()));
    let total_done = Arc::new(AtomicU64::new(initial_done));
    let timeout = options.timeout;
    let final_url = probe.final_url.clone();
    let segments_used = sidecar.segments.len();

    let mut handles = Vec::new();
    for idx in 0..segments_used {
        let seg_snapshot = sidecar.segments[idx].clone();
        if seg_snapshot.is_complete() {
            continue;
        }
        let url_c = final_url.clone();
        let out_c = output_path.to_path_buf();
        let sidecar_path_c = sidecar_path.clone();
        let shared_c = Arc::clone(&shared_sidecar);
        let done_c = Arc::clone(&total_done);
        let limiter_c = limiter.clone();
        let cancel_c = Arc::clone(&cancel);
        let cb_c = progress_cb.clone();

        handles.push(thread::spawn(move || -> Result<()> {
            let start = seg_snapshot.next_offset();
            let end = seg_snapshot.end;
            let range_header = format!("bytes={start}-{end}");
            let (_, mut head) =
                open_http_request(&url_c, "GET", &[("Range", range_header)], timeout)?;
            if head.status != 206 {
                return Err(BynoxError::new(
                    ErrorCode::RangeNotSupported,
                    format!("expected 206 Partial Content, got {}", head.status),
                ));
            }
            let mut file = OpenOptions::new().write(true).open(&out_c)?;
            file.seek(SeekFrom::Start(start))?;

            let mut remaining = end - start + 1;
            let mut local_done = seg_snapshot.done;
            let mut buf = [0u8; IO_CHUNK_BYTES];
            let mut last_persist = Instant::now();

            while remaining > 0 {
                if cancel_c.load(Ordering::Relaxed) {
                    let mut sc = shared_c.lock().unwrap();
                    sc.segments[idx].done = local_done;
                    let _ = sc.save(&sidecar_path_c);
                    return Err(BynoxError::new(ErrorCode::Paused, "download paused by caller"));
                }
                let to_read = (remaining as usize).min(buf.len());
                let n = head.reader.read(&mut buf[..to_read])?;
                if n == 0 {
                    let mut sc = shared_c.lock().unwrap();
                    sc.segments[idx].done = local_done;
                    let _ = sc.save(&sidecar_path_c);
                    return Err(BynoxError::network("unexpected EOF in range segment"));
                }
                if !limiter_c.acquire(n, &cancel_c) {
                    let mut sc = shared_c.lock().unwrap();
                    sc.segments[idx].done = local_done;
                    let _ = sc.save(&sidecar_path_c);
                    return Err(BynoxError::new(ErrorCode::Paused, "download paused by caller"));
                }
                file.write_all(&buf[..n])?;
                local_done += n as u64;
                remaining -= n as u64;
                let global_done = done_c.fetch_add(n as u64, Ordering::Relaxed) + n as u64;
                if let Some(cb) = &cb_c {
                    cb(global_done, Some(total_bytes));
                }
                if last_persist.elapsed() >= Duration::from_millis(250) {
                    let mut sc = shared_c.lock().unwrap();
                    sc.segments[idx].done = local_done;
                    let _ = sc.save(&sidecar_path_c);
                    last_persist = Instant::now();
                }
            }
            file.flush()?;
            let mut sc = shared_c.lock().unwrap();
            sc.segments[idx].done = local_done;
            sc.save(&sidecar_path_c)?;
            Ok(())
        }));
    }

    let mut first_err = None;
    for handle in handles {
        match handle.join() {
            Ok(Ok(())) => {}
            Ok(Err(e)) => {
                cancel.store(true, Ordering::Relaxed);
                if first_err.is_none() {
                    first_err = Some(e);
                }
            }
            Err(_) => {
                cancel.store(true, Ordering::Relaxed);
                if first_err.is_none() {
                    first_err = Some(BynoxError::new(ErrorCode::Internal, "worker thread panicked"));
                }
            }
        }
    }

    if let Some(err) = first_err {
        return Err(err);
    }

    let final_done = total_done.load(Ordering::Relaxed);
    let _ = fs::remove_file(&sidecar_path);
    Ok(DownloadReport {
        final_url,
        output_path: output_path.to_path_buf(),
        total_bytes,
        downloaded_this_run: final_done.saturating_sub(initial_done),
        segments_used,
        resumed,
        elapsed_ms: started.elapsed().as_millis(),
    })
}
