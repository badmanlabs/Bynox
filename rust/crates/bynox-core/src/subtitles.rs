use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use crate::error::{BynoxError, Result};

const HASH_CHUNK_SIZE: u64 = 65_536;

/// Computes the standard OpenSubtitles 64-bit movie hash:
/// file size + sum of little-endian u64 words in the first 64 KB and last 64 KB.
pub fn compute_opensubtitles_hash(path: &Path) -> Result<(u64, String)> {
    let mut file = File::open(path)?;
    let file_size = file.metadata()?.len();
    if file_size < HASH_CHUNK_SIZE {
        return Err(BynoxError::invalid_input(
            "file must be at least 64 KB for OpenSubtitles fingerprint hash",
        ));
    }

    let mut hash = file_size;
    let mut buf = vec![0u8; HASH_CHUNK_SIZE as usize];

    file.read_exact(&mut buf)?;
    for chunk in buf.chunks_exact(8) {
        hash = hash.wrapping_add(u64::from_le_bytes(chunk.try_into().unwrap()));
    }

    file.seek(SeekFrom::End(-(HASH_CHUNK_SIZE as i64)))?;
    file.read_exact(&mut buf)?;
    for chunk in buf.chunks_exact(8) {
        hash = hash.wrapping_add(u64::from_le_bytes(chunk.try_into().unwrap()));
    }

    Ok((file_size, format!("{hash:016x}")))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubtitleCue {
    pub index: usize,
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubtitleCandidate {
    pub provider: String,
    pub language: String,
    pub release_name: String,
    pub download_url: String,
    pub hash_matched: bool,
    pub download_count: u64,
}

impl SubtitleCandidate {
    pub fn match_score(&self, video_filename: &str, preferred_langs: &[String]) -> i32 {
        let mut score = 0_i32;
        if self.hash_matched {
            score += 1000;
        }
        if let Some(pos) = preferred_langs
            .iter()
            .position(|l| l.eq_ignore_ascii_case(&self.language))
        {
            score += (200 - (pos as i32 * 25)).max(25);
        }
        let v_lower = video_filename.to_ascii_lowercase();
        let r_lower = self.release_name.to_ascii_lowercase();
        for token in v_lower.split(['.', '-', '_', ' ']) {
            if token.len() >= 3 && r_lower.contains(token) {
                score += 10;
            }
        }
        score += (self.download_count.min(100_000) / 1000) as i32;
        score
    }
}

pub fn rank_subtitles<'a>(
    candidates: &'a mut [SubtitleCandidate],
    video_filename: &str,
    preferred_langs: &[String],
) -> &'a [SubtitleCandidate] {
    candidates.sort_by(|a, b| {
        b.match_score(video_filename, preferred_langs)
            .cmp(&a.match_score(video_filename, preferred_langs))
    });
    candidates
}

pub fn parse_srt(content: &str) -> Vec<SubtitleCue> {
    let normalized = content.replace("\r\n", "\n");
    let mut cues = Vec::new();
    for block in normalized.split("\n\n") {
        let lines: Vec<&str> = block.lines().map(|l| l.trim()).filter(|l| !l.is_empty()).collect();
        if lines.len() < 2 {
            continue;
        }
        let (ts_line_idx, index) = if lines[0].contains("-->") {
            (0, cues.len() + 1)
        } else if lines.len() >= 3 && lines[1].contains("-->") {
            (1, lines[0].parse::<usize>().unwrap_or(cues.len() + 1))
        } else {
            continue;
        };
        let Some((start_s, end_s)) = lines[ts_line_idx].split_once("-->") else {
            continue;
        };
        let Some(start_ms) = parse_timestamp_ms(start_s.trim()) else {
            continue;
        };
        let Some(end_ms) = parse_timestamp_ms(end_s.trim().split_whitespace().next().unwrap_or("")) else {
            continue;
        };
        let text = lines[ts_line_idx + 1..].join("\n");
        cues.push(SubtitleCue {
            index,
            start_ms,
            end_ms,
            text,
        });
    }
    cues
}

fn parse_timestamp_ms(s: &str) -> Option<u64> {
    let clean = s.replace(',', ".");
    let (hms, ms_str) = clean.split_once('.')?;
    let parts: Vec<&str> = hms.split(':').collect();
    if parts.len() != 3 {
        return None;
    }
    let h = parts[0].parse::<u64>().ok()?;
    let m = parts[1].parse::<u64>().ok()?;
    let sec = parts[2].parse::<u64>().ok()?;
    let ms = ms_str.parse::<u64>().ok()?;
    Some((((h * 60) + m) * 60 + sec) * 1000 + ms)
}
