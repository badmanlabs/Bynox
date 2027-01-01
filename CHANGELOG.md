# Changelog

All notable changes to Bynox are documented in this file.

## [0.3.6] — 2027-01-01

### Fixed
- **Release APK Crash Fix:** Disabled AGP 9.x partial R8/resource optimization (`optimization.enable = false`) in `app/build.gradle.kts` so signed release builds ship full, unobfuscated bytecode and resources matching working `v0.3.2` debug builds while keeping RSA-2048 v1/v2/v3 release signing.
- **Startup & Runtime Safety Guards:** Wrapped `installSplashScreen()`, `window.setBackgroundDrawableResource()`, `applyWebViewDarkMode()`, and `BynoxNative.isLoaded` (`Throwable`) in safe fallbacks, and guarded `RetroSegmentedProgressBar` `Canvas` against zero/negative dimensions.
- **Local Crash Logger:** Added a lightweight one-time uncaught exception handler writing stack traces to app-private `filesDir/last_crash.txt`, with a conditional **Share last crash log** / **Clear log** option in **Settings → About** (shown only if a crash occurred).
- **Upgrade Metadata:** Bumped `versionCode` to `2` and `versionName` to `0.3.6`.

## [0.3.5] — 2027-01-01

### Fixed
- **Release Compatibility & Signing:** Enabled APK Signature Schemes **v1, v2, and v3** in `app/build.gradle.kts` for universal Android installer compatibility.
- **R8 JNI Safety:** Added explicit keep rules for `BynoxNative` and native JNI methods in `app/src/main/keepRules/rules.keep`.

## [0.3.4] — 2027-01-01

### Changed
- **Signed Release Build:** Enabled RSA-2048 release keystore signing via encrypted GitHub Actions secrets (`BYNOX_KEYSTORE_BASE64`, `BYNOX_KEYSTORE_PASSWORD`, `BYNOX_KEY_ALIAS`, `BYNOX_KEY_PASSWORD`) so published APKs (`Bynox-v0.3.4-release-signed.apk`) install directly on Android devices.
- Added `*.jks` and `*.keystore` to `.gitignore`.

## [0.3.3] — 2027-01-01

### Fixed
- **Browser Chrome & Dark-Mode WebView:** Collapsed the Browser header into a slim single-row URL pill (`Back` • URL pill • `Shield` • `Reload`) + merged chip sub-row (`Blocked`, `GPC`, `Grab page`), hid the redundant `BYNOX` brand/speed bar on the Browser tab, added a `2dp` loading bar, and enabled dark-mode WebView styling (`isAlgorithmicDarkeningAllowed` on API 33+, `forceDark` on API 29–32, matching theme background + transparent-body fallback) so pages don't leave jarring white seams.
- **Retro Segmented Progress Bar (`RetroSegmentedProgressBar`):** Rebuilt into a tall chunky capsule (`30dp` on cards / `16` blocks, `38dp` on details / `18` blocks) with a thick crisp white (`#FFFFFF`) rounded border, recessed dark-navy track, and 3D glossy top-sheen vertical blocks color-coded by state (lime-green gloss downloading, amber-orange gloss paused, red gloss failed, cyan gloss completed/seeding).
- **Filter Row & HUD Card Padding:** Tightened `BynoxTransferCard` padding and `FilterPill` spacing/padding so `PAUSED 0` no longer clips on narrow viewports.
- **Notification Progress & Controls:** Upgraded `DownloadService` foreground notification with determinate `setProgress(100, percent, false)` (indeterminate only when size is unknown), live speed/ETA/byte-ratio readout, **Pause / Cancel** actions, non-ongoing **Paused** notification with **Resume / Cancel**, and **Completed** notification.
- **Release APK Packaging & Naming:** Switched `.github/workflows/android-build.yml` from `assembleDebug` (`debug`) to `assembleRelease` with optional env-driven keystore signing (`app/build.gradle.kts`): publishes `Bynox-<tag>-release-signed.apk` when signing secrets are set, or honestly labeled `Bynox-<tag>-unsigned-alpha.apk` when unsigned.

