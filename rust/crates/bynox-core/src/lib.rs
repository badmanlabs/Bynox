pub mod categories;
pub mod debrid;
pub mod engine;
pub mod error;
pub mod ffi;
pub mod filters;
pub mod http_dl;
pub mod media;
pub mod multi_net;
pub mod nzb;
pub mod policy;
pub mod rss;
pub mod search;
pub mod storage;
pub mod streams;
pub mod subtitles;
pub mod torrent;
pub mod types;

pub use engine::BynoxEngine;
pub use error::{BynoxError, ErrorCode, Result};
pub use types::{
    AudioFormat, DownloadTask, EngineSnapshot, FilterCategory, FilterPillCount, FontStyle,
    ThemeMode, TransferId, TransferKind, TransferPriority, TransferStatus, UiPreferences,
};

#[cfg(test)]
mod tests {
    use std::fs;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::path::PathBuf;
    use std::thread;
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    use super::*;
    use crate::debrid::{DebridJob, DebridJobState, DebridProvider};
    use crate::ffi::handle_command_json;
    use crate::filters::{AdblockEngine, RequestKind};
    use crate::http_dl::{
        download_http, parse_content_disposition, recognise_share_host, DownloadOptions,
        PartSidecar, SegmentState, ShareHostHint, SpeedLimiter,
    };
    use crate::media::{build_ytdlp_args, classify_media_url, MediaPlatform};
    use crate::policy::{DeviceState, ScheduleWindow, TransferPolicy};
    use crate::rss::{parse_feed, FeedSubscription, WatchRule};
    use crate::search::{merge_and_rank_results, SearchResult, SearchSource};
    use crate::streams::{parse_dash, parse_hls, select_best_audio_lang, HlsPlaylist};
    use crate::subtitles::{compute_opensubtitles_hash, parse_srt, rank_subtitles, SubtitleCandidate};
    use crate::torrent::{MagnetLink, TorrentMetadata};

