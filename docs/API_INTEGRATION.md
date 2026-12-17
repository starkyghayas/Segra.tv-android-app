# API integration

This document lists only endpoints and media URLs that were checked directly
on 2026-12-17. No endpoint is invented. Requests use HTTPS with a custom user
agent (`SagraTV-Android/1.0 (+https://segra.tv)`), a 25 second timeout and
Rustls certificate validation through `ureq`.

## Verified endpoints

### 1. Public video list

```
GET https://segra.tv/api/videos
200 application/json
```

Returns a JSON array. Observed fields:

```json
{
  "id": "7611339b-077c-450d-9eb0-edee17904faa",
  "user_id": "6b16ab54-acbe-4d5b-949e-3467ee1d66d9",
  "title": "This Guy.",
  "description": "",
  "duration": 55,
  "created_at": "2026-12-17T06:35:36.621916+00:00",
  "updated_at": "2026-12-17T06:37:09.175+00:00",
  "game_id": 388285,
  "privacy": "public",
  "no_game": false,
  "nano_id": "RYPlzmHDeOLi",
  "slug": "this-guy",
  "game_exe_path": null,
  "profiles": {
    "username": "Hade",
    "avatar_url": "https://cdn.segra.tv/avatars/6b16ab54-acbe-4d5b-949e-3467ee1d66d9/240fb4ae2a2d.jpg"
  },
  "likes_count": [{ "count": 0 }],
  "comments_count": [{ "count": 0 }]
}
```

- Response size on 2026-12-17: about 1.3 MB, 2,356 public clips.
- Query parameters `limit`, `page`, `search`, `q`, `sort` and `feed` had no
  effect. Pagination and search are done in the app.
- The API returns public clips only. The app drops rows without `id` or
  `user_id`.

### 2. Videos of one creator

```
GET https://segra.tv/api/videos?userId=<uuid>
200 application/json
```

Returns only the public clips of that `user_id` (checked with two different
creators: 180 rows, all with the requested `user_id`).

### 3. Single video

```
GET https://segra.tv/api/videos/<uuid>
200 application/json
```

One video object with the same fields as above. Nano-id lookups
(`/api/videos/<nano_id>`) return `404`, so the app uses the UUID.

### 4. Game catalog

```
GET https://segra.tv/api/games
200 application/json
```

```json
{ "games": [ { "name": "#BLUD", "igdb": { "id": 117500, "name": "#Blud", "cover_image_id": "co9oug" } } ] }
```

`games[].name` is shown in the UI. `games[].igdb.id` maps to the `game_id`
field of a video.

### 5. Thumbnail

```
GET https://cdn.segra.tv/thumbnails/<user_id>/<video_id>.jpg
200 image/jpeg
```

Verified: `Content-Length: 67140`, `Accept-Ranges: bytes`.

### 6. Video stream

```
GET https://cdn.segra.tv/videos/<user_id>/<video_id>.mp4
200 video/mp4
```

Verified: `Content-Length: 103879278`, `Accept-Ranges: bytes`. The app hands
this HTTPS URL to Media3 ExoPlayer. ExoPlayer streams with HTTP range requests;
the file is never loaded fully into memory.

### 7. Share page

```
https://segra.tv/video/<nano_id>
```

Returns the public clip page (HTML). The app shares this link with the system
share sheet and never renders it in a WebView.

### 8. GitHub (recorder release info)

```
GET https://api.github.com/repos/Segergren/Segra/releases/latest
GET https://api.github.com/repos/Segergren/Segra
```

Used on the Download screen for the Windows installer version, size, date and
repository star/fork counts.

## Endpoints checked and not used

| Path | Result |
| --- | --- |
| `https://segra.tv/api/clips` | 404 |
| `https://segra.tv/api/health` | 404 |
| `https://segra.tv/api/videos/<nano_id>` | 404 |
| `https://segra.tv/api/video/<id>` | 404 HTML page |
| `https://segra.tv/api/profiles/<user_id>` | 404 HTML page |
| `https://segra.tv/api/user/<username>` | 404 HTML page |

## Not available for third-party integration

- Account login, signup, token refresh and logout. The desktop docs say
  Supabase sessions are used inside the Segra desktop app; no public OAuth
  client or API documentation for third-party clients was found.
- Upload, like, comment, follow, favorites sync, notifications and content
  reporting. No documented remote write API exists.
- Profile bio, follower counts, total views and profile views. No profile
  endpoint exists in the public API.

The desktop app's WebSocket (`ws://localhost:44030`) and content server
(`http://localhost:2222`) are local process interfaces on the user's Windows
PC. They are not remote services and are not used by the Android app.

## Error handling

The core crate maps HTTP failures to short messages: 401 (not signed in), 403
(access denied), 404 (not found), 429 (too many requests), 5xx (server error)
and IO/transport failures ("no connection"). The UI shows the message with a
Retry button. Failed image downloads are skipped without blocking the feed.