## [0.3.2] — 2027-01-01

### Added
- **Retro Mode (Optional HUD Theme):** Added a `Retro Mode` toggle in **Settings → Appearance** (default OFF), persisted in `SharedPreferences` and included in JSON backup export/import (backward-compatible with existing backups). Switches the app shell, cards, filter pills, buttons, navigation bar, and top speed meter to a cohesive recessed dark navy/slate HUD (plus light-slate HUD variant) with crisp framing borders and `JetBrains Mono` (`tnum`) readouts while keeping the default OLED + Cyan/Rose theme untouched.
- **Stateful Segmented Progress Bar (`RetroSegmentedProgressBar`):** Added discrete chunk/block progress bars with clean gaps on transfer cards (24 segments) and `TransferDetailScreen` (32 segments) when Retro Mode is active, color-coded by transfer state: Lime-Green (`DOWNLOADING`), Orange/Amber (`PAUSED`), Red (`ERROR`), and calm Cyan (`COMPLETED` / `SEEDING`).

## [0.3.1] — 2026-12-31

### Added
- **Typography (`app/src/main/res/font/`):** Bundled static **Inter** (Regular, Medium, SemiBold, Bold) for UI text and **JetBrains Mono** (Regular, Medium, SemiBold, Bold, `tnum`) for speeds, file sizes, percentages, counts, and ETAs. Included SIL OFL-1.1 license notices in `licenses/`.
- **Import Backup (JSON):** Added full backup import flow alongside Export Backup in Settings, using `OpenDocument`, `Dispatchers.IO` background parsing, schema validation (`app`, `version`, `tasks`, URL schemes, bounds clamping), graceful cancellation handling, and Snackbar feedback. Added **Save File** (`CreateDocument`) option to the Export Backup dialog.
- **Per-Transfer Diagnostics & Pre-Start Guards:** Added `TransferDiagnostic` classification (`EXPIRED_LINK`, `STORAGE_ERROR`, `SCOPED_STORAGE`, `NETWORK_OFFLINE`, `WAITING_WIFI`, `WAITING_CHARGING`, `RETRYING`, `HTTP_ERROR`), actionable `errorHint` banners on `TransferDetailScreen`, diagnostic badges on transfer cards, retry count tracking, real elapsed/average speed calculation, live ETA (`formatEta`), and pre-start offline / Wi-Fi / charging / storage checks.
- **Empty State Quick Actions:** Added **Paste URL** and **Import Torrent** actions to the Transfers empty state.

### Changed
- **Cold-Start OLED Splash Screen:** Added `androidx.core:core-splashscreen:1.0.1` and pure-black (`#000000`) `Theme.Bynox` / `Theme.Bynox.Starting` window & splash themes across API 26+, API 27+, and API 31+ (`values/`, `values-v27/`, `values-v31/`) to prevent white startup flashes.
- **OLED Theme & Accent Contrast:** Softened OLED surface/text tokens to reduce halation, added `onAccentContainer` and `onLime` contrast tokens, darkened Light mode accent values to meet WCAG AA contrast, and set **Cyan** as default accent alongside **Rose** as recommended high-contrast presets.
- **UI Polish:** Added horizontal scroll end padding and subtle edge fade on the Transfers filter pill row so `Paused` is never clipped; made the top speed meter contextual (hidden on Settings); renamed `Global Privacy Control (Sec-GPC)` to `Global Privacy Control (GPC)` while keeping `Sec-GPC: 1` details in the subtitle.
- **Backup Format & Persistence:** Expanded Export Backup JSON to preserve `accent`, `rssFeeds`, `allowlistedHosts`, `blockPopups`, `sendGpcHeader`, `maxConnections`, `boostMobileLimitMb`, and task metadata while remaining secret-free. Persisted `totalBytes`, `diagnostic`, `errorHint`, and `retryCount` across restarts.
- **Docs:** Updated `README.md` to honestly reflect the current alpha/WIP state (`v0.3` / `desktop-v*` tags), native desktop layout, and bundled font licenses.

### Fixed
- Captured partial file length before deletion on HTTP `416` completion in `DownloadService.kt`.
