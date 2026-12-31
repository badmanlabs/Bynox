# Building Bynox Rust Core for Android

## Prerequisites (on your dev machine or GitHub Actions CI)
1. **Rust Android targets:**
   ```bash
   rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android
   ```
2. **Android NDK** (via Android Studio SDK Manager → SDK Tools → NDK Side by side)
3. **`cargo-ndk`:**
   ```bash
   cargo install cargo-ndk
   ```

## Build `.so` Libraries
From `/bynox`:
```bash
cargo ndk -t arm64-v8a -t armeabi-v7a -t x86_64 \
  -o ../app/src/main/jniLibs \
  build --release -p bynox-core
```

## Wire into Jetpack Compose (`MainActivity.kt`)
Copy [BynoxNative.kt](./BynoxNative.kt) into your Android app and connect your existing callbacks:
- `onTogglePlayPause = { BynoxNative.togglePauseOrRetry(task.id) }`
- `onChangeLink = { newLink -> BynoxNative.updateTaskLink(task.id, newLink) }`
- `onChangeSpeedLimit = { limit -> BynoxNative.updateSpeedLimit(task.id, limit) }`

## Enabling Full Network / Torrent / Adblock Crates
When `crates.io` access is enabled, replace `crates/bynox-core/Cargo.toml` dependencies with [Cargo.android.toml.example](./Cargo.android.toml.example) to add:
- **HTTPS / HTTP2 / SOCKS5** via `reqwest` + `rustls`
- **Full BitTorrent DHT/Peer engine** via `librqbit`
- **Full EasyList / Procedural CSS ad-blocker** via `adblock` (`adblock-rust`)
- **HLS AES-128 decryption** via `aes` + `cbc`
- **MP3 encoding** via `mp3lame-sys`
