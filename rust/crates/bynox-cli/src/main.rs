use std::env;
use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use bynox_core::debrid::{DebridJob, DebridProvider};
use bynox_core::ffi::handle_command_json;
use bynox_core::filters::{AdblockEngine, RequestKind};
use bynox_core::http_dl::{download_http, DownloadOptions, SpeedLimiter};
use bynox_core::media::{build_ytdlp_args, classify_media_url};
use bynox_core::policy::{DeviceState, ScheduleWindow, TransferPolicy};
use bynox_core::rss::{parse_feed, FeedSubscription, WatchRule};
use bynox_core::streams::{parse_dash, parse_hls, select_best_audio_lang, HlsPlaylist};
use bynox_core::subtitles::{compute_opensubtitles_hash, parse_srt};
use bynox_core::torrent::{MagnetLink, TorrentMetadata};
use bynox_core::{AudioFormat, BynoxEngine};

fn print_usage() {
    println!(
        "Bynox CLI v0.1.0 (Rust Core Engine)\n\
         Usage:\n\
           bynox demo\n\
           bynox download <http-url> <output-path> [connections] [limit-kbps]\n\
           bynox inspect-magnet <magnet-uri>\n\
           bynox inspect-torrent <path-to.torrent>\n\
           bynox inspect-stream <path-to.m3u8|path-to.mpd>\n\
           bynox inspect-media <url>\n\
           bynox hash-subtitle <video-file>\n\
           bynox parse-rss <feed.xml>\n\
           bynox adblock-check <rules.txt> <request-url> <page-host>"
    );
}

