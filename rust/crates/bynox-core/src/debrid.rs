#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DebridProvider {
    RealDebrid,
    AllDebrid,
    Premiumize,
    TorBox,
    Offcloud,
}

impl DebridProvider {
    pub fn as_str(&self) -> &'static str {
        match self {
            DebridProvider::RealDebrid => "real_debrid",
            DebridProvider::AllDebrid => "all_debrid",
            DebridProvider::Premiumize => "premiumize",
            DebridProvider::TorBox => "torbox",
            DebridProvider::Offcloud => "offcloud",
        }
    }

    pub fn api_base(&self) -> &'static str {
        match self {
            DebridProvider::RealDebrid => "https://api.real-debrid.com/rest/1.0",
            DebridProvider::AllDebrid => "https://api.alldebrid.com/v4",
            DebridProvider::Premiumize => "https://www.premiumize.me/api",
            DebridProvider::TorBox => "https://api.torbox.app/v1/api",
            DebridProvider::Offcloud => "https://offcloud.com/api",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DebridJobState {
    Created,
    Submitted { remote_id: String },
    Caching { progress_pct: u8 },
    Ready { direct_urls: Vec<String> },
    Downloading,
    Completed,
    Failed { reason: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DebridJob {
    pub id: u64,
    pub provider: DebridProvider,
    pub source_link: String,
    pub state: DebridJobState,
}

impl DebridJob {
    pub fn new(id: u64, provider: DebridProvider, source_link: impl Into<String>) -> Self {
        Self {
            id,
            provider,
            source_link: source_link.into(),
            state: DebridJobState::Created,
        }
    }

    pub fn mark_submitted(&mut self, remote_id: impl Into<String>) {
        self.state = DebridJobState::Submitted {
            remote_id: remote_id.into(),
        };
    }

    pub fn mark_caching(&mut self, progress_pct: u8) {
        self.state = DebridJobState::Caching {
            progress_pct: progress_pct.min(100),
        };
    }

    pub fn mark_ready(&mut self, direct_urls: Vec<String>) {
        self.state = DebridJobState::Ready { direct_urls };
    }

    pub fn mark_failed(&mut self, reason: impl Into<String>) {
        self.state = DebridJobState::Failed {
            reason: reason.into(),
        };
    }
}
