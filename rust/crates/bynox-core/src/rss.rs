use std::collections::HashSet;

use crate::error::{BynoxError, Result};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeedItem {
    pub guid: String,
    pub title: String,
    pub link: String,
    pub pub_date: Option<String>,
    pub size_bytes: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchRule {
    pub name: String,
    pub include_keywords: Vec<String>,
    pub exclude_keywords: Vec<String>,
    pub preferred_quality: Option<String>,
    pub enabled: bool,
}

impl WatchRule {
    pub fn matches(&self, title: &str) -> bool {
        if !self.enabled {
            return false;
        }
        let lower = title.to_ascii_lowercase();
        let included = self.include_keywords.is_empty()
            || self
                .include_keywords
                .iter()
                .all(|kw| lower.contains(&kw.to_ascii_lowercase()));
        if !included {
            return false;
        }
        if let Some(q) = &self.preferred_quality {
            if !lower.contains(&q.to_ascii_lowercase()) {
                return false;
            }
        }
        !self
            .exclude_keywords
            .iter()
            .any(|kw| lower.contains(&kw.to_ascii_lowercase()))
    }
}

#[derive(Debug, Clone, Default)]
pub struct FeedSubscription {
    pub url: String,
    pub name: String,
    pub rules: Vec<WatchRule>,
    pub seen_guids: HashSet<String>,
}

impl FeedSubscription {
    pub fn new(url: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            name: name.into(),
            rules: Vec::new(),
            seen_guids: HashSet::new(),
        }
    }

    /// Returns newly matching feed items and records their GUIDs to prevent duplicate downloads.
    pub fn poll_items(&mut self, items: &[FeedItem]) -> Vec<FeedItem> {
        let mut matched = Vec::new();
        for item in items {
            if self.seen_guids.contains(&item.guid) {
                continue;
            }
            let hit = self.rules.iter().any(|r| r.matches(&item.title));
            if hit {
                self.seen_guids.insert(item.guid.clone());
                matched.push(item.clone());
            }
        }
        matched
    }
}

/// Parses both RSS 2.0 (`<item>`) and Atom (`<entry>`) feeds without external XML crates.
pub fn parse_feed(xml: &str) -> Result<Vec<FeedItem>> {
    if xml.contains("<item") {
        return Ok(parse_rss_items(xml));
    }
    if xml.contains("<entry") {
        return Ok(parse_atom_entries(xml));
    }
    Err(BynoxError::parse("unrecognized feed format (expected RSS <item> or Atom <entry>)"))
}

fn parse_rss_items(xml: &str) -> Vec<FeedItem> {
    let mut items = Vec::new();
    for block in xml.split("<item").skip(1) {
        let body = block.split("</item>").next().unwrap_or(block);
        let title = tag_text(body, "title").unwrap_or_default();
        let enclosure = extract_enclosure(body);
        let link = enclosure
            .as_ref()
            .map(|(url, _)| url.clone())
            .or_else(|| tag_text(body, "link"))
            .unwrap_or_default();
        if link.is_empty() {
            continue;
        }
        let guid = tag_text(body, "guid").unwrap_or_else(|| link.clone());
        let pub_date = tag_text(body, "pubDate");
        let size_bytes = enclosure.and_then(|(_, len)| len);
        items.push(FeedItem {
            guid,
            title,
            link,
            pub_date,
            size_bytes,
        });
    }
    items
}

fn parse_atom_entries(xml: &str) -> Vec<FeedItem> {
    let mut items = Vec::new();
    for block in xml.split("<entry").skip(1) {
        let body = block.split("</entry>").next().unwrap_or(block);
        let title = tag_text(body, "title").unwrap_or_default();
        let link = extract_attr_from_tag(body, "link", "href")
            .or_else(|| tag_text(body, "link"))
            .unwrap_or_default();
        if link.is_empty() {
            continue;
        }
        let guid = tag_text(body, "id").unwrap_or_else(|| link.clone());
        let pub_date = tag_text(body, "updated").or_else(|| tag_text(body, "published"));
        items.push(FeedItem {
            guid,
            title,
            link,
            pub_date,
            size_bytes: None,
        });
    }
    items
}

fn tag_text(body: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}");
    let start_tag = body.find(&open)?;
    let content_start = body[start_tag..].find('>')? + start_tag + 1;
    let close = format!("</{tag}>");
    let end = body[content_start..].find(&close)? + content_start;
    let raw = body[content_start..end].trim();
    let un_cdata = raw
        .strip_prefix("<![CDATA[")
        .and_then(|s| s.strip_suffix("]]>"))
        .unwrap_or(raw);
    Some(decode_xml_entities(un_cdata.trim()))
}

fn extract_enclosure(body: &str) -> Option<(String, Option<u64>)> {
    let url = extract_attr_from_tag(body, "enclosure", "url")?;
    let len = extract_attr_from_tag(body, "enclosure", "length").and_then(|v| v.parse().ok());
    Some((decode_xml_entities(&url), len))
}

fn extract_attr_from_tag(body: &str, tag: &str, attr: &str) -> Option<String> {
    let needle = format!("<{tag}");
    let start = body.find(&needle)?;
    let tag_end = body[start..].find('>')? + start;
    let slice = &body[start..tag_end];
    let attr_needle = format!("{attr}=\"");
    let val_start = slice.find(&attr_needle)? + attr_needle.len();
    let val_end = slice[val_start..].find('"')? + val_start;
    Some(slice[val_start..val_end].to_string())
}

fn decode_xml_entities(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
}
