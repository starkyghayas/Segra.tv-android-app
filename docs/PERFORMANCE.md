# Performance notes

**No on-device benchmark was run.** There is no Android device, emulator or
Android toolchain on the development machine. The targets below are design
goals, not measured results.

## Implemented design measures

| Area | Measure |
| --- | --- |
| Startup | Network calls run on background threads; the UI draws before data arrives and shows skeleton cards. |
| Networking | `ureq` with connection reuse inside one request; 25 s API timeout; 20 s image timeout; 8 MB image size cap. |
| No main-thread network | All HTTP and image decoding run on spawned threads or the 3-worker image pool. |
| Images | JPEG/PNG/GIF decoded off the UI thread, resized to 420×320 (thumbnails) or 120×120 (avatars) before upload to Slint. In-memory cache capped at 160 images, then cleared. |
| Image data saver | Thumbnail and avatar loading can be turned off in More; the choice is stored in SQLite. |
| Feed | `/api/videos` is fetched once per refresh and filtered/sorted in memory. Only 12 cards are built at first; "Load more" adds 12. Older image jobs are discarded by a generation counter. |
| Player | One `PlayerActivity` and one ExoPlayer instance. The player is released in `onStop`/`onDestroy`; PiP is supported. ExoPlayer handles adaptive buffering and hardware decoding itself. |
| Media memory | Video is streamed with range requests and never loaded into memory. |
| Storage | SQLite with prepared statements; watch history capped at 100 rows and recent searches at 8 rows. No schema work per frame. |
| Build | Release Rust profile: `opt-level = "s"`, thin LTO, symbols stripped. |

## Not measured / not verified

- Cold start time (target in the request: below 2 s).
- Time to first video frame (target: below 1.5 s).
- Scroll frame rate on 60/90/120 Hz displays.
- Memory, battery and network data usage.
- 16 KB page size compatibility of the native libraries.

To measure these, install the debug APK from the CI artifact on a device and
use `adb shell am start -W`, Android Studio Profiler / Perfetto, and
`adb shell dumpsys meminfo tv.sagra.android`.
