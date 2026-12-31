use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RequestKind {
    Document,
    Script,
    Image,
    Stylesheet,
    Xhr,
    Media,
    Popup,
    Other,
}

impl RequestKind {
    fn matches_option(&self, opt: &str) -> bool {
        matches!(
            (self, opt),
            (RequestKind::Script, "script")
                | (RequestKind::Image, "image")
                | (RequestKind::Stylesheet, "stylesheet")
                | (RequestKind::Xhr, "xmlhttprequest")
                | (RequestKind::Xhr, "xhr")
                | (RequestKind::Media, "media")
                | (RequestKind::Popup, "popup")
                | (RequestKind::Document, "document")
        )
    }
}

#[derive(Debug, Clone)]
struct FilterRule {
    is_exception: bool,
    domain_anchor: Option<String>,
    pattern: String,
    third_party_only: bool,
    first_party_only: bool,
    kind_filter: Option<String>,
    domains_include: Vec<String>,
    domains_exclude: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CosmeticRule {
    pub domains: Vec<String>,
    pub selector: String,
}

#[derive(Debug, Clone, Default)]
pub struct AdblockEngine {
    rules: Vec<FilterRule>,
    cosmetic_rules: Vec<CosmeticRule>,
    allowlisted_sites: HashSet<String>,
    pub block_popups: bool,
    pub send_gpc: bool,
}

impl AdblockEngine {
    pub fn new() -> Self {
        Self {
            rules: Vec::new(),
            cosmetic_rules: Vec::new(),
            allowlisted_sites: HashSet::new(),
            block_popups: true,
            send_gpc: true,
        }
    }

    /// Loads EasyList / EasyPrivacy / uBlock / hosts-file format rules.
    pub fn load_filter_list(&mut self, content: &str) -> usize {
        let mut added = 0_usize;
        for raw_line in content.lines() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with('!') || line.starts_with('[') || line.starts_with('#') {
                continue;
            }
            // Hosts file format: 0.0.0.0 ads.example.com
            if let Some(host) = parse_hosts_line(line) {
                self.rules.push(FilterRule {
                    is_exception: false,
                    domain_anchor: Some(host),
                    pattern: String::new(),
                    third_party_only: false,
                    first_party_only: false,
                    kind_filter: None,
                    domains_include: Vec::new(),
                    domains_exclude: Vec::new(),
                });
                added += 1;
                continue;
            }
            // Cosmetic rules: example.com##.ad-banner
            if let Some((doms, selector)) = line.split_once("##") {
                if !selector.is_empty() && !selector.starts_with('#') {
                    let domains = if doms.is_empty() {
                        Vec::new()
                    } else {
                        doms.split(',')
                            .map(|d| d.trim().to_ascii_lowercase())
                            .filter(|d| !d.is_empty())
                            .collect()
                    };
                    self.cosmetic_rules.push(CosmeticRule {
                        domains,
                        selector: selector.trim().to_string(),
                    });
                    added += 1;
                }
                continue;
            }
            if let Some(rule) = parse_network_rule(line) {
                self.rules.push(rule);
                added += 1;
            }
        }
        added
    }

    pub fn set_site_blocking_enabled(&mut self, page_host: &str, enabled: bool) {
        let key = normalize_host(page_host);
        if enabled {
            self.allowlisted_sites.remove(&key);
        } else {
            self.allowlisted_sites.insert(key);
        }
    }

    pub fn is_site_allowlisted(&self, page_host: &str) -> bool {
        let host = normalize_host(page_host);
        self.allowlisted_sites
            .iter()
            .any(|allowed| host == *allowed || host.ends_with(&format!(".{allowed}")))
    }

    pub fn should_block(&self, request_url: &str, page_host: &str, kind: RequestKind) -> bool {
        if self.is_site_allowlisted(page_host) {
            return false;
        }
        if kind == RequestKind::Popup && !self.block_popups {
            return false;
        }
        let req_host = extract_host(request_url).unwrap_or_default();
        let norm_page = normalize_host(page_host);
        let is_third_party = !req_host.is_empty()
            && !norm_page.is_empty()
            && registrable_domain(&req_host) != registrable_domain(&norm_page);
        let req_lower = request_url.to_ascii_lowercase();

        let mut blocked = false;
        for rule in &self.rules {
            if rule_matches(rule, &req_lower, &req_host, &norm_page, is_third_party, kind) {
                if rule.is_exception {
                    return false;
                }
                blocked = true;
            }
        }
        blocked
    }

    pub fn cosmetic_selectors_for(&self, page_host: &str) -> Vec<&str> {
        if self.is_site_allowlisted(page_host) {
            return Vec::new();
        }
        let host = normalize_host(page_host);
        self.cosmetic_rules
            .iter()
            .filter(|r| {
                r.domains.is_empty()
                    || r.domains
                        .iter()
                        .any(|d| host == *d || host.ends_with(&format!(".{d}")))
            })
            .map(|r| r.selector.as_str())
            .collect()
    }

