use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadCategory {
    Videos,
    Music,
    Images,
    Documents,
    Archives,
    Programs,
    Torrents,
    Other,
}

impl DownloadCategory {
    pub fn folder_name(&self) -> &'static str {
        match self {
            DownloadCategory::Videos => "Videos",
            DownloadCategory::Music => "Music",
            DownloadCategory::Images => "Images",
            DownloadCategory::Documents => "Documents",
            DownloadCategory::Archives => "Archives",
            DownloadCategory::Programs => "Programs",
            DownloadCategory::Torrents => "Torrents",
            DownloadCategory::Other => "Other",
        }
    }

    pub fn from_filename(name: &str) -> Self {
        let ext = Path::new(name)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        match ext.as_str() {
            "mp4" | "mkv" | "webm" | "avi" | "mov" | "flv" | "m4v" | "ts" => DownloadCategory::Videos,
            "mp3" | "m4a" | "flac" | "opus" | "ogg" | "wav" | "aac" => DownloadCategory::Music,
            "jpg" | "jpeg" | "png" | "webp" | "gif" | "svg" | "bmp" | "avif" => DownloadCategory::Images,
            "pdf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "txt" | "epub" | "csv" => {
                DownloadCategory::Documents
            }
            "zip" | "rar" | "7z" | "tar" | "gz" | "bz2" | "xz" | "zst" | "iso" => DownloadCategory::Archives,
            "exe" | "msi" | "apk" | "dmg" | "pkg" | "deb" | "rpm" | "appimage" => DownloadCategory::Programs,
            "torrent" | "nzb" => DownloadCategory::Torrents,
            _ => DownloadCategory::Other,
        }
    }
}

/// Computes the target path, optionally placing direct downloads into a category subfolder.
pub fn resolve_output_path(base_dir: &Path, filename: &str, organize_by_category: bool) -> PathBuf {
    if organize_by_category {
        let cat = DownloadCategory::from_filename(filename);
        base_dir.join(cat.folder_name()).join(filename)
    } else {
        base_dir.join(filename)
    }
}
