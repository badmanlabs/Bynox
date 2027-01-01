<p align="center">
  <img src="assets/bynox-banner.png" alt="Bynox — Multi-Network Bandwidth Aggregation Downloader" width="100%" />
</p>

# Bynox

> **Status:** Active Alpha / WIP — Android releases use `v0.3` / `v*` tags; Windows native releases use `desktop-v*` tags.

An open-source download manager for **Android**, **Windows**, **Linux**, and **macOS** — powered by a modular **Rust core engine** (`rust/bynox-core`).

## What's Inside

### Desktop App — Windows / Linux / macOS (`rust/desktop-native` + `desktop/browser-extension`)
- **Native Windows GUI (`rust/desktop-native`):** Built with `eframe`/`egui` featuring OLED, Dim, and Light themes + 6 accent colors, embedded Bynox icon, chunk heatmap, and Inno Setup installer + portable bundle
- **Multi-Network Bandwidth Aggregation:** Combine Wi-Fi, Ethernet, USB tethered phone, and VPN adapters in parallel (`curl.exe --interface <ip>` socket binding on Windows), enable/disable adapters mid-download, custom adapter names & colors, dynamic chunk queue, tail-chunk racing (hedging), adaptive stream tuning, and per-network speed limits
- **Browser Integration:** Manifest V3 extension (`desktop/browser-extension/`) for Chrome, Edge, Brave, and Firefox capturing downloads & right-click links with authenticated Cookie/Referer/UA headers, excluded domains, and min-file-size filter
- **Download Management:** Multi-connection HTTP/HTTPS Range pause & resume across restarts, expired link swap (relink), queue ordering & max concurrency, bulk actions, auto category folders (`Videos`, `Music`, `Documents`, `Archives`, `Programs`, `Torrents`), magnet / `.torrent` / Usenet `.nzb` parsing
- **Bandwidth Controls & Scheduler:** Global & per-network speed limits, one-click **Slow Mode** for calls/streaming, Daily/Weekly/Monthly data allowances, and day-of-week + time-window scheduler
- **Windows Releases:** [`.github/workflows/windows-build.yml`](.github/workflows/windows-build.yml) builds `Bynox-Setup-*-x64.exe`, `Bynox-Windows-x64.zip` (with `browser-extension/`), and standalone `Bynox.exe` automatically on `desktop-v*` tags
- *Note:* `rust/crates/bynox-desktop` is an earlier prototype kept for reference.

### Android App (`app/`)
- **Transfers UI:** OLED-first Material 3 UI (`#000000` pure-black background with glare-free surfaces), `Inter` UI typography and `JetBrains Mono` tabular numerals (`tnum`) for jitter-free speeds, sizes, percentages, and ETAs, dark cold-start splash screen (`Theme.SplashScreen`), edge-faded filter pills (`All`, `Downloading`, `Seeding`, `Paused`), quick-action empty state (`Paste URL` / `Import Torrent`), multi-select batch actions, and `TransferDetailScreen` with live ETA & diagnostic hints
- **Background Service (`DownloadService.kt`):** Foreground `dataSync` service with HTTP `Range` pause/resume, live speed-limit throttling, pre-start network/Wi-Fi/charging/storage guards, HTTP/Scoped Storage error diagnostics, and app-private partial files
- **Search & RSS Feeds, Settings & Backup, Ad-blocking Browser:** Multi-source search launcher, RSS watch rules, Boost Mode, OLED/Dim/Light themes + 6 contrast-checked accent colors (Cyan & Rose recommended), toggleable **Retro Mode** HUD with stateful segmented progress bars (`RetroSegmentedProgressBar`), **Export & Import Backup (JSON)** with schema validation on `Dispatchers.IO`, Global Privacy Control (`GPC`), and WebView ad/tracker blocker with `.m3u8`/`.mpd`/`.mp4` stream grabber
- **Rust JNI Bridge:** `BynoxNative.kt` + `app/src/main/cpp/bynox_jni.c` (`libbynox_core.so` + `libbynox_jni.so` for `arm64-v8a`, `armeabi-v7a`, `x86_64`)
- **Android CI Releases:** [`.github/workflows/android-build.yml`](.github/workflows/android-build.yml) builds `assembleRelease` on `v*` tags — publishing `Bynox-<tag>-release-signed.apk` when `BYNOX_KEYSTORE_BASE64`, `BYNOX_KEYSTORE_PASSWORD`, `BYNOX_KEY_ALIAS`, and `BYNOX_KEY_PASSWORD` secrets are configured, or honestly labeled `Bynox-<tag>-unsigned-alpha.apk` otherwise (no debug mislabeling or fake signatures)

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
```

## License & Third-Party Fonts

- Source code: `GPL-3.0-or-later` — open source, no ads, no analytics, no account required.
- Bundled static fonts in `app/src/main/res/font/`: **Inter** ([`licenses/OFL-Inter.txt`](licenses/OFL-Inter.txt)) and **JetBrains Mono** ([`licenses/OFL-JetBrainsMono.txt`](licenses/OFL-JetBrainsMono.txt)), both licensed under the **SIL Open Font License 1.1**.
