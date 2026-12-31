<p align="center">
  <img src="assets/bynox-banner.png" alt="Bynox — Multi-Network Bandwidth Aggregation Downloader" width="100%" />
</p>

# Bynox

A dark-themed, open-source download manager for **Android**, **Windows**, **Linux**, and **macOS** — powered by a modular **Rust core engine** (`rust/bynox-core`).

## What's Inside

### Desktop App — Windows / Linux / macOS (`rust/crates/bynox-desktop` + `desktop/browser-extension`)
- **Multi-Network Bandwidth Aggregation:** Combine Wi-Fi, Ethernet, USB tethered phone, and VPN adapters in parallel (`curl.exe --interface <ip>` socket binding on Windows), enable/disable adapters mid-download, custom adapter names & colors, dynamic chunk queue, tail-chunk racing (hedging), adaptive stream tuning, and per-network speed limits
- **Browser Integration:** Manifest V3 extension (`desktop/browser-extension/`) for Chrome, Edge, Brave, and Firefox capturing downloads & right-click links with authenticated Cookie/Referer/UA headers, excluded domains, and min-file-size filter
- **Download Management:** Multi-connection HTTP/HTTPS Range pause & resume across restarts, expired link swap (relink), queue ordering & max concurrency, bulk actions, auto category folders (`Videos`, `Music`, `Documents`, `Archives`, `Programs`, `Torrents`), magnet / `.torrent` / Usenet `.nzb` parsing
- **Bandwidth Controls & Scheduler:** Global & per-network speed limits, one-click **Slow Mode** for calls/streaming, Daily/Weekly/Monthly data allowances, and day-of-week + time-window scheduler
- **Windows Build:** [`.github/workflows/windows-build.yml`](.github/workflows/windows-build.yml) builds standalone `Bynox.exe` and `Bynox-Windows-x64.zip` (with `browser-extension/`) automatically on `desktop-v*` tags

### Android App (`app/`)
- **Transfers tab:** Dark Material 3 UI, `FilterPill` categories, multi-select batch actions, `TransferDetailScreen`, system Back navigation (`BackHandler`), persistent task queue across restarts
- **Background Service (`DownloadService.kt`):** Foreground `dataSync` service with HTTP `Range` pause/resume, live speed-limit throttling, Wi-Fi-only gate, and Scoped Storage safe partial files
- **Search & RSS Feeds, Settings & Backup, Ad-blocking Browser:** Multi-source search launcher, RSS watch rules, Boost Mode, OLED/Dim/Light theme selector, secret-free JSON backup, and WebView ad/tracker blocker with `.m3u8`/`.mpd`/`.mp4` stream grabber
- **Rust JNI Bridge:** `BynoxNative.kt` + `app/src/main/cpp/bynox_jni.c` (`libbynox_core.so` + `libbynox_jni.so` for `arm64-v8a`, `armeabi-v7a`, `x86_64`)

### Rust Core Engine (`rust/bynox-core` + `rust/bynox-cli`)
- Multi-segment HTTP Range downloader, `.bynox.part` sidecar, token-bucket limiter, link relink
- Multi-network adapter discovery, weighted chunk queue + hedging, adaptive stream tuning, data allowances, day/time scheduler, Slow Mode
- Magnet & Bencode `.torrent` parser, Usenet `.nzb` linear-time parser, category organizer
- HLS (`.m3u8`) & DASH (`.mpd`) parsers, video/photo platform classifier, ad-block filter engine, RSS 2.0/Atom parser, OpenSubtitles 64 KB hasher, SRT cue parser, debrid state machine, multi-source search ranker, secret-free backup JSON

## Running Locally

```bash
cd rust
cargo test
cargo run -p bynox-cli -- demo
cargo run -p bynox-desktop
```

## License

`GPL-3.0-or-later` — open source, no ads, no analytics, no account required.
