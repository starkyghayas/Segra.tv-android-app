# Known limitations

1. **No device test yet.** The APK is built on GitHub Actions but has not been
   installed or run on a phone, tablet or emulator. UI layout, scrolling,
   image decoding and ExoPlayer playback are unverified at runtime.
2. **The request describes a video-sharing platform; segra.tv is a clip host
   for the Segra desktop recorder.** The public API only exposes public clips,
   the game catalog and CDN media. The app therefore delivers a native viewer:
   feed, search, game catalog, creator clip list, favorites, watch history and
   playback. Account, upload, like, comment, follow, notifications and profile
   statistics are blocked by backend access (see `FEATURE_MATRIX.md`).
3. **No signed-in features.** There is no documented public auth flow. The app
   is guest-only. Nothing is faked and no hidden buttons exist for blocked
   features.
4. **Library is local only.** Favorites, watch history, recent searches and
   settings live in one SQLite database on the device and are not synced.
5. **No download manager.** Clips stream directly in ExoPlayer. Saving files
   to MediaStore and offline playback are not implemented.
6. **Search is local.** The API ignores search parameters, so the app loads
   the public clip list (about 1.3 MB) and filters it on the device.
7. **Player scope.** Play/pause, seek, fullscreen, fit, loop, PiP, system
   volume, audio focus and headphone-disconnect handling are in place. Speed
   menu, track/quality selection (single MP4 only), brightness gesture,
   double-tap seek, screen lock and resume-at-position are not.
8. **Release artifacts are unsigned.** Signing credentials were not available.
   The debug APK is installable; release APKs and the AAB need a signing key
   before distribution.
9. **Android TV, 16 KB pages and accessibility.** No TV/D-pad layout was built.
   16 KB page alignment was not verified. Screen-reader labels and system font
   scaling are not implemented in the Slint UI.
10. **No `cargo fmt`/`clippy` gate in CI.** CI runs the Rust core unit tests
    and the Android build. Formatting and lint were not enforced.
11. **Slint renderer choice.** The Android build uses Slint's
    `backend-android-activity-06` backend with Skia. If a Slint API mismatch
    appears, the CI log of the "Build debug APKs, release APKs and AAB" step
    shows the exact compiler message.
