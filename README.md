# Sagra.tv for Android

Native Android client for [segra.tv](https://segra.tv/), written in Rust with
[Slint](https://slint.dev/) and Android Media3 ExoPlayer. No WebView, no
HTML/JavaScript UI. The package is `tv.sagra.android`, app name **Sagra.tv**.
This is an independent client and is not affiliated with Segra.

![Sagra.tv logo](branding/icon-rounded-512.png)

## What the app does

- **Home** – feed of real public clips from `https://segra.tv/api/videos`,
  sortable by Latest / Popular / Oldest, filterable by game, with thumbnail
  cards, duration, creator, game, likes, comments and date. "Load more" adds
  12 clips at a time.
- **Discover** – search clips by title, description, creator or game; search
  the live game catalog from `https://segra.tv/api/games`; tap a game to filter
  the Home feed; recent searches saved on the device.
- **Player** – tapping a clip opens a full-screen hardware-accelerated Media3
  ExoPlayer activity (play/pause, seek, immersive mode, fit, loop,
  Picture-in-Picture, audio focus, headphone-disconnect handling, orientation
  without restart).
- **Creator view** – username, avatar and public clips of a creator, loaded
  with the verified `?userId=` filter.
- **Library** – local favorites and watch history, stored in SQLite, with
  remove/clear actions.
- **Download** – latest Windows recorder release info from GitHub and links to
  the recorder download, changelog, Discord, supporters, privacy and terms.
- **More** – thumbnail/avatar data toggles, clear image cache, links, version.

All data comes from the verified public segra.tv API and GitHub API. See
[docs/FEATURE_MATRIX.md](docs/FEATURE_MATRIX.md) for what is supported and
what is blocked by missing public backend APIs, and
[docs/LIMITATIONS.md](docs/LIMITATIONS.md) for known gaps.

## Architecture

```
Segra.tv-android-app/
├── app/                      Android Gradle module (NativeActivity + PlayerActivity)
│   └── src/main/java/tv/sagra/android/PlayerActivity.java
├── rust/
│   ├── core/                 segra-core: HTTP, parsing, filtering, formatting, SQLite store
│   ├── app/                  sagra-app: Slint UI (ui/app.slint), JNI bridge, image pool
│   └── Cargo.toml
├── branding/                 SVG logos, wordmark, rendered PNG icons, render script
├── docs/                     feature matrix, API notes, QA, performance, limitations, install
├── scripts/                  build-android.sh and build-android.ps1
└── .github/workflows/build.yml
```

- `rust/core` has no Android dependencies. It holds the verified API URLs,
  JSON parsing, search/filter/sort logic, formatting and a SQLite store
  (rusqlite, bundled) with schema migrations. Host unit tests cover parsing,
  filtering, formatting and storage.
- `rust/app` renders the UI natively with Slint (Skia renderer via
  `backend-android-activity-06`). It decodes thumbnails and avatars on a small
  worker pool, caches them in memory, keeps state on background threads and
  crosses JNI only for browser links, share sheet, clipboard, file directory
  and starting `PlayerActivity`.
- `app` packages `libsagra_app.so` for `arm64-v8a`, `armeabi-v7a`, `x86_64`
  and `x86` with Gradle ABI splits (per-ABI + universal APKs).

## Build and CI

Push to `main`. GitHub Actions runs:

1. `rust-tests`: `cargo test --manifest-path rust/Cargo.toml -p segra-core`
2. `build`: JDK 17, Rust Android targets, `cargo-ndk` 4.1.2, Android NDK,
   then `./gradlew assembleDebug assembleRelease bundleRelease`

Artifacts:

- `sagra-tv-debug-apk` – installable debug APKs (universal + 4 ABIs)
- `sagra-tv-release-apk` – unsigned release APKs
- `sagra-tv-release-aab` – unsigned App Bundle

Local build: use `scripts/build-android.sh` or `scripts/build-android.ps1`.
Details and signing instructions are in [docs/INSTALL.md](docs/INSTALL.md).

## Verification status

- Verified during development: all HTTP endpoints, media URLs and response
  shapes listed in [docs/API_INTEGRATION.md](docs/API_INTEGRATION.md); core
  logic tests in CI; APK/AAB build in CI.
- Not verified: the app has not been installed or run on a device or emulator.
  The player, UI interaction and visual layout need a device check.
- No on-device performance benchmark was run; the app has no download manager,
  account features, upload, likes, comments or follows (see the matrix).
