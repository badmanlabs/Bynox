use std::collections::BTreeMap;

use crate::error::{BynoxError, Result};
use crate::http_dl::percent_decode;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MagnetLink {
    pub info_hash: String,
    pub display_name: Option<String>,
    pub trackers: Vec<String>,
    pub web_seeds: Vec<String>,
    pub select_only: Vec<usize>,
    pub exact_length: Option<u64>,
}

impl MagnetLink {
    pub fn parse(raw: &str) -> Result<Self> {
        let trimmed = raw.trim();
        let query = trimmed
            .strip_prefix("magnet:?")
            .ok_or_else(|| BynoxError::invalid_url("magnet link must start with magnet:?"))?;

        let mut info_hash = None;
        let mut display_name = None;
        let mut trackers = Vec::new();
        let mut web_seeds = Vec::new();
        let mut select_only = Vec::new();
        let mut exact_length = None;

        for pair in query.split('&') {
            if pair.is_empty() {
                continue;
            }
            let (key, val) = match pair.split_once('=') {
                Some((k, v)) => (k, percent_decode(v)),
                None => continue,
            };
            match key {
                "xt" => {
                    let lower = val.to_ascii_lowercase();
                    if let Some(h) = lower.strip_prefix("urn:btih:") {
                        info_hash = Some(h.to_string());
                    } else if let Some(h) = lower.strip_prefix("urn:btmh:1220") {
                        info_hash = Some(h.to_string());
                    }
                }
                "dn" => {
                    if !val.is_empty() {
                        display_name = Some(val.replace('+', " "));
                    }
                }
                "tr" => {
                    if !val.is_empty() && !trackers.contains(&val) {
                        trackers.push(val);
                    }
                }
                "ws" | "as" => {
                    if !val.is_empty() && !web_seeds.contains(&val) {
                        web_seeds.push(val);
                    }
                }
                "xl" => {
                    exact_length = val.parse::<u64>().ok();
                }
                "so" => {
                    for part in val.split(',') {
                        if let Some((a, b)) = part.split_once('-') {
                            if let (Ok(start), Ok(end)) = (a.parse::<usize>(), b.parse::<usize>()) {
                                for idx in start..=end {
                                    if !select_only.contains(&idx) {
                                        select_only.push(idx);
                                    }
                                }
                            }
                        } else if let Ok(idx) = part.parse::<usize>() {
                            if !select_only.contains(&idx) {
                                select_only.push(idx);
                            }
                        }
                    }
                }
                _ => {}
            }
        }

        let info_hash = info_hash
            .ok_or_else(|| BynoxError::parse("magnet link missing xt=urn:btih: info hash"))?;
        if info_hash.len() != 40 && info_hash.len() != 32 && info_hash.len() != 64 {
            return Err(BynoxError::parse(format!(
                "unexpected info hash length: {}",
                info_hash.len()
            )));
        }
        select_only.sort_unstable();

        Ok(Self {
            info_hash,
            display_name,
            trackers,
            web_seeds,
            select_only,
            exact_length,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TorrentFileEntry {
    pub index: usize,
    pub path: String,
    pub length: u64,
    pub selected: bool,
    pub priority_order: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TorrentMetadata {
    pub name: String,
    pub piece_length: u64,
    pub piece_count: usize,
    pub total_size: u64,
    pub is_private: bool,
    pub announce: Option<String>,
    pub announce_list: Vec<String>,
    pub web_seeds: Vec<String>,
    pub files: Vec<TorrentFileEntry>,
}

impl TorrentMetadata {
    pub fn from_bencode(bytes: &[u8]) -> Result<Self> {
        let root = decode_bencode(bytes)?;
        let dict = match root {
            BencodeValue::Dict(d) => d,
            _ => return Err(BynoxError::parse("torrent root must be a bencode dictionary")),
        };

        let announce = dict_string(&dict, b"announce");
        let mut announce_list = Vec::new();
        if let Some(a) = &announce {
            announce_list.push(a.clone());
        }
        if let Some(BencodeValue::List(tiers)) = dict.get(b"announce-list".as_slice()) {
            for tier in tiers {
                if let BencodeValue::List(urls) = tier {
                    for u in urls {
                        if let BencodeValue::Bytes(b) = u {
                            let s = String::from_utf8_lossy(b).to_string();
                            if !announce_list.contains(&s) {
                                announce_list.push(s);
                            }
                        }
                    }
                }
            }
        }

        let mut web_seeds = Vec::new();
        match dict.get(b"url-list".as_slice()) {
            Some(BencodeValue::Bytes(b)) => web_seeds.push(String::from_utf8_lossy(b).to_string()),
            Some(BencodeValue::List(list)) => {
                for item in list {
                    if let BencodeValue::Bytes(b) = item {
                        web_seeds.push(String::from_utf8_lossy(b).to_string());
                    }
                }
            }
            _ => {}
        }

        let info = match dict.get(b"info".as_slice()) {
            Some(BencodeValue::Dict(d)) => d,
            _ => return Err(BynoxError::parse("torrent missing info dictionary")),
        };

        let name = dict_string(info, b"name.utf-8")
            .or_else(|| dict_string(info, b"name"))
            .unwrap_or_else(|| "unnamed".to_string());
        let piece_length = dict_int(info, b"piece length")
            .filter(|&v| v > 0)
            .ok_or_else(|| BynoxError::parse("torrent missing valid piece length"))?
            as u64;
        let pieces_len = match info.get(b"pieces".as_slice()) {
            Some(BencodeValue::Bytes(b)) => b.len(),
            _ => return Err(BynoxError::parse("torrent missing pieces hashes")),
        };
        if pieces_len % 20 != 0 {
            return Err(BynoxError::parse("torrent pieces length must be a multiple of 20"));
        }
        let piece_count = pieces_len / 20;
        let is_private = dict_int(info, b"private").unwrap_or(0) == 1;

        let mut files = Vec::new();
        let mut total_size = 0_u64;
        if let Some(BencodeValue::List(list)) = info.get(b"files".as_slice()) {
            for (index, item) in list.iter().enumerate() {
                if let BencodeValue::Dict(fd) = item {
                    let length = dict_int(fd, b"length").unwrap_or(0).max(0) as u64;
                    let path_parts = fd
                        .get(b"path.utf-8".as_slice())
                        .or_else(|| fd.get(b"path".as_slice()));
                    let path = match path_parts {
                        Some(BencodeValue::List(parts)) => parts
                            .iter()
                            .filter_map(|p| match p {
                                BencodeValue::Bytes(b) => Some(String::from_utf8_lossy(b).to_string()),
                                _ => None,
                            })
                            .collect::<Vec<_>>()
                            .join("/"),
                        _ => format!("file_{index}"),
                    };
                    total_size += length;
                    files.push(TorrentFileEntry {
                        index,
                        path,
                        length,
                        selected: true,
                        priority_order: index,
                    });
                }
            }
        } else {
            let length = dict_int(info, b"length").unwrap_or(0).max(0) as u64;
            total_size = length;
            files.push(TorrentFileEntry {
                index: 0,
                path: name.clone(),
                length,
                selected: true,
                priority_order: 0,
            });
        }

        Ok(Self {
            name,
            piece_length,
            piece_count,
            total_size,
            is_private,
            announce,
            announce_list,
            web_seeds,
            files,
        })
    }

    pub fn set_file_priority_order(&mut self, ordered_indices: &[usize]) {
        for f in &mut self.files {
            f.selected = false;
            f.priority_order = usize::MAX;
        }
        for (rank, &idx) in ordered_indices.iter().enumerate() {
            if let Some(file) = self.files.iter_mut().find(|f| f.index == idx) {
                file.selected = true;
                file.priority_order = rank;
            }
        }
    }

    /// Computes sequential piece range for streaming a file while downloading.
    pub fn stream_piece_range(&self, file_index: usize) -> Option<(usize, usize)> {
        let mut offset = 0_u64;
        for f in &self.files {
            if f.index == file_index {
                if f.length == 0 {
                    return Some((0, 0));
                }
                let first = (offset / self.piece_length) as usize;
                let last = ((offset + f.length - 1) / self.piece_length) as usize;
                return Some((first, last.min(self.piece_count.saturating_sub(1))));
            }
            offset += f.length;
        }
        None
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TorrentLimits {
    pub max_peers: usize,
    pub max_upload_bytes_per_sec: u64,
    pub max_download_bytes_per_sec: u64,
    pub enable_dht: bool,
    pub enable_web_seeds: bool,
    pub peer_blocklist: Vec<String>,
}

impl Default for TorrentLimits {
    fn default() -> Self {
        Self {
            max_peers: 80,
            max_upload_bytes_per_sec: 0,
            max_download_bytes_per_sec: 0,
            enable_dht: true,
            enable_web_seeds: true,
            peer_blocklist: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BencodeValue {
    Int(i64),
    Bytes(Vec<u8>),
    List(Vec<BencodeValue>),
    Dict(BTreeMap<Vec<u8>, BencodeValue>),
}

pub fn decode_bencode(data: &[u8]) -> Result<BencodeValue> {
    let mut pos = 0_usize;
    let val = parse_bencode(data, &mut pos)?;
    Ok(val)
}

fn parse_bencode(data: &[u8], pos: &mut usize) -> Result<BencodeValue> {
    let b = *data
        .get(*pos)
        .ok_or_else(|| BynoxError::parse("unexpected EOF in bencode"))?;
    match b {
        b'i' => {
            *pos += 1;
            let end = data[*pos..]
                .iter()
                .position(|&c| c == b'e')
                .ok_or_else(|| BynoxError::parse("unterminated bencode integer"))?;
            let s = std::str::from_utf8(&data[*pos..*pos + end])
                .map_err(|_| BynoxError::parse("invalid utf8 in bencode integer"))?;
            let v = s
                .parse::<i64>()
                .map_err(|_| BynoxError::parse(format!("invalid bencode integer: {s}")))?;
            *pos += end + 1;
            Ok(BencodeValue::Int(v))
        }
        b'l' => {
            *pos += 1;
            let mut list = Vec::new();
            while *pos < data.len() && data[*pos] != b'e' {
                list.push(parse_bencode(data, pos)?);
            }
            if *pos >= data.len() {
                return Err(BynoxError::parse("unterminated bencode list"));
            }
            *pos += 1;
            Ok(BencodeValue::List(list))
        }
        b'd' => {
            *pos += 1;
            let mut dict = BTreeMap::new();
            while *pos < data.len() && data[*pos] != b'e' {
                let key = match parse_bencode(data, pos)? {
                    BencodeValue::Bytes(k) => k,
                    _ => return Err(BynoxError::parse("bencode dictionary key must be bytes")),
                };
                let val = parse_bencode(data, pos)?;
                dict.insert(key, val);
            }
            if *pos >= data.len() {
                return Err(BynoxError::parse("unterminated bencode dict"));
            }
            *pos += 1;
            Ok(BencodeValue::Dict(dict))
        }
        b'0'..=b'9' => {
            let colon = data[*pos..]
                .iter()
                .position(|&c| c == b':')
                .ok_or_else(|| BynoxError::parse("missing colon in bencode byte string"))?;
            let len_str = std::str::from_utf8(&data[*pos..*pos + colon])
                .map_err(|_| BynoxError::parse("invalid length in bencode byte string"))?;
            let len = len_str
                .parse::<usize>()
                .map_err(|_| BynoxError::parse("invalid numeric length in bencode"))?;
            *pos += colon + 1;
            if *pos + len > data.len() {
                return Err(BynoxError::parse("bencode byte string exceeds input length"));
            }
            let bytes = data[*pos..*pos + len].to_vec();
            *pos += len;
            Ok(BencodeValue::Bytes(bytes))
        }
        other => Err(BynoxError::parse(format!(
            "unexpected bencode token: 0x{other:02x}"
        ))),
    }
}

fn dict_string(dict: &BTreeMap<Vec<u8>, BencodeValue>, key: &[u8]) -> Option<String> {
    match dict.get(key) {
        Some(BencodeValue::Bytes(b)) => Some(String::from_utf8_lossy(b).to_string()),
        _ => None,
    }
}

fn dict_int(dict: &BTreeMap<Vec<u8>, BencodeValue>, key: &[u8]) -> Option<i64> {
    match dict.get(key) {
        Some(BencodeValue::Int(i)) => Some(*i),
        _ => None,
    }
}
