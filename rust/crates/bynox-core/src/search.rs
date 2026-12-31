use std::collections::HashSet;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchSource {
    pub id: String,
    pub name: String,
    pub search_url_template: String, // e.g. "https://example.org/search?q={query}"
    pub categories: Vec<String>,
    pub enabled: bool,
}

impl SearchSource {
    pub fn build_query_url(&self, query: &str) -> String {
        let encoded = query
            .trim()
            .bytes()
            .map(|b| match b {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                    (b as char).to_string()
                }
                b' ' => "+".to_string(),
                _ => format!("%{b:02X}"),
            })
            .collect::<String>();
        self.search_url_template.replace("{query}", &encoded)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchResult {
    pub source_id: String,
    pub title: String,
    pub info_hash: Option<String>,
    pub magnet_or_url: String,
    pub size_bytes: u64,
    pub seeders: u32,
    pub leechers: u32,
    pub category: String,
}

/// Deduplicates search hits across providers by infohash (keeping highest seeders) and ranks them.
pub fn merge_and_rank_results(mut results: Vec<SearchResult>, query: &str) -> Vec<SearchResult> {
    results.sort_by(|a, b| {
        relevance_score(b, query)
            .cmp(&relevance_score(a, query))
            .then_with(|| b.seeders.cmp(&a.seeders))
    });
    let mut seen_hashes = HashSet::new();
    let mut seen_links = HashSet::new();
    let mut out = Vec::new();
    for r in results {
        if let Some(ref h) = r.info_hash {
            if !seen_hashes.insert(h.to_ascii_lowercase()) {
                continue;
            }
        } else if !seen_links.insert(r.magnet_or_url.clone()) {
            continue;
        }
        out.push(r);
    }
    out
}

fn relevance_score(r: &SearchResult, query: &str) -> i32 {
    let title = r.title.to_ascii_lowercase();
    let mut score = 0_i32;
    for term in query.to_ascii_lowercase().split_whitespace() {
        if title.contains(term) {
            score += 50;
        }
    }
    score += (r.seeders.min(500) / 5) as i32;
    score
}