    pub fn rule_count(&self) -> usize {
        self.rules.len() + self.cosmetic_rules.len()
    }
}

fn parse_hosts_line(line: &str) -> Option<String> {
    let mut parts = line.split_whitespace();
    let ip = parts.next()?;
    let host = parts.next()?;
    if (ip == "0.0.0.0" || ip == "127.0.0.1")
        && host != "localhost"
        && host.contains('.')
        && !host.starts_with('#')
    {
        return Some(normalize_host(host));
    }
    None
}

fn parse_network_rule(line: &str) -> Option<FilterRule> {
    let (is_exception, body) = match line.strip_prefix("@@") {
        Some(rest) => (true, rest),
        None => (false, line),
    };
    let (raw_pattern, raw_opts) = match body.split_once('$') {
        Some((p, o)) => (p, Some(o)),
        None => (body, None),
    };
    let mut rule = FilterRule {
        is_exception,
        domain_anchor: None,
        pattern: String::new(),
        third_party_only: false,
        first_party_only: false,
        kind_filter: None,
        domains_include: Vec::new(),
        domains_exclude: Vec::new(),
    };

    if let Some(anchored) = raw_pattern.strip_prefix("||") {
        let host_part = anchored.trim_end_matches('^');
        if let Some((host, path)) = host_part.split_once('/') {
            rule.domain_anchor = Some(normalize_host(host));
            rule.pattern = format!("/{path}").to_ascii_lowercase();
        } else {
            rule.domain_anchor = Some(normalize_host(host_part));
        }
    } else if !raw_pattern.is_empty() {
        rule.pattern = raw_pattern.to_ascii_lowercase();
    } else {
        return None;
    }

    if let Some(opts) = raw_opts {
        for opt in opts.split(',') {
            let opt = opt.trim().to_ascii_lowercase();
            if opt == "third-party" || opt == "3p" {
                rule.third_party_only = true;
            } else if opt == "~third-party" || opt == "first-party" || opt == "1p" {
                rule.first_party_only = true;
            } else if let Some(dom_list) = opt.strip_prefix("domain=") {
                for d in dom_list.split('|') {
                    if let Some(ex) = d.strip_prefix('~') {
                        rule.domains_exclude.push(normalize_host(ex));
                    } else {
                        rule.domains_include.push(normalize_host(d));
                    }
                }
            } else if matches!(
                opt.as_str(),
                "script" | "image" | "stylesheet" | "xmlhttprequest" | "xhr" | "media" | "popup" | "document"
            ) {
                rule.kind_filter = Some(opt);
            }
        }
    }

    Some(rule)
}

fn rule_matches(
    rule: &FilterRule,
    req_url_lower: &str,
    req_host: &str,
    page_host: &str,
    is_third_party: bool,
    kind: RequestKind,
) -> bool {
    if rule.third_party_only && !is_third_party {
        return false;
    }
    if rule.first_party_only && is_third_party {
        return false;
    }
    if let Some(ref filter) = rule.kind_filter {
        if !kind.matches_option(filter) {
            return false;
        }
    }
    if !rule.domains_include.is_empty()
        && !rule
            .domains_include
            .iter()
            .any(|d| page_host == d || page_host.ends_with(&format!(".{d}")))
    {
        return false;
    }
    if rule
        .domains_exclude
        .iter()
        .any(|d| page_host == d || page_host.ends_with(&format!(".{d}")))
    {
        return false;
    }
    if let Some(ref anchor) = rule.domain_anchor {
        if req_host != anchor && !req_host.ends_with(&format!(".{anchor}")) {
            return false;
        }
    }
    if !rule.pattern.is_empty() && !req_url_lower.contains(&rule.pattern) {
        return false;
    }
    true
}

fn extract_host(url: &str) -> Option<String> {
    let after_scheme = url.split_once("://").map(|(_, r)| r).unwrap_or(url);
    let authority = after_scheme.split('/').next()?.split('?').next()?;
    let host = authority.split(':').next()?;
    if host.is_empty() {
        None
    } else {
        Some(normalize_host(host))
    }
}

fn normalize_host(host: &str) -> String {
    host.trim()
        .trim_end_matches('.')
        .trim_start_matches("www.")
        .to_ascii_lowercase()
}

fn registrable_domain(host: &str) -> String {
    let parts: Vec<&str> = host.split('.').collect();
    if parts.len() <= 2 {
        host.to_string()
    } else {
        format!("{}.{}", parts[parts.len() - 2], parts[parts.len() - 1])
    }
}
