# Feature compatibility matrix

Checked on 2026-12-17 against https://segra.tv/, https://docs.segra.tv/ and the
public segra.tv API. The public API of segra.tv allows **browsing public
clips** and reading the **game catalog**. It does not expose a documented
remote API for accounts, uploads, likes, comments, follows or notifications.
The desktop app's WebSocket/HTTP API on `localhost:44030`/`2222` is a local
interface to the Windows recorder, not a remote platform backend, and is not
used by this Android app.

Status values:

- **Implemented and verified** – code exists and the real backend response was
  checked during development.
- **Implemented, not tested on a device** – code exists and compiles in CI, but
  the APK has not been run on a phone or emulator in this environment.
- **Blocked by backend access** – no documented, authorized public API exists.
- **Not implemented** – technically possible but outside this delivery.
- **Unsupported by platform** – cannot work as described.

## Backend services

| Service | Status | Evidence / reason |
| --- | --- | --- |
| Public video feed | Verified and supported | `GET https://segra.tv/api/videos` returns a JSON array of public clips (2,356 rows on 2026-12-17). |
| Videos of one creator | Verified and supported | `GET https://segra.tv/api/videos?userId=<uuid>` returns only that creator's public clips (checked: 180 rows for one user, one `user_id`). |
| Single video by id | Verified and supported | `GET https://segra.tv/api/videos/<uuid>` returns one video. Nano id lookups return 404, so the app uses the UUID. |
| Game catalog | Verified and supported | `GET https://segra.tv/api/games` returns `games[].name` and `games[].igdb.id`, mapped to `game_id` on clips. |
| Video thumbnails | Verified and supported | `https://cdn.segra.tv/thumbnails/<user_id>/<video_id>.jpg` returns `200 image/jpeg`. |
| Video streams (MP4) | Verified and supported | `https://cdn.segra.tv/videos/<user_id>/<video_id>.mp4` returns `200 video/mp4` with `Accept-Ranges: bytes`. |
| Share page URL | Verified and supported | `https://segra.tv/video/<nano_id>` returns `200 text/html`. |
| Search (server side) | Not available | The videos endpoint ignores query parameters (`search`, `q`, `page`, `limit`, `sort` all returned the same 2,356 rows). The app searches locally over the loaded public list. |
| HLS / DASH / quality levels | Not available | Only a single MP4 per clip was found. |
| Authentication | Blocked by backend access | The site uses Supabase sessions for the desktop app according to the docs. No public OAuth/OIDC client, PKCE redirect or documented token endpoint for third-party clients exists. |
| User profile statistics | Blocked by backend access | No documented profile endpoint. The app only shows username, avatar and public clips taken from video rows. |
| Upload | Blocked by backend access | No documented upload API or token flow. The desktop app's internal upload code is not a public integration contract. |
| Like / unlike, comments, replies | Blocked by backend access | No documented public write endpoints or auth scopes. |
| Favorites, followers, following (remote) | Blocked by backend access | No documented endpoints. Local favorites are stored on the device only. |
| Notifications | Blocked by backend access | No documented endpoint. |
| Report content | Blocked by backend access | No documented endpoint. |

## Application features

