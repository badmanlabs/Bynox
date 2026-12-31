use crate::error::{BynoxError, Result};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NzbSegment {
    pub number: u32,
    pub bytes: u64,
    pub message_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NzbFile {
    pub subject: String,
    pub filename: String,
    pub groups: Vec<String>,
    pub segments: Vec<NzbSegment>,
    pub total_bytes: u64,
    pub selected: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NzbDocument {
    pub files: Vec<NzbFile>,
    pub total_bytes: u64,
    pub total_segments: usize,
}

/// Linear-time O(N) Usenet NZB XML parser (handles large multi-GB NZBs smoothly).
pub fn parse_nzb(xml: &str) -> Result<NzbDocument> {
    if !xml.contains("<nzb") {
        return Err(BynoxError::parse("NZB document missing <nzb root element"));
    }

    let mut files = Vec::new();
    let mut total_bytes = 0_u64;
    let mut total_segments = 0_usize;

    let bytes = xml.as_bytes();
    let mut cursor = 0_usize;

    while let Some(rel_start) = find_subslice(&bytes[cursor..], b"<file ") {
        let file_start = cursor + rel_start;
        let Some(rel_end) = find_subslice(&bytes[file_start..], b"</file>") else {
            break;
        };
        let file_end = file_start + rel_end;
        let file_slice = &xml[file_start..file_end];
        cursor = file_end + 7;

        let open_end = file_slice.find('>').unwrap_or(file_slice.len());
        let open_tag = &file_slice[..open_end];
        let subject = extract_attr(open_tag, "subject").unwrap_or_default();
        let filename = extract_filename_from_subject(&subject);

        let mut groups = Vec::new();
        let mut g_cur = open_end;
        while let Some(gs) = file_slice[g_cur..].find("<group>") {
            let start = g_cur + gs + 7;
            if let Some(ge) = file_slice[start..].find("</group>") {
                groups.push(file_slice[start..start + ge].trim().to_string());
                g_cur = start + ge + 8;
            } else {
                break;
            }
        }

        let mut segments = Vec::new();
        let mut file_bytes = 0_u64;
        let mut s_cur = open_end;
        while let Some(ss) = file_slice[s_cur..].find("<segment ") {
            let seg_start = s_cur + ss;
            let Some(seg_gt) = file_slice[seg_start..].find('>') else {
                break;
            };
            let seg_attrs = &file_slice[seg_start..seg_start + seg_gt];
            let content_start = seg_start + seg_gt + 1;
            let Some(seg_close) = file_slice[content_start..].find("</segment>") else {
                break;
            };
            let message_id = decode_xml_basic(file_slice[content_start..content_start + seg_close].trim());
            let seg_bytes = extract_attr(seg_attrs, "bytes")
                .and_then(|v| v.parse::<u64>().ok())
                .unwrap_or(0);
            let seg_num = extract_attr(seg_attrs, "number")
                .and_then(|v| v.parse::<u32>().ok())
                .unwrap_or(segments.len() as u32 + 1);
            file_bytes = file_bytes.saturating_add(seg_bytes);
            segments.push(NzbSegment {
                number: seg_num,
                bytes: seg_bytes,
                message_id,
            });
            s_cur = content_start + seg_close + 10;
        }

        segments.sort_by_key(|s| s.number);
        total_bytes = total_bytes.saturating_add(file_bytes);
        total_segments += segments.len();
        files.push(NzbFile {
            subject: decode_xml_basic(&subject),
            filename,
            groups,
            segments,
            total_bytes: file_bytes,
            selected: true,
        });
    }

    Ok(NzbDocument {
        files,
        total_bytes,
        total_segments,
    })
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || needle.len() > haystack.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn extract_attr(tag: &str, name: &str) -> Option<String> {
    let double = format!("{name}=\"");
    if let Some(idx) = tag.find(&double) {
        let start = idx + double.len();
        let end = tag[start..].find('"')?;
        return Some(tag[start..start + end].to_string());
    }
    let single = format!("{name}='");
    if let Some(idx) = tag.find(&single) {
        let start = idx + single.len();
        let end = tag[start..].find('\'')?;
        return Some(tag[start..start + end].to_string());
    }
    None
}

fn extract_filename_from_subject(subject: &str) -> String {
    let decoded = decode_xml_basic(subject);
    if let Some(first_q) = decoded.find('"') {
        if let Some(second_q) = decoded[first_q + 1..].find('"') {
            let candidate = decoded[first_q + 1..first_q + 1 + second_q].trim();
            if !candidate.is_empty() {
                return candidate.to_string();
            }
        }
    }
    decoded
        .split_whitespace()
        .find(|tok| tok.contains('.') && tok.len() >= 4)
        .unwrap_or("nzb_file.bin")
        .trim_matches(['"', '\'', '(', ')', '[', ']'])
        .to_string()
}

fn decode_xml_basic(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
}
