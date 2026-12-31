use crate::types::AudioFormat;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaPlatform {
    YouTube,
    Instagram,
    XTwitter,
    TikTok,
    Bluesky,
    Pinterest,
    Tumblr,
    Flickr,
    GenericWeb,
}

impl MediaPlatform {
    pub fn as_str(&self) -> &'static str {
        match self {
            MediaPlatform::YouTube => "youtube",
            MediaPlatform::Instagram => "instagram",
            MediaPlatform::XTwitter => "x_twitter",
            MediaPlatform::TikTok => "tiktok",
            MediaPlatform::Bluesky => "bluesky",
            MediaPlatform::Pinterest => "pinterest",
            MediaPlatform::Tumblr => "tumblr",
            MediaPlatform::Flickr => "flickr",
            MediaPlatform::GenericWeb => "generic_web",
        }
    }

    pub fn supports_photo_posts(&self) -> bool {
        matches!(
            self,
            MediaPlatform::Instagram
                | MediaPlatform::XTwitter
                | MediaPlatform::Bluesky
                | MediaPlatform::Pinterest
                | MediaPlatform::Tumblr
                | MediaPlatform::Flickr
        )
    }

    pub fn supports_audio_extraction(&self) -> bool {
        matches!(
            self,
            MediaPlatform::YouTube
                | MediaPlatform::Instagram
                | MediaPlatform::XTwitter
                | MediaPlatform::TikTok
                | MediaPlatform::GenericWeb
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaLinkInfo {
    pub platform: MediaPlatform,
    pub canonical_url: String,
    pub media_id: Option<String>,
    pub supports_photos: bool,
    pub suggested_audio_formats: Vec<AudioFormat>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaFormatOption {
    pub format_id: String,
    pub label: String,
    pub ext: String,
    pub height: Option<u32>,
    pub audio_only: bool,
    pub estimated_bytes: Option<u64>,
}

pub fn classify_media_url(url: &str) -> MediaLinkInfo {
    let trimmed = url.trim();
    let lower = trimmed.to_ascii_lowercase();

    let (platform, media_id) = if lower.contains("youtube.com") || lower.contains("youtu.be") {
        let id = if lower.contains("youtu.be/") {
            trimmed
                .split("youtu.be/")
                .nth(1)
                .map(|s| s.split(['?', '&', '/']).next().unwrap_or("").to_string())
        } else if lower.contains("/shorts/") {
            trimmed
                .split("/shorts/")
                .nth(1)
                .map(|s| s.split(['?', '&', '/']).next().unwrap_or("").to_string())
        } else {
            trimmed
                .split("v=")
                .nth(1)
                .map(|s| s.split(['&', '#']).next().unwrap_or("").to_string())
        };
        (MediaPlatform::YouTube, id.filter(|s| !s.is_empty()))
    } else if lower.contains("instagram.com") {
        let id = ["/reel/", "/p/", "/tv/"].iter().find_map(|marker| {
            trimmed
                .split(marker)
                .nth(1)
                .map(|s| s.split(['?', '&', '/']).next().unwrap_or("").to_string())
                .filter(|s| !s.is_empty())
        });
        (MediaPlatform::Instagram, id)
    } else if lower.contains("twitter.com") || lower.contains("x.com") {
        let id = trimmed
            .split("/status/")
            .nth(1)
            .map(|s| s.split(['?', '&', '/']).next().unwrap_or("").to_string())
            .filter(|s| !s.is_empty());
        (MediaPlatform::XTwitter, id)
    } else if lower.contains("tiktok.com") {
        let id = trimmed
            .split("/video/")
            .nth(1)
            .map(|s| s.split(['?', '&', '/']).next().unwrap_or("").to_string())
            .filter(|s| !s.is_empty());
        (MediaPlatform::TikTok, id)
    } else if lower.contains("bsky.app") {
        let id = trimmed
            .split("/post/")
            .nth(1)
            .map(|s| s.split(['?', '&', '/']).next().unwrap_or("").to_string())
            .filter(|s| !s.is_empty());
        (MediaPlatform::Bluesky, id)
    } else if lower.contains("pinterest.") || lower.contains("pin.it") {
        (MediaPlatform::Pinterest, None)
    } else if lower.contains("tumblr.com") {
        (MediaPlatform::Tumblr, None)
    } else if lower.contains("flickr.com") {
        (MediaPlatform::Flickr, None)
    } else {
        (MediaPlatform::GenericWeb, None)
    };

    let suggested_audio_formats = if platform.supports_audio_extraction() {
        vec![AudioFormat::Mp3, AudioFormat::M4a, AudioFormat::Opus]
    } else {
        Vec::new()
    };

    MediaLinkInfo {
        platform,
        canonical_url: trimmed.to_string(),
        media_id,
        supports_photos: platform.supports_photo_posts(),
        suggested_audio_formats,
    }
}

/// Builds clean yt-dlp CLI arguments so Android/desktop wrappers can invoke yt-dlp safely.
pub fn build_ytdlp_args(url: &str, quality_height: Option<u32>, audio_only: Option<AudioFormat>) -> Vec<String> {
    let mut args = vec!["--no-playlist".to_string(), "--newline".to_string()];
    if let Some(audio) = audio_only {
        args.push("-x".to_string());
        args.push("--audio-format".to_string());
        args.push(audio.as_str().to_string());
    } else if let Some(h) = quality_height {
        args.push("-f".to_string());
        args.push(format!("bv*[height<={h}]+ba/b[height<={h}]/best"));
    } else {
        args.push("-f".to_string());
        args.push("bv*+ba/best".to_string());
    }
    args.push(url.to_string());
    args
}