| Area | Feature | Status | Notes |
| --- | --- | --- | --- |
| Architecture | Native Rust UI (Slint), no WebView | Implemented and verified in source/build | Kotlin is not used; one small Java class hosts Media3 ExoPlayer. |
| Architecture | Rust core with unit tests | Implemented and verified | Runs in GitHub Actions (`cargo test -p segra-core`). |
| Architecture | SQLite local storage | Implemented and verified | Favorites, history, recent searches, settings; migration test in CI. |
| Navigation | Home, Discover, Library, Download, More tabs | Implemented, not tested on a device | 5 real tabs. Upload and Profile tabs are omitted because their backend is blocked. |
| Navigation | Predictive back | Not implemented | The player uses the system back button; the creator overlay has its own Back button. |
| Home | Latest / Popular / Oldest feed from real clips | Implemented, not tested on a device | Sorted locally from `/api/videos`. |
| Home | Game filter | Implemented, not tested on a device | Set from the Discover → Games list. |
| Home | Pagination | Implemented, not tested on a device | "Load more clips" adds 12 clips per tap. No infinite scroll trigger. |
| Home | Pull-to-refresh | Not implemented | Refresh button in the top bar. |
| Home | Thumbnail loading and caching | Implemented, not tested on a device | 3 worker threads, in-memory cache capped at 160 decoded images. |
| Home | Skeleton loading and error/empty states | Implemented, not tested on a device | |
| Home | Autoplay previews / data saver | Not implemented | Clips play on tap. Thumbnail/avatar loading can be switched off in More. |
| Player | Hardware-accelerated Media3 ExoPlayer playback | Implemented, not tested on a device | `PlayerActivity` (Java), MP4 over HTTPS. |
| Player | Play/pause, seek bar, fullscreen, aspect fit | Implemented, not tested on a device | Media3 `PlayerView` controls and immersive mode. |
| Player | Picture-in-Picture | Implemented, not tested on a device | Starts on Home press while playing (Android 8+). |
| Player | Loop, audio focus, headphone disconnect | Implemented, not tested on a device | `REPEAT_MODE_ONE`, `setAudioAttributes(..., true)`, `setHandleAudioBecomingNoisy(true)`. |
| Player | Quality selection / ABR | Unsupported by platform | Single MP4 per clip; no HLS/DASH or quality list exposed. |
| Player | Playback speed UI, brightness gesture, double-tap seek, screen lock, resume position | Not implemented | |
| Player | Rotation handling | Implemented, not tested on a device | `configChanges` keeps the activity and player alive. |
| Discover | Clip search (title, description, creator, game) | Implemented, not tested on a device | Local, case-insensitive, first 60 results shown. |
| Discover | Game search and game filter | Implemented, not tested on a device | Live catalog from `/api/games`. |
| Discover | Recent searches, clear history | Implemented, not tested on a device | SQLite, max 8 entries. |
| Discover | Server-side search suggestions | Blocked by backend access | No search endpoint. |
| Creator | Creator screen with avatar, username, public clips | Implemented, not tested on a device | Uses `?userId=` filter. Follower counts and bio are not available. |
| Interactions | Save / remove favorite | Implemented, not tested on a device | Local SQLite only. |
| Interactions | Share clip link (system share sheet) | Implemented, not tested on a device | |
| Interactions | Copy clip link | Implemented, not tested on a device | Handler exists; no button in the current UI. |
| Interactions | Like, comment, follow, report | Blocked by backend access | |
| Library | Favorites list, watch history, clear history | Implemented, not tested on a device | Local data clearly labelled as not synced. |
| Library | Downloads / offline playback | Not implemented | Streaming only. Public MP4 files allow byte-range requests, but a download manager with MediaStore was not built. |
| Upload | Media picker, metadata, progress, background upload | Blocked by backend access | |
| Auth | Login, registration, logout, token storage | Blocked by backend access | Guest browsing only. |
| Settings | Thumbnail and avatar toggles, clear image cache, links, version | Implemented, not tested on a device | Stored in SQLite. |
| Settings | Theme modes, reduced motion, content language | Not implemented | Fixed OLED-friendly dark theme per design spec. |
| Settings | System font scaling | Not implemented | Slint uses fixed logical pixel sizes. |
| Branding | SVG logo variants, wordmark, PNG store icon, adaptive/monochrome icons, notification icon | Implemented and verified in files | `branding/` and `app/src/main/res/`. Splash uses the Android 12+ adaptive icon on the dark window background. |
| Devices | arm64-v8a, armeabi-v7a, x86_64, x86 | Built in CI | Per-ABI and universal APKs, plus AAB. |
| Devices | Android TV / Google TV D-pad interface | Not implemented | Phone/tablet layout only. |
| Devices | Tablets, foldables, multi-window, cutouts | Partially supported | Responsive width, `shortEdges` cutout mode, resizeable by default; not tested. |
| Devices | 16 KB page size compatibility | Not verified | NDK output alignment was not checked on a 16 KB page device. |
| Build | Debug APKs, release APKs (unsigned), AAB | Built in CI | Release artifacts are unsigned; see `docs/INSTALL.md` for signing. |
