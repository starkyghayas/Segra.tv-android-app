# QA report

Date: 2026-12-17
Commit tested: `18b3816` (`main`)
CI run: https://github.com/starkyghayas/Segra.tv-android-app/actions/runs/50105357006

## Executed and passed

| Check | Result |
| --- | --- |
| `cargo test --manifest-path rust/Cargo.toml -p segra-core` | Passed: 22 tests, 0 failed (run 50105357006, job `rust-tests`). |
| Rust Android build (`cargo ndk` via Gradle `cargoBuild`) | Passed for `arm64-v8a`, `armeabi-v7a`, `x86_64`, `x86` (log shows "Building" for all four targets). |
| Slint UI compilation (`cargo build` of `sagra-app`) | Passed. |
| Java compile of `PlayerActivity` (`compileReleaseJavaWithJavac`) | Passed. |
| Android Lint vital for release (`lintVitalRelease`) | Passed. |
| `./gradlew assembleDebug assembleRelease bundleRelease` | Passed: `BUILD SUCCESSFUL in 13m 35s`. |
| Artifact uploads | Passed: `sagra-tv-debug-apk` (94,387,924 bytes zip), `sagra-tv-release-apk` (89,569,825 bytes zip), `sagra-tv-release-aab` (38,650,478 bytes zip). |

Core tests cover: game catalog parsing, video JSON parsing and URL building
(thumbnail, stream, share), video filtering by query/game/sort, duration and
date formatting, count/size formatting, release/repo parsing, SQLite favorites,
watch history dedupe/clear, recent-search limit/clear, settings roundtrip and
migration idempotence.

## Defects found during this cycle and fixed

1. `VecModel` / `slint::Image` are UI-thread-only. The first build failed with
   `E0277` (not `Send`/`Sync`). Fixed by keeping the decoded image cache and
   Slint models in UI-thread thread-local storage; worker threads send only
   pixel buffers through the event loop.
2. `ModelRc` implements `Model` for `Rc`, not `Arc`. Second build failed with
   `Arc<VecModel<..>>: Model is not satisfied`. Fixed by using `Rc<VecModel>`.
3. SQLite ordering test failed because search rows written in the same second
   had identical timestamps. Fixed with nanosecond timestamps and `rowid`
   tie-breaks.
4. Original API-guessing was avoided: `segra.tv/api/videos` was verified with
   live requests before it was used.

## Verified during development (live requests, 2026-12-17)

- `GET https://segra.tv/api/videos` → 200, JSON array, 2,356 clips.
- `GET https://segra.tv/api/videos?userId=<uuid>` → 200, filtered by user.
- `GET https://segra.tv/api/videos/<uuid>` → 200 single video object.
- `GET https://segra.tv/api/games` → 200 game catalog with IGDB ids.
- Thumbnail JPEG and MP4 stream on `cdn.segra.tv` → 200 with `Accept-Ranges`.
- Clip page `https://segra.tv/video/<nano_id>` → 200.
- `api/clips`, `api/health`, `api/profiles/...`, `api/user/...` → 404 (not
  used).

## Not executed

No test below was run, because this environment has no Android device,
emulator, Android SDK/NDK, Java, Gradle or Rust toolchain. Do not treat these
as passed:

- Install and launch of the APK on a device or emulator.
- Rust tests on the host outside CI (run in CI only).
- `cargo fmt --check`, `cargo clippy`.
- Android instrumentation tests, native UI tests, accessibility tests.
- Playback tests (first frame, buffering, rotation, PiP, audio focus,
  headphone disconnect, network loss).
- Search, favorite and history interaction tests on a device.
- Database migration from an older installed version (only fresh and
  idempotent in-memory migration were tested).
- Offline behavior, process-death recovery, memory leak detection, battery
  and performance profiling.
- Device compatibility matrix (phones, tablets, foldables, TV, Chromebooks,
  16 KB page size).

## First things to check on a device

1. App starts and shows the Home skeleton, then clip cards with thumbnails.
2. Tapping a card opens the ExoPlayer screen and the clip plays with sound.
3. Back from the player returns to the list without a crash.
4. Save toggles a clip and Library shows it; reopening the app keeps it.
5. Discover search finds clips by title and creator; Games tab lists games;
   tapping a game filters Home.
6. Creator row opens the creator overlay and lists that creator's clips.
7. Rotate the phone during playback: playback should continue.
8. Press Home during playback to check Picture-in-Picture.
