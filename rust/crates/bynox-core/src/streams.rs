use std::collections::HashMap;

use crate::error::{BynoxError, Result};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HlsVariant {
    pub uri: String,
    pub bandwidth: u64,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub codecs: Option<String>,
    pub audio_group: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HlsAudioRendition {
    pub group_id: String,
    pub language: Option<String>,
    pub name: String,
    pub uri: Option<String>,
    pub is_default: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HlsKeyInfo {
    pub method: String,
    pub uri: Option<String>,
    pub iv: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HlsSegment {
    pub uri: String,
    pub duration_secs: f64,
    pub key: Option<HlsKeyInfo>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum HlsPlaylist {
    Master {
        variants: Vec<HlsVariant>,
        audio_renditions: Vec<HlsAudioRendition>,
    },
    Media {
        target_duration: f64,
        is_vod: bool,
        init_map_uri: Option<String>,
        segments: Vec<HlsSegment>,
    },
}

pub fn parse_hls(content: &str, base_url: Option<&str>) -> Result<HlsPlaylist> {
    let lines: Vec<&str> = content.lines().map(|l| l.trim()).collect();
    if !lines.iter().any(|l| *l == "#EXTM3U") {
        return Err(BynoxError::parse("HLS playlist missing #EXTM3U header"));
    }

    let is_master = lines.iter().any(|l| l.starts_with("#EXT-X-STREAM-INF:"));
    if is_master {
        let mut variants = Vec::new();
        let mut audio_renditions = Vec::new();
        let mut pending_inf: Option<HashMap<String, String>> = None;

        for line in lines {
            if let Some(rest) = line.strip_prefix("#EXT-X-MEDIA:") {
                let attrs = parse_hls_attrs(rest);
                if attrs.get("TYPE").map(|s| s.as_str()) == Some("AUDIO") {
                    audio_renditions.push(HlsAudioRendition {
                        group_id: attrs.get("GROUP-ID").cloned().unwrap_or_default(),
                        language: attrs.get("LANGUAGE").cloned(),
                        name: attrs.get("NAME").cloned().unwrap_or_else(|| "Audio".to_string()),
                        uri: attrs.get("URI").map(|u| resolve_relative(base_url, u)),
                        is_default: attrs.get("DEFAULT").map(|s| s == "YES").unwrap_or(false),
                    });
                }
            } else if let Some(rest) = line.strip_prefix("#EXT-X-STREAM-INF:") {
                pending_inf = Some(parse_hls_attrs(rest));
            } else if !line.is_empty() && !line.starts_with('#') {
                if let Some(attrs) = pending_inf.take() {
                    let (width, height) = attrs
                        .get("RESOLUTION")
                        .and_then(|r| r.split_once('x'))
                        .map(|(w, h)| (w.parse().ok(), h.parse().ok()))
                        .unwrap_or((None, None));
                    let bandwidth = attrs
                        .get("BANDWIDTH")
                        .and_then(|b| b.parse::<u64>().ok())
                        .unwrap_or(0);
                    variants.push(HlsVariant {
                        uri: resolve_relative(base_url, line),
                        bandwidth,
                        width,
                        height,
                        codecs: attrs.get("CODECS").cloned(),
                        audio_group: attrs.get("AUDIO").cloned(),
                    });
                }
            }
        }
        variants.sort_by(|a, b| b.bandwidth.cmp(&a.bandwidth));
        return Ok(HlsPlaylist::Master {
            variants,
            audio_renditions,
        });
    }

    let mut target_duration = 0.0_f64;
    let mut is_vod = false;
    let mut init_map_uri = None;
    let mut current_key: Option<HlsKeyInfo> = None;
    let mut pending_duration: Option<f64> = None;
    let mut segments = Vec::new();

    for line in lines {
        if let Some(rest) = line.strip_prefix("#EXT-X-TARGETDURATION:") {
            target_duration = rest.trim().parse::<f64>().unwrap_or(0.0);
        } else if line == "#EXT-X-ENDLIST" {
            is_vod = true;
        } else if let Some(rest) = line.strip_prefix("#EXT-X-MAP:") {
            let attrs = parse_hls_attrs(rest);
            if let Some(u) = attrs.get("URI") {
                init_map_uri = Some(resolve_relative(base_url, u));
            }
        } else if let Some(rest) = line.strip_prefix("#EXT-X-KEY:") {
            let attrs = parse_hls_attrs(rest);
            let method = attrs.get("METHOD").cloned().unwrap_or_else(|| "NONE".to_string());
            if method == "NONE" {
                current_key = None;
            } else {
                current_key = Some(HlsKeyInfo {
                    method,
                    uri: attrs.get("URI").map(|u| resolve_relative(base_url, u)),
                    iv: attrs.get("IV").cloned(),
                });
            }
        } else if let Some(rest) = line.strip_prefix("#EXTINF:") {
            let dur_str = rest.split(',').next().unwrap_or("0");
            pending_duration = Some(dur_str.trim().parse::<f64>().unwrap_or(0.0));
        } else if !line.is_empty() && !line.starts_with('#') {
            if let Some(duration_secs) = pending_duration.take() {
                segments.push(HlsSegment {
                    uri: resolve_relative(base_url, line),
                    duration_secs,
                    key: current_key.clone(),
                });
            }
        }
    }

    Ok(HlsPlaylist::Media {
        target_duration,
        is_vod,
        init_map_uri,
        segments,
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DashRepresentation {
    pub id: String,
    pub content_type: String,
    pub language: Option<String>,
    pub codecs: Option<String>,
    pub bandwidth: u64,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub base_url: Option<String>,
    pub media_template: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DashManifest {
    pub is_static: bool,
    pub video_tracks: Vec<DashRepresentation>,
    pub audio_tracks: Vec<DashRepresentation>,
}

/// Lightweight DASH MPD parser extracting video/audio representations and language metadata.
pub fn parse_dash(xml: &str) -> Result<DashManifest> {
    if !xml.contains("<MPD") {
        return Err(BynoxError::parse("DASH manifest missing <MPD element"));
    }
    let is_static = !xml.contains("type=\"dynamic\"");
    let mut video_tracks = Vec::new();
    let mut audio_tracks = Vec::new();

    for block in xml.split("<AdaptationSet").skip(1) {
        let adapt_end = block.find("</AdaptationSet>").unwrap_or(block.len());
        let adapt_slice = &block[..adapt_end];
        let adapt_open_end = adapt_slice.find('>').unwrap_or(adapt_slice.len());
        let adapt_attrs = &adapt_slice[..adapt_open_end];

        let mime = extract_xml_attr(adapt_attrs, "mimeType").unwrap_or_default();
        let content_type = extract_xml_attr(adapt_attrs, "contentType").unwrap_or_else(|| {
            if mime.starts_with("audio") {
                "audio".to_string()
            } else {
                "video".to_string()
            }
        });
        let adapt_lang = extract_xml_attr(adapt_attrs, "lang");
        let adapt_template = extract_segment_media(adapt_slice);

        for rep in adapt_slice.split("<Representation").skip(1) {
            let rep_open_end = rep.find('>').unwrap_or(rep.len());
            let rep_attrs = &rep[..rep_open_end];
            let rep_end = rep.find("</Representation>").unwrap_or(rep.len());
            let rep_body = &rep[..rep_end];

            let id = extract_xml_attr(rep_attrs, "id").unwrap_or_default();
            let bandwidth = extract_xml_attr(rep_attrs, "bandwidth")
                .and_then(|v| v.parse::<u64>().ok())
                .unwrap_or(0);
            let width = extract_xml_attr(rep_attrs, "width").and_then(|v| v.parse().ok());
            let height = extract_xml_attr(rep_attrs, "height").and_then(|v| v.parse().ok());
            let codecs = extract_xml_attr(rep_attrs, "codecs");
            let base_url = extract_xml_text(rep_body, "BaseURL");
            let media_template = extract_segment_media(rep_body).or_else(|| adapt_template.clone());

            let item = DashRepresentation {
                id,
                content_type: content_type.clone(),
                language: adapt_lang.clone(),
                codecs,
                bandwidth,
                width,
                height,
                base_url,
                media_template,
            };
            if content_type.eq_ignore_ascii_case("audio") {
                audio_tracks.push(item);
            } else {
                video_tracks.push(item);
            }
        }
    }

    video_tracks.sort_by(|a, b| b.bandwidth.cmp(&a.bandwidth));
    audio_tracks.sort_by(|a, b| b.bandwidth.cmp(&a.bandwidth));

    Ok(DashManifest {
        is_static,
        video_tracks,
        audio_tracks,
    })
}

pub fn select_best_audio_lang<'a>(
    renditions: &'a [HlsAudioRendition],
    preferred_lang: &str,
) -> Option<&'a HlsAudioRendition> {
    renditions
        .iter()
        .find(|r| {
            r.language
                .as_deref()
                .map(|l| l.eq_ignore_ascii_case(preferred_lang))
                .unwrap_or(false)
        })
        .or_else(|| renditions.iter().find(|r| r.is_default))
        .or_else(|| renditions.first())
}

fn parse_hls_attrs(input: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let mut rest = input.trim();
    while !rest.is_empty() {
        let Some((key, after_eq)) = rest.split_once('=') else {
            break;
        };
        let key = key.trim().trim_start_matches(',').to_string();
        let after_eq = after_eq.trim_start();
        if let Some(quoted) = after_eq.strip_prefix('"') {
            if let Some(end_quote) = quoted.find('"') {
                map.insert(key, quoted[..end_quote].to_string());
                rest = quoted[end_quote + 1..].trim_start_matches(',').trim_start();
            } else {
                break;
            }
        } else {
            let end = after_eq.find(',').unwrap_or(after_eq.len());
            map.insert(key, after_eq[..end].trim().to_string());
            rest = after_eq[end..].trim_start_matches(',').trim_start();
        }
    }
    map
}

fn resolve_relative(base_url: Option<&str>, uri: &str) -> String {
    if uri.starts_with("http://") || uri.starts_with("https://") {
        return uri.to_string();
    }
    let Some(base) = base_url else {
        return uri.to_string();
    };
    if let Some((scheme, rest)) = base.split_once("://") {
        let host = rest.split('/').next().unwrap_or(rest);
        if uri.starts_with('/') {
            return format!("{scheme}://{host}{uri}");
        }
        let without_q = base.split('?').next().unwrap_or(base);
        let dir = match without_q.rfind('/') {
            Some(idx) => &without_q[..=idx],
            None => without_q,
        };
        return format!("{dir}{uri}");
    }
    uri.to_string()
}

fn extract_xml_attr(attrs: &str, name: &str) -> Option<String> {
    let needle = format!("{name}=\"");
    let start = attrs.find(&needle)? + needle.len();
    let end = attrs[start..].find('"')?;
    Some(attrs[start..start + end].to_string())
}

fn extract_xml_text(body: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = body.find(&open)? + open.len();
    let end = body[start..].find(&close)?;
    Some(body[start..start + end].trim().to_string())
}

fn extract_segment_media(body: &str) -> Option<String> {
    let start = body.find("<SegmentTemplate")?;
    let end = body[start..].find('>')?;
    extract_xml_attr(&body[start..start + end], "media")
}