fn run_demo() -> Result<(), String> {
    println!("=== Bynox Rust Core Live Demo ===");

    // 1. Real local multi-segment HTTP download
    let payload: Vec<u8> = (0..(256 * 1024)).map(|i| (i % 253) as u8).collect();
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let server_data = payload.clone();
    thread::spawn(move || {
        for _ in 0..8 {
            let Ok((mut stream, _)) = listener.accept() else { break };
            let data = server_data.clone();
            thread::spawn(move || {
                let mut buf = [0u8; 2048];
                let n = stream.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                if req.starts_with("HEAD ") {
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
                        data.len()
                    );
                    let _ = stream.write_all(resp.as_bytes());
                    return;
                }
                if let Some(range) = req
                    .lines()
                    .find(|l| l.to_ascii_lowercase().starts_with("range:"))
                    .and_then(|l| l.split("bytes=").nth(1))
                {
                    let (a, b) = range.trim().split_once('-').unwrap_or(("0", ""));
                    let start = a.parse::<usize>().unwrap_or(0);
                    let end = b.parse::<usize>().unwrap_or(data.len() - 1).min(data.len() - 1);
                    let slice = &data[start..=end];
                    let hdr = format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {start}-{end}/{}\r\nConnection: close\r\n\r\n",
                        slice.len(),
                        data.len()
                    );
                    let _ = stream.write_all(hdr.as_bytes());
                    let _ = stream.write_all(slice);
                }
            });
        }
    });

    let url = format!("http://127.0.0.1:{port}/bynox_demo.bin");
    let out = std::env::temp_dir().join("bynox_demo_output.bin");
    let mut engine = BynoxEngine::new();
    let id = engine
        .add_task(&url, out.to_string_lossy().to_string(), Some("Demo Archive".into()))
        .map_err(|e| e.to_string())?;
    let report = engine
        .run_http_task(id, None)
        .map_err(|e| e.to_string())?;
    let verified = fs::read(&out).map_err(|e| e.to_string())? == payload;
    let _ = fs::remove_file(&out);
    println!(
        "[HTTP] Downloaded {} bytes in {} segment(s), {} ms, byte-exact={verified}",
        report.total_bytes, report.segments_used, report.elapsed_ms
    );

    // 2. Magnet + Web Seed + selective file download
    let magnet = MagnetLink::parse(
        "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567&dn=Big+Buck+Bunny&ws=https%3A%2F%2Fcdn.example%2Fbbb.mp4&so=0,2",
    )
    .map_err(|e| e.to_string())?;
    println!(
        "[Torrent] Magnet '{}' | hash={} | web_seeds={} | selected_files={:?}",
        magnet.display_name.unwrap_or_default(),
        &magnet.info_hash[..12],
        magnet.web_seeds.len(),
        magnet.select_only
    );

    // 3. Video / Photo classification + yt-dlp audio command
    let media = classify_media_url("https://www.instagram.com/reel/C8xDemo123/");
    let ytdlp_args = build_ytdlp_args(&media.canonical_url, None, Some(AudioFormat::M4a));
    println!(
        "[Media] Platform={} | id={:?} | photo_support={} | yt-dlp={}",
        media.platform.as_str(),
        media.media_id,
        media.supports_photos,
        ytdlp_args.join(" ")
    );

    // 4. HLS audio language selection
    let m3u8 = "#EXTM3U\n#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"a\",NAME=\"Hindi\",LANGUAGE=\"hi\",URI=\"hi.m3u8\"\n#EXT-X-STREAM-INF:BANDWIDTH=3000000,RESOLUTION=1920x1080,AUDIO=\"a\"\n1080p.m3u8";
    if let HlsPlaylist::Master { variants, audio_renditions } =
        parse_hls(m3u8, Some("https://stream.example/master.m3u8")).map_err(|e| e.to_string())?
    {
        let aud = select_best_audio_lang(&audio_renditions, "hi").map(|a| a.name.as_str()).unwrap_or("-");
        println!(
            "[Streams] Top variant={:?}p | selected audio={aud} | url={}",
            variants[0].height, variants[0].uri
        );
    }

    // 5. Adblock engine
    let mut adblock = AdblockEngine::new();
    let count = adblock.load_filter_list("||doubleclick.net^\n@@||safe.doubleclick.net^\nexample.com##.promo");
    let blocked = adblock.should_block("https://doubleclick.net/ad.js", "example.com", RequestKind::Script);
    println!("[Adblock] Loaded {count} rules | blocked doubleclick={blocked} | selectors={:?}", adblock.cosmetic_selectors_for("example.com"));

    // 6. RSS auto-download rule
    let feed_xml = r#"<rss><channel><item><title>Series.S02E01.1080p</title><guid>s2e1</guid><enclosure url="https://dl.example/s2e1.mkv" length="4096"/></item></channel></rss>"#;
    let items = parse_feed(feed_xml).map_err(|e| e.to_string())?;
    let mut sub = FeedSubscription::new("https://rss.example/feed", "Series");
    sub.rules.push(WatchRule {
        name: "1080p rule".into(),
        include_keywords: vec!["Series".into()],
        exclude_keywords: vec![],
        preferred_quality: Some("1080p".into()),
        enabled: true,
    });
    let matched = sub.poll_items(&items);
    println!("[RSS] Matched {} new item(s) | first={}", matched.len(), matched[0].title);

    // 7. Subtitle cue parser + Debrid + Policy + Backup + FFI
    let cues = parse_srt("1\n00:00:02,000 --> 00:00:05,000\nBynox Rust Engine Ready!\n");
    let mut job = DebridJob::new(1, DebridProvider::RealDebrid, "magnet:?xt=...");
    job.mark_caching(70);
    let mut policy = TransferPolicy::default();
    policy.wifi_only = true;
    policy.schedule = ScheduleWindow { enabled: true, start_minute: 22 * 60, end_minute: 7 * 60 };
    let gate = policy.evaluate_gate(
        DeviceState {
            on_wifi: true,
            on_cellular: false,
            is_charging: false,
            battery_pct: 60,
            free_storage_bytes: 4 * 1024 * 1024 * 1024,
            minute_of_day: 23 * 60,
        },
        1024,
    );
    let backup = engine.export_backup();
    let ffi_ping = handle_command_json(r#"{"op":"ping"}"#);
    println!("[Subtitles] Parsed {} cue(s): '{}'", cues.len(), cues[0].text);
    println!("[Debrid] Provider={} | state={:?}", job.provider.as_str(), job.state);
    println!("[Policy] Night Wi-Fi gate allowed={}", gate.is_ok());
    println!("[Backup] Exported {} bytes (secretsIncluded=false)", backup.len());
    println!("[FFI] {ffi_ping}");

    Ok(())
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        print_usage();
        return;
    }

    let result: Result<(), String> = match args[1].as_str() {
        "demo" => run_demo(),
        "download" => {
            if args.len() < 4 {
                Err("usage: bynox download <http-url> <output-path> [connections] [limit-kbps]".into())
            } else {
                let url = &args[2];
                let out = Path::new(&args[3]);
                let conns = args.get(4).and_then(|s| s.parse::<u8>().ok()).unwrap_or(4);
                let limit_bps = args
                    .get(5)
                    .and_then(|s| s.parse::<u64>().ok())
                    .map(|kb| kb * 1024)
                    .unwrap_or(0);
                let opts = DownloadOptions {
                    connections: conns,
                    speed_limit_bytes_per_sec: limit_bps,
                    resume: true,
                    timeout: Duration::from_secs(30),
                };
                download_http(
                    url,
                    out,
                    &opts,
                    SpeedLimiter::new(limit_bps),
                    Arc::new(AtomicBool::new(false)),
                    None,
                )
                .map(|r| {
                    println!(
                        "Done: {} ({} bytes, {} segments, resumed={}, {} ms)",
                        r.output_path.display(),
                        r.total_bytes,
                        r.segments_used,
                        r.resumed,
                        r.elapsed_ms
                    );
                })
                .map_err(|e| e.to_string())
            }
        }
        "inspect-magnet" => {
            if args.len() < 3 {
                Err("usage: bynox inspect-magnet <magnet-uri>".into())
            } else {
                MagnetLink::parse(&args[2])
                    .map(|m| println!("{m:#?}"))
                    .map_err(|e| e.to_string())
            }
        }
        "inspect-torrent" => {
            if args.len() < 3 {
                Err("usage: bynox inspect-torrent <file.torrent>".into())
            } else {
                fs::read(&args[2])
                    .map_err(|e| e.to_string())
                    .and_then(|b| TorrentMetadata::from_bencode(&b).map_err(|e| e.to_string()))
                    .map(|m| println!("{m:#?}"))
            }
        }
        "inspect-stream" => {
            if args.len() < 3 {
                Err("usage: bynox inspect-stream <playlist.m3u8|manifest.mpd>".into())
            } else {
                let text = fs::read_to_string(&args[2]).map_err(|e| e.to_string());
                text.and_then(|t| {
                    if args[2].ends_with(".mpd") || t.contains("<MPD") {
                        parse_dash(&t).map(|d| println!("{d:#?}")).map_err(|e| e.to_string())
                    } else {
                        parse_hls(&t, None).map(|h| println!("{h:#?}")).map_err(|e| e.to_string())
                    }
                })
            }
        }
        "inspect-media" => {
            if args.len() < 3 {
                Err("usage: bynox inspect-media <url>".into())
            } else {
                let info = classify_media_url(&args[2]);
                println!("{info:#?}");
                Ok(())
            }
        }
        "hash-subtitle" => {
            if args.len() < 3 {
                Err("usage: bynox hash-subtitle <video-file>".into())
            } else {
                compute_opensubtitles_hash(Path::new(&args[2]))
                    .map(|(size, hash)| println!("size={size} opensubtitles_hash={hash}"))
                    .map_err(|e| e.to_string())
            }
        }
        "parse-rss" => {
            if args.len() < 3 {
                Err("usage: bynox parse-rss <feed.xml>".into())
            } else {
                fs::read_to_string(&args[2])
                    .map_err(|e| e.to_string())
                    .and_then(|xml| parse_feed(&xml).map_err(|e| e.to_string()))
                    .map(|items| println!("{items:#?}"))
            }
        }
        "adblock-check" => {
            if args.len() < 5 {
                Err("usage: bynox adblock-check <rules.txt> <request-url> <page-host>".into())
            } else {
                let rules = fs::read_to_string(&args[2]).map_err(|e| e.to_string());
                rules.map(|r| {
                    let mut engine = AdblockEngine::new();
                    let n = engine.load_filter_list(&r);
                    let blocked = engine.should_block(&args[3], &args[4], RequestKind::Script);
                    println!("rules={n} blocked={blocked}");
                })
            }
        }
        _ => {
            print_usage();
            Ok(())
        }
    };

    if let Err(err) = result {
        eprintln!("Error: {err}");
        std::process::exit(1);
    }
}