    fn tmp_path(name: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("bynox_test_{nanos}_{name}"))
    }

    fn spawn_range_server(payload: Vec<u8>) -> (String, thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = thread::spawn(move || {
            // Serve up to 16 connections (HEAD + parallel Range GETs + resume test)
            for _ in 0..16 {
                let Ok((mut stream, _)) = listener.accept() else {
                    break;
                };
                let data = payload.clone();
                thread::spawn(move || {
                    let mut buf = [0u8; 4096];
                    let n = stream.read(&mut buf).unwrap_or(0);
                    if n == 0 {
                        return;
                    }
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let first_line = req.lines().next().unwrap_or("");
                    if first_line.starts_with("HEAD ") {
                        let resp = format!(
                            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nContent-Disposition: attachment; filename=\"sample.bin\"\r\nConnection: close\r\n\r\n",
                            data.len()
                        );
                        let _ = stream.write_all(resp.as_bytes());
                        return;
                    }
                    let range_line = req
                        .lines()
                        .find(|l| l.to_ascii_lowercase().starts_with("range:"))
                        .and_then(|l| l.split_once(':').map(|(_, v)| v.trim().to_string()));
                    if let Some(range) = range_line.and_then(|v| v.strip_prefix("bytes=").map(|s| s.to_string())) {
                        let (s_str, e_str) = range.split_once('-').unwrap_or(("0", ""));
                        let start = s_str.parse::<usize>().unwrap_or(0);
                        let end = if e_str.is_empty() {
                            data.len() - 1
                        } else {
                            e_str.parse::<usize>().unwrap_or(data.len() - 1).min(data.len() - 1)
                        };
                        let slice = &data[start..=end];
                        let header = format!(
                            "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {start}-{end}/{}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
                            slice.len(),
                            data.len()
                        );
                        let _ = stream.write_all(header.as_bytes());
                        let _ = stream.write_all(slice);
                    } else {
                        let header = format!(
                            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            data.len()
                        );
                        let _ = stream.write_all(header.as_bytes());
                        let _ = stream.write_all(&data);
                    }
                });
            }
        });
        (format!("http://127.0.0.1:{}/sample.bin", addr.port()), handle)
    }

    #[test]
    fn http_multisegment_download_and_resume_relink() {
        let payload: Vec<u8> = (0..(256 * 1024)).map(|i| (i % 251) as u8).collect();
        let (url, _srv) = spawn_range_server(payload.clone());
        let out = tmp_path("multi.bin");

        let opts = DownloadOptions {
            connections: 4,
            speed_limit_bytes_per_sec: 0,
            resume: true,
            timeout: Duration::from_secs(5),
        };
        let report = download_http(
            &url,
            &out,
            &opts,
            SpeedLimiter::new(0),
            std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            None,
        )
        .unwrap();
        assert_eq!(report.total_bytes as usize, payload.len());
        assert_eq!(report.segments_used, 4);
        assert_eq!(fs::read(&out).unwrap(), payload);

        // Simulate partial download resumed after relink
        let out2 = tmp_path("resume.bin");
        let sidecar_path = PartSidecar::sidecar_path(&out2);
        let mut partial = vec![0u8; payload.len()];
        partial[..65536].copy_from_slice(&payload[..65536]);
        fs::write(&out2, &partial).unwrap();
        let sidecar = PartSidecar {
            url: "http://expired.invalid/old.bin".to_string(),
            total_bytes: Some(payload.len() as u64),
            accepts_ranges: true,
            segments: vec![
                SegmentState {
                    start: 0,
                    end: 131071,
                    done: 65536,
                },
                SegmentState {
                    start: 131072,
                    end: 262143,
                    done: 0,
                },
            ],
        };
        sidecar.save(&sidecar_path).unwrap();

        let report2 = download_http(
            &url,
            &out2,
            &opts,
            SpeedLimiter::new(0),
            std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            None,
        )
        .unwrap();
        assert!(report2.resumed);
        assert_eq!(report2.downloaded_this_run, (payload.len() - 65536) as u64);
        assert_eq!(fs::read(&out2).unwrap(), payload);
        assert!(!sidecar_path.exists());

        let _ = fs::remove_file(&out);
        let _ = fs::remove_file(&out2);
    }

    #[test]
    fn content_disposition_and_share_host() {
        assert_eq!(
            parse_content_disposition("attachment; filename*=UTF-8''My%20Video%201080p.mp4"),
            Some("My Video 1080p.mp4".to_string())
        );
        assert_eq!(
            parse_content_disposition("attachment; filename=\"archive.tar.gz\""),
            Some("archive.tar.gz".to_string())
        );
        assert_eq!(
            recognise_share_host("https://drive.google.com/uc?id=abc123", "virus scan warning"),
            ShareHostHint::GoogleDriveWarning {
                file_id: Some("abc123".to_string())
            }
        );
    }

    #[test]
    fn magnet_and_torrent_bencode_parsing() {
        let magnet = MagnetLink::parse(
            "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567&dn=Big+Buck+Bunny&tr=udp%3A%2F%2Ftracker.opentrackr.org%3A1337&ws=https%3A%2F%2Fcdn.example%2Fbbb.mp4&so=0,2-3",
        )
        .unwrap();
        assert_eq!(magnet.display_name.as_deref(), Some("Big Buck Bunny"));
        assert_eq!(magnet.trackers.len(), 1);
        assert_eq!(magnet.web_seeds.len(), 1);
        assert_eq!(magnet.select_only, vec![0, 2, 3]);

        // Minimal valid single-file bencoded .torrent (1 piece = 20 bytes)
        let mut raw = b"d8:announce17:http://t.test/ann4:infod6:lengthi1048576e4:name9:movie.mp412:piece lengthi524288e6:pieces20:".to_vec();
        raw.extend_from_slice(&[0xAB; 20]);
        raw.extend_from_slice(b"ee");
        let meta = TorrentMetadata::from_bencode(&raw).unwrap();
        assert_eq!(meta.name, "movie.mp4");
        assert_eq!(meta.piece_count, 1);
        assert_eq!(meta.stream_piece_range(0), Some((0, 0)));
    }

    #[test]
    fn hls_and_dash_parsing() {
        let m3u8 = r#"#EXTM3U
#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID="aud",NAME="Hindi",LANGUAGE="hi",DEFAULT=NO,URI="hi.m3u8"
#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID="aud",NAME="English",LANGUAGE="en",DEFAULT=YES,URI="en.m3u8"
#EXT-X-STREAM-INF:BANDWIDTH=4500000,RESOLUTION=1920x1080,AUDIO="aud"
1080p.m3u8
#EXT-X-STREAM-INF:BANDWIDTH=1500000,RESOLUTION=1280x720,AUDIO="aud"
720p.m3u8"#;
        match parse_hls(m3u8, Some("https://cdn.example/video/master.m3u8")).unwrap() {
            HlsPlaylist::Master {
                variants,
                audio_renditions,
            } => {
                assert_eq!(variants[0].height, Some(1080));
                assert_eq!(variants[0].uri, "https://cdn.example/video/1080p.m3u8");
                let hi = select_best_audio_lang(&audio_renditions, "hi").unwrap();
                assert_eq!(hi.name, "Hindi");
            }
            _ => panic!("expected master playlist"),
        }

        let mpd = r#"<MPD type="static"><Period><AdaptationSet contentType="video"><Representation id="v1" bandwidth="3000000" width="1920" height="1080"><SegmentTemplate media="seg_$Number$.m4s"/></Representation></AdaptationSet><AdaptationSet mimeType="audio/mp4" lang="hi"><Representation id="a1" bandwidth="128000" codecs="mp4a.40.2"/></AdaptationSet></Period></MPD>"#;
        let dash = parse_dash(mpd).unwrap();
        assert!(dash.is_static);
        assert_eq!(dash.video_tracks.len(), 1);
        assert_eq!(dash.audio_tracks[0].language.as_deref(), Some("hi"));
    }

    #[test]
    fn media_adblock_rss_subtitles_debrid_search() {
        let yt = classify_media_url("https://youtu.be/dQw4w9WgXcQ?si=123");
        assert_eq!(yt.platform, MediaPlatform::YouTube);
        assert_eq!(yt.media_id.as_deref(), Some("dQw4w9WgXcQ"));
        let args = build_ytdlp_args(&yt.canonical_url, None, Some(AudioFormat::Opus));
        assert!(args.contains(&"opus".to_string()));

        let mut adblock = AdblockEngine::new();
        adblock.load_filter_list(
            "||doubleclick.net^\n||ads.example.com^$third-party\n@@||good.ads.example.com^\n0.0.0.0 tracker.evil.net\nexample.org##.banner-ad",
        );
        assert!(adblock.should_block("https://doubleclick.net/js", "news.com", RequestKind::Script));
        assert!(!adblock.should_block("https://good.ads.example.com/a.js", "news.com", RequestKind::Script));
        assert!(adblock.should_block("https://tracker.evil.net/p", "news.com", RequestKind::Xhr));
        adblock.set_site_blocking_enabled("news.com", false);
        assert!(!adblock.should_block("https://doubleclick.net/js", "news.com", RequestKind::Script));
        assert_eq!(adblock.cosmetic_selectors_for("example.org"), vec![".banner-ad"]);

        let rss_xml = r#"<rss><channel><item><title>Show.S01E05.1080p</title><guid>ep5</guid><enclosure url="magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567&amp;dn=ep5" length="1024"/></item></channel></rss>"#;
        let items = parse_feed(rss_xml).unwrap();
        let mut sub = FeedSubscription::new("https://feed.example/rss", "My Show");
        sub.rules.push(WatchRule {
            name: "1080p".to_string(),
            include_keywords: vec!["Show".to_string()],
            exclude_keywords: vec!["CAM".to_string()],
            preferred_quality: Some("1080p".to_string()),
            enabled: true,
        });
        assert_eq!(sub.poll_items(&items).len(), 1);
        assert_eq!(sub.poll_items(&items).len(), 0); // deduplicated

        let hash_file = tmp_path("movie_stub.mkv");
        fs::write(&hash_file, vec![0x11u8; 128 * 1024]).unwrap();
        let (sz, hex) = compute_opensubtitles_hash(&hash_file).unwrap();
        assert_eq!(sz, 128 * 1024);
        assert_eq!(hex.len(), 16);
        let _ = fs::remove_file(&hash_file);

        let cues = parse_srt("1\n00:00:01,500 --> 00:00:04,000\nNamaste Bynox!\n");
        assert_eq!(cues.len(), 1);
        assert_eq!(cues[0].start_ms, 1500);
        assert_eq!(cues[0].text, "Namaste Bynox!");

        let mut cands = vec![
            SubtitleCandidate {
                provider: "subdl".into(),
                language: "en".into(),
                release_name: "other".into(),
                download_url: "https://a".into(),
                hash_matched: false,
                download_count: 1000,
            },
            SubtitleCandidate {
                provider: "opensubtitles".into(),
                language: "hi".into(),
                release_name: "Big.Buck.Bunny.1080p".into(),
                download_url: "https://b".into(),
                hash_matched: true,
                download_count: 500,
            },
        ];
        let ranked = rank_subtitles(&mut cands, "Big.Buck.Bunny.1080p.mkv", &["hi".into(), "en".into()]);
        assert_eq!(ranked[0].language, "hi");

        let mut job = DebridJob::new(1, DebridProvider::RealDebrid, "magnet:?xt=...");
        job.mark_caching(45);
        assert_eq!(job.state, DebridJobState::Caching { progress_pct: 45 });

        let src = SearchSource {
            id: "s1".into(),
            name: "Public".into(),
            search_url_template: "https://idx.example/s?q={query}".into(),
            categories: vec!["video".into()],
            enabled: true,
        };
        assert_eq!(src.build_query_url("big buck"), "https://idx.example/s?q=big+buck");
        let merged = merge_and_rank_results(
            vec![
                SearchResult {
                    source_id: "s1".into(),
                    title: "Big Buck Bunny 1080p".into(),
                    info_hash: Some("AAAA".into()),
                    magnet_or_url: "m1".into(),
                    size_bytes: 100,
                    seeders: 10,
                    leechers: 2,
                    category: "video".into(),
                },
                SearchResult {
                    source_id: "s2".into(),
                    title: "Big Buck Bunny 1080p".into(),
                    info_hash: Some("aaaa".into()),
                    magnet_or_url: "m2".into(),
                    size_bytes: 100,
                    seeders: 90,
                    leechers: 1,
                    category: "video".into(),
                },
            ],
            "Big Buck Bunny",
        );
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].seeders, 90);
    }

    #[test]
    fn policy_backup_and_ffi_roundtrip() {
        let mut policy = TransferPolicy::default();
        policy.wifi_only = true;
        policy.schedule = ScheduleWindow {
            enabled: true,
            start_minute: 23 * 60,
            end_minute: 6 * 60,
        };
        let night_wifi = DeviceState {
            on_wifi: true,
            on_cellular: false,
            is_charging: true,
            battery_pct: 80,
            free_storage_bytes: 2 * 1024 * 1024 * 1024,
            minute_of_day: 23 * 60 + 30,
        };
        assert!(policy.evaluate_gate(night_wifi, 1024).is_ok());

        let mut engine = BynoxEngine::new();
        let id = engine
            .add_task("http://example.com/file.zip", "/tmp/file.zip", None)
            .unwrap();
        engine.update_speed_limit(id, 512 * 1024).unwrap();
        let backup = engine.export_backup();
        assert!(backup.contains("\"secretsIncluded\":false"));

        let mut engine2 = BynoxEngine::new();
        assert_eq!(engine2.restore_backup(&backup).unwrap(), 1);
        assert_eq!(engine2.task(id).unwrap().speed_limit_bytes_per_sec, 512 * 1024);

        let pong = handle_command_json(r#"{"op":"ping"}"#);
        assert!(pong.contains("\"ok\":true"));
        let added = handle_command_json(r#"{"op":"addTask","url":"https://youtu.be/abc123"}"#);
        assert!(added.contains("\"ok\":true"));
        let snap = handle_command_json(r#"{"op":"snapshot"}"#);
        assert!(snap.contains("filterPills"));
    }

    #[test]
    fn multi_net_nzb_and_categories() {
        use crate::categories::{resolve_output_path, DownloadCategory};
        use crate::multi_net::{
            tune_stream_count, AllowancePeriod, ChunkPlanner, DataAllowance, DayTimeSchedule,
            SlowModeConfig,
        };
        use crate::nzb::parse_nzb;
        use std::path::Path;

        let mut planner = ChunkPlanner::new(1024 * 1024, 2, true);
        let c1 = planner.claim_next("wifi").unwrap();
        let c2 = planner.claim_next("usb").unwrap();
        assert_ne!(c1.index, c2.index);
        assert!(planner.mark_completed(c1.index, "wifi"));
        assert!(planner.mark_completed(c2.index, "usb"));
        while let Some(c) = planner.claim_next("wifi") {
            planner.mark_completed(c.index, "wifi");
            if planner.all_completed() {
                break;
            }
        }
        assert!(planner.all_completed());

        assert_eq!(tune_stream_count(4, 1500, 1000, 0.0, 1, 8), 5);
        assert_eq!(tune_stream_count(4, 1000, 1000, 0.5, 1, 8), 3);

        let slow = SlowModeConfig {
            enabled: true,
            limit_bytes_per_sec: 256 * 1024,
        };
        assert_eq!(slow.effective_limit(0), 256 * 1024);
        assert_eq!(slow.effective_limit(1024 * 1024), 256 * 1024);

        let mut allowance = DataAllowance {
            enabled: true,
            period: AllowancePeriod::Daily,
            limit_bytes: 1000,
            used_bytes: 800,
        };
        assert!(allowance.can_transfer(200));
        assert!(!allowance.can_transfer(201));
        allowance.record(200);
        assert_eq!(allowance.remaining(), 0);

        let sched = DayTimeSchedule {
            enabled: true,
            days_mask: 0b0000_0001, // Monday only
            start_minute: 23 * 60,
            end_minute: 6 * 60,
        };
        assert!(sched.allows(0, 23 * 60 + 15));
        assert!(sched.allows(0, 5 * 60));
        assert!(!sched.allows(1, 23 * 60 + 15));

        let nzb_xml = r#"<?xml version="1.0"?><nzb><file subject='Release "demo.mkv" (1/2)'><groups><group>alt.binaries.test</group></groups><segments><segment bytes="512" number="2">id2@news</segment><segment bytes="1024" number="1">id1@news</segment></segments></file></nzb>"#;
        let doc = parse_nzb(nzb_xml).unwrap();
        assert_eq!(doc.files.len(), 1);
        assert_eq!(doc.files[0].filename, "demo.mkv");
        assert_eq!(doc.files[0].segments[0].number, 1);
        assert_eq!(doc.total_bytes, 1536);

        assert_eq!(DownloadCategory::from_filename("movie.mkv"), DownloadCategory::Videos);
        assert_eq!(DownloadCategory::from_filename("setup.exe"), DownloadCategory::Programs);
        let out = resolve_output_path(Path::new("Downloads"), "song.mp3", true);
        assert_eq!(out, Path::new("Downloads").join("Music").join("song.mp3"));
    }
}
