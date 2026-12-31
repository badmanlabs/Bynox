# Bynox Rust Core Engine

**Bynox**'s modular, zero-dependency Rust core engine (`std` only) powers fast downloads, torrent/magnet metadata parsing, stream analysis, ad-blocking, RSS watch rules, subtitle fingerprinting, debrid workflows, and backup/policy enforcement.

## Architecture Map

| Feature Area | Bynox Rust Module | Implemented Now | Optional Full-Network Crates |
|---|---|---|---|
| **HTTP File Downloader** | `crates/bynox-core/src/http_dl.rs` | Multi-segment Range HTTP/1.1 downloads, redirects, RFC 5987 `Content-Disposition`, `.bynox.part` pause/resume sidecar, token-bucket speed limit, link swap/relink, share-host detection | `reqwest` + `rustls` (HTTPS/HTTP2/SOCKS5) |
| **Torrents & Magnets** | `crates/bynox-core/src/torrent.rs` | Magnet parser (`btih`/`btmh`, trackers, `ws=` web seeds, `so=` select-only), Bencode `.torrent` decoder, selective file priority ordering, sequential streaming piece planner, peer/rate limits | `librqbit` 9.1.0 |
| **HLS / DASH Streams** | `crates/bynox-core/src/streams.rs` | `.m3u8` master/media parser (`EXT-X-KEY` AES-128 info, `EXT-X-MAP`, VOD/live), `.mpd` XML parser, preferred audio language selector | `roxmltree`, `aes`, `cbc` |
| **Video & Photo Sites** | `crates/bynox-core/src/media.rs` | Platform classifier & ID extraction (YouTube, Instagram, X/Twitter, TikTok, Bluesky, Pinterest, Tumblr, Flickr), MP3/M4A/Opus audio options, `yt-dlp` arg builder | `yt-dlp` + `mp3lame-sys` |
| **Ad-blocking Browser** | `crates/bynox-core/src/filters.rs` | EasyList / hosts / `@@` exceptions / `$third-party` / request-type / `##cosmetic` selectors, per-site allowlist toggle, popup & GPC flags | `adblock` (`adblock-rust`) |
| **RSS Auto-Download** | `crates/bynox-core/src/rss.rs` | RSS 2.0 (`<item>`) + Atom (`<entry>`) parser, watch rules (include/exclude/quality), GUID deduplication | Background scheduler worker |
| **Subtitles** | `crates/bynox-core/src/subtitles.rs` | OpenSubtitles 64 KB fingerprint hasher, SRT cue parser, hash/language/release ranking scorer | OpenSubtitles.com API client |
| **Torrent Search** | `crates/bynox-core/src/search.rs` | Multi-source URL template builder, infohash deduplication, seeder/relevance ranker | Provider feed fetch |
| **Debrid** | `crates/bynox-core/src/debrid.rs` | Real-Debrid, AllDebrid, Premiumize, TorBox, Offcloud config + job state machine | HTTPS API calls |
| **Policy / Boost / Backup / Stats** | `policy.rs`, `storage.rs` | Midnight-wrap schedule, Wi-Fi/charging/battery/storage gates, Boost Mode dual-network mobile budget, secret-free Backup/Restore JSON, weekly stats | Android ConnectivityManager |
| **Android Bridge (JNI/FFI)** | `ffi.rs`, `android/bynox-bridge/` | Panic-safe `bynox_handle_command_json` C-ABI (`{"ok":true,...}`), Kotlin wrapper `BynoxNative.kt` | `cargo-ndk` + `jni` |

## Run Tests & Live Demo

```bash
cargo test
cargo run -p bynox-cli -- demo
```

Android `.so` build instructions: [android/bynox-bridge/BUILD_ANDROID.md](android/bynox-bridge/BUILD_ANDROID.md)

## License

`GPL-3.0-or-later`
