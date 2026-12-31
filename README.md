# Bynox

A dark-themed, open-source download manager for **Android**, **Windows**, and **Linux** — powered by a **Rust core engine** (`rust/bynox-core`) and **Kotlin / Jetpack Compose** UI.

## What's Inside

- **Android App (`app/`)**
  - **Transfers tab:** Dark Material 3 UI, `FilterPill` categories, multi-select batch actions, `TransferDetailScreen`, persistent task queue across restarts
  - **HTTP Background Service (`DownloadService.kt`):** Foreground `dataSync` service with **HTTP `Range` pause/resume**, live **speed limit throttling**, **Wi-Fi-only gate**, Scoped Storage safe partial files (`filesDir/partial/`)
  - **Share & Magnet Intents:** Open `magnet:` links and share URLs from YouTube, Instagram, X, Chrome straight into Bynox
  - **Search & RSS Feeds tab:** Multi-source search launcher (Internet Archive, GitHub, Linux Tracker, Nyaa, OpenSubtitles) + RSS watch rules with quality filters
  - **Built-in Ad-Blocking Browser tab:** Real Android `WebView` with ad/tracker blocking, per-site shield toggle, popup blocking, `Sec-GPC: 1` header, and floating media/stream grabber for `.m3u8`/`.mpd`/`.mp4`/`.apk`/`.zip`/`magnet:`
  - **Settings tab:** Wi-Fi-only, Charging-only, Boost Mode (Wi-Fi + mobile data cap), default speed limit, Theme selector (OLED/Dim/Light), Adblock/GPC toggles, **secret-free JSON backup export & share**
  - **Safe Rust JNI Bridge (`BynoxNative.kt` + `app/src/main/cpp/bynox_jni.c`):** Loads `libbynox_core.so` + `libbynox_jni.so` when bundled, gracefully degrades otherwise
- **Rust Core Engine (`rust/bynox-core` + `rust/bynox-cli`)**
  - Multi-segment HTTP Range downloader + `.bynox.part` sidecar + token-bucket limiter + link relink
  - Magnet URI & Bencode `.torrent` parser + selective file priority + streaming piece planner
  - HLS (`.m3u8`) & DASH (`.mpd`) parsers + audio language selector
  - Video/Photo platform classifier & `yt-dlp` command builder
  - EasyList/hosts/cosmetic Adblock engine, RSS 2.0/Atom parser, OpenSubtitles 64 KB fingerprint hasher, SRT cue parser, Debrid state machine, multi-source search ranker, policy/schedule gates, backup/restore JSON, weekly stats

## Running Rust Core Locally

```bash
cd rust
cargo test
cargo run -p bynox-cli -- demo
```

## Building Android APK

Push to GitHub — [`.github/workflows/android-build.yml`](.github/workflows/android-build.yml) automatically runs `cargo test`, cross-compiles `libbynox_core.so` + `libbynox_jni.so` for `arm64-v8a`, `armeabi-v7a`, and `x86_64`, builds `app-debug.apk`, and uploads it as a downloadable artifact.

To wire live `librqbit`, `reqwest`/`rustls`, `adblock-rust`, `aes`/`cbc`, and `mp3lame-sys` on a machine with `crates.io` access, see [`rust/android/bynox-bridge/Cargo.android.toml.example`](rust/android/bynox-bridge/Cargo.android.toml.example).

## License

`GPL-3.0-or-later` — open source, no ads, no analytics, no account required.
