//! Platform-independent logic for the Sagra.tv Android app.
//!
//! This crate talks to the verified public segra.tv API and the GitHub API,
//! parses the responses, filters videos and games, and keeps local data
//! (favorites, watch history, recent searches, settings) in SQLite.
//! It has no Android dependencies, so it can be tested on any host.

use std::io::Read;
use std::time::Duration;

use serde::{Deserialize, Serialize};

pub mod store;

pub use store::Store;

// ---------- Links ----------

pub const SITE_URL: &str = "https://segra.tv/";
pub const GAMES_PAGE_URL: &str = "https://segra.tv/games";
pub const DOWNLOAD_PAGE_URL: &str = "https://segra.tv/download";
pub const PRIVACY_URL: &str = "https://segra.tv/privacy";
pub const TERMS_URL: &str = "https://segra.tv/terms";
pub const SUPPORTERS_URL: &str = "https://segra.tv/supporters";
pub const STATUS_URL: &str = "https://status.segra.tv/";
pub const GITHUB_REPO_URL: &str = "https://github.com/Segergren/Segra";
pub const GITHUB_RELEASES_URL: &str = "https://github.com/Segergren/Segra/releases";
pub const DISCORD_URL: &str = "https://discord.gg/6JbPTS9weF";
pub const FALLBACK_WINDOWS_DOWNLOAD_URL: &str =
    "https://github.com/Segergren/Segra/releases/latest/download/Segra-win-Setup.exe";

// ---------- Endpoints (verified public API of segra.tv) ----------

pub const GAMES_API_URL: &str = "https://segra.tv/api/games";
pub const VIDEOS_API_URL: &str = "https://segra.tv/api/videos";
pub const CDN_BASE_URL: &str = "https://cdn.segra.tv";
pub const SITE_VIDEO_BASE_URL: &str = "https://segra.tv/video";
pub const GITHUB_REPO_API_URL: &str = "https://api.github.com/repos/Segergren/Segra";
pub const GITHUB_RELEASE_API_URL: &str =
    "https://api.github.com/repos/Segergren/Segra/releases/latest";

pub const USER_AGENT: &str = "SagraTV-Android/1.0 (+https://segra.tv)";

/// Maximum number of game rows the UI renders at once.
pub const MAX_SEARCH_RESULTS: usize = 100;
/// Maximum number of decoded image bytes accepted from the network.
const MAX_IMAGE_BYTES: u64 = 8 * 1024 * 1024;

// ---------- HTTP ----------

/// Fetch a URL as text with a timeout and a proper user agent.
pub fn http_get(url: &str) -> Result<String, String> {
    let response = ureq::get(url)
        .set("User-Agent", USER_AGENT)
        .set("Accept", "application/json")
        .timeout(Duration::from_secs(25))
        .call()
        .map_err(|error| friendly_error(&error))?;
    response
        .into_string()
        .map_err(|error| format!("read error: {error}"))
}

/// Download binary content (for example a JPEG thumbnail) with a size cap.
pub fn http_get_bytes(url: &str) -> Result<Vec<u8>, String> {
    let response = ureq::get(url)
        .set("User-Agent", USER_AGENT)
        .timeout(Duration::from_secs(20))
        .call()
        .map_err(|error| friendly_error(&error))?;
    let mut bytes = Vec::new();
    response
        .into_reader()
        .take(MAX_IMAGE_BYTES)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("read error: {error}"))?;
    if bytes.is_empty() {
        return Err("empty response".to_string());
    }
    Ok(bytes)
}

fn friendly_error(error: &ureq::Error) -> String {
    match error {
        ureq::Error::Status(401, _) => "not signed in (401)".to_string(),
        ureq::Error::Status(403, _) => "access denied (403)".to_string(),
        ureq::Error::Status(404, _) => "not found (404)".to_string(),
        ureq::Error::Status(429, _) => "too many requests, try again soon (429)".to_string(),
        ureq::Error::Status(code, _) if *code >= 500 => {
            format!("server error ({code}), try again soon")
        }
        ureq::Error::Status(code, _) => format!("server said no ({code})"),
        ureq::Error::Transport(transport) => {
            if transport.kind() == ureq::ErrorKind::Io {
                "no connection".to_string()
            } else {
                format!("network error: {transport}")
            }
        }
    }
}

// ---------- Games ----------

#[derive(Debug, Deserialize)]
struct GamesPayload {
    games: Vec<GameEntry>,
}

#[derive(Debug, Deserialize)]
struct GameEntry {
    #[serde(default)]
    name: String,
    #[serde(default)]
    igdb: Option<IgdbEntry>,
}

#[derive(Debug, Deserialize)]
struct IgdbEntry {
    #[serde(default)]
    id: Option<i64>,
}

/// A game in the verified segra.tv game catalog.
#[derive(Debug, Clone, PartialEq)]
pub struct Game {
    pub name: String,
    pub igdb_id: Option<i64>,
}

/// Parse the segra.tv games API response into the full game catalog.
pub fn parse_games_catalog(json: &str) -> Result<Vec<Game>, String> {
    let payload: GamesPayload =
        serde_json::from_str(json).map_err(|error| format!("bad games data: {error}"))?;
    let mut games: Vec<Game> = payload
        .games
        .into_iter()
        .filter_map(|entry| {
            let name = entry.name.trim().to_string();
            if name.is_empty() {
                return None;
            }
            Some(Game {
                name,
                igdb_id: entry.igdb.and_then(|igdb| igdb.id),
            })
        })
        .collect();
    games.sort_by_key(|game| game.name.to_lowercase());
    Ok(games)
}

/// Parse the segra.tv games API response into a sorted list of game names.
pub fn parse_games(json: &str) -> Result<Vec<String>, String> {
    let mut names: Vec<String> = parse_games_catalog(json)?
        .into_iter()
        .map(|game| game.name)
        .collect();
    names.sort_by_key(|name| name.to_lowercase());
    Ok(names)
}

/// Download and parse the full game catalog from segra.tv.
pub fn fetch_games_catalog() -> Result<Vec<Game>, String> {
    let json = http_get(GAMES_API_URL)?;
    parse_games_catalog(&json)
}

/// Download and parse the game names from segra.tv.
pub fn fetch_games() -> Result<Vec<String>, String> {
    fetch_games_catalog().map(|games| games.into_iter().map(|game| game.name).collect())
}

/// Filter the games list (case-insensitive substring match).
///
/// Returns the first `limit` matches and the total number of matches.
pub fn search_games(games: &[String], query: &str, limit: usize) -> (Vec<String>, usize) {
    let needle = query.trim().to_lowercase();
    let mut results = Vec::new();
    let mut total = 0usize;
    for name in games {
        if needle.is_empty() || name.to_lowercase().contains(&needle) {
            total += 1;
            if results.len() < limit {
                results.push(name.clone());
            }
        }
    }
    (results, total)
}

// ---------- Videos ----------

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct Profile {
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub avatar_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct CountRow {
    #[serde(default)]
    pub count: u64,
}

/// A public video (clip) from `https://segra.tv/api/videos`.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct Video {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub user_id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub duration: u64,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub game_id: Option<i64>,
    #[serde(default)]
    pub privacy: String,
    #[serde(default)]
    pub no_game: bool,
    #[serde(default)]
    pub nano_id: String,
    #[serde(default)]
    pub slug: String,
    #[serde(default)]
    pub profiles: Option<Profile>,
    #[serde(default)]
    pub likes_count: Vec<CountRow>,
    #[serde(default)]
    pub comments_count: Vec<CountRow>,
}

impl Video {
    pub fn username(&self) -> &str {
        self.profiles
            .as_ref()
            .map(|profile| profile.username.as_str())
            .filter(|name| !name.is_empty())
            .unwrap_or("Unknown creator")
    }

    pub fn avatar_url(&self) -> String {
        self.profiles
            .as_ref()
            .and_then(|profile| profile.avatar_url.clone())
            .unwrap_or_default()
    }

    pub fn likes(&self) -> u64 {
        self.likes_count.iter().map(|row| row.count).sum()
    }

    pub fn comments(&self) -> u64 {
        self.comments_count.iter().map(|row| row.count).sum()
    }

    /// Display title, with a fallback when the clip has no title.
    pub fn display_title(&self) -> String {
        let title = self.title.trim();
        if title.is_empty() {
            "Untitled clip".to_string()
        } else {
            title.to_string()
        }
    }

    /// JPEG thumbnail URL on the segra.tv CDN.
    pub fn thumbnail_url(&self) -> String {
        if self.user_id.is_empty() || self.id.is_empty() {
            return String::new();
        }
        format!("{CDN_BASE_URL}/thumbnails/{}/{}.jpg", self.user_id, self.id)
    }

    /// MP4 stream URL on the segra.tv CDN.
    pub fn stream_url(&self) -> String {
        if self.user_id.is_empty() || self.id.is_empty() {
            return String::new();
        }
        format!("{CDN_BASE_URL}/videos/{}/{}.mp4", self.user_id, self.id)
    }

    /// Public web page of the clip.
    pub fn share_url(&self) -> String {
        if self.nano_id.is_empty() {
            format!("{SITE_VIDEO_BASE_URL}/{}", self.id)
        } else {
            format!("{SITE_VIDEO_BASE_URL}/{}", self.nano_id)
        }
    }

    pub fn game_name(&self, catalog: &[Game]) -> String {
        match self.game_id {
            Some(id) => catalog
                .iter()
                .find(|game| game.igdb_id == Some(id))
                .map(|game| game.name.clone())
                .unwrap_or_default(),
            None => String::new(),
        }
    }
}

/// Parse the segra.tv videos API response (a JSON array of public videos).
pub fn parse_videos(json: &str) -> Result<Vec<Video>, String> {
    let mut videos: Vec<Video> =
        serde_json::from_str(json).map_err(|error| format!("bad video data: {error}"))?;
    videos.retain(|video| !video.id.is_empty() && !video.user_id.is_empty());
    Ok(videos)
}

/// Download and parse the public video feed from segra.tv.
pub fn fetch_videos() -> Result<Vec<Video>, String> {
    let json = http_get(VIDEOS_API_URL)?;
    parse_videos(&json)
}

/// Download the public videos of one creator.
///
/// The API filters with `?userId=<uuid>` (verified against segra.tv).
pub fn fetch_user_videos(user_id: &str) -> Result<Vec<Video>, String> {
    if user_id.is_empty()
        || !user_id
            .chars()
            .all(|c| c.is_ascii_hexdigit() || c == '-')
    {
        return Err("bad creator id".to_string());
    }
    let url = format!("{VIDEOS_API_URL}?userId={user_id}");
    let json = http_get(&url)?;
    parse_videos(&json)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoSort {
    Latest,
    Popular,
    Oldest,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchScope {
    Videos,
    Games,
}

/// Filter and sort videos by text, game name and sort order.
///
/// The query matches the title, description, creator name and game name
/// (case-insensitive). `game` is an exact game name filter.
pub fn filter_videos(
    videos: &[Video],
    catalog: &[Game],
    query: &str,
    game: Option<&str>,
    sort: VideoSort,
) -> Vec<Video> {
    let needle = query.trim().to_lowercase();
    let mut results: Vec<Video> = videos
        .iter()
        .filter(|video| {
            let game_name = video.game_name(catalog);
            if let Some(wanted) = game {
                if !wanted.is_empty() && !game_name.eq_ignore_ascii_case(wanted) {
                    return false;
                }
            }
            if needle.is_empty() {
                return true;
            }
            video.title.to_lowercase().contains(&needle)
                || video.description.to_lowercase().contains(&needle)
                || video.username().to_lowercase().contains(&needle)
                || game_name.to_lowercase().contains(&needle)
        })
        .cloned()
        .collect();
    match sort {
        VideoSort::Latest => results.sort_by(|a, b| b.created_at.cmp(&a.created_at)),
        VideoSort::Oldest => results.sort_by(|a, b| a.created_at.cmp(&b.created_at)),
        VideoSort::Popular => results.sort_by(|a, b| {
            b.likes()
                .cmp(&a.likes())
                .then_with(|| b.comments().cmp(&a.comments()))
                .then_with(|| b.created_at.cmp(&a.created_at))
        }),
    }
    results
}

// ---------- GitHub release ----------

#[derive(Debug, Deserialize)]
struct ReleasePayload {
    tag_name: String,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    assets: Vec<AssetPayload>,
}

#[derive(Debug, Deserialize)]
struct AssetPayload {
    name: String,
    size: u64,
    browser_download_url: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ReleaseInfo {
    pub version: String,
    pub published: String,
    pub size: String,
    pub download_url: String,
}

/// Parse the GitHub "latest release" response into display values.
pub fn parse_release(json: &str) -> Result<ReleaseInfo, String> {
    let payload: ReleasePayload =
        serde_json::from_str(json).map_err(|error| format!("bad release data: {error}"))?;
    let setup = payload
        .assets
        .iter()
        .find(|asset| asset.name.to_lowercase().ends_with(".exe"));
    let download_url = setup
        .map(|asset| asset.browser_download_url.clone())
        .unwrap_or_else(|| FALLBACK_WINDOWS_DOWNLOAD_URL.to_string());
    let size = setup
        .map(|asset| format_size(asset.size))
        .unwrap_or_else(|| "unknown size".to_string());
    let published = payload
        .published_at
        .as_deref()
        .map(format_date)
        .unwrap_or_else(|| "unknown date".to_string());
    Ok(ReleaseInfo {
        version: payload.tag_name.trim_start_matches(['v', 'V']).to_string(),
        published,
        size,
        download_url,
    })
}

/// Download and parse the latest GitHub release.
pub fn fetch_release() -> Result<ReleaseInfo, String> {
    let json = http_get(GITHUB_RELEASE_API_URL)?;
    parse_release(&json)
}

// ---------- GitHub repository stats ----------

#[derive(Debug, Deserialize)]
struct RepoPayload {
    stargazers_count: u64,
    forks_count: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RepoStats {
    pub stars: u64,
    pub forks: u64,
}

/// Parse the GitHub repository response into star and fork counts.
pub fn parse_repo(json: &str) -> Result<RepoStats, String> {
    let payload: RepoPayload =
        serde_json::from_str(json).map_err(|error| format!("bad repo data: {error}"))?;
    Ok(RepoStats {
        stars: payload.stargazers_count,
        forks: payload.forks_count,
    })
}

/// Download and parse the GitHub repository stats.
pub fn fetch_repo() -> Result<RepoStats, String> {
    let json = http_get(GITHUB_REPO_API_URL)?;
    parse_repo(&json)
}

// ---------- Formatting ----------

/// Format a non-negative number with thousands separators: 21048 -> "21,048".
pub fn format_count(value: u64) -> String {
    let digits = value.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, character) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            out.push(',');
        }
        out.push(character);
    }
    out
}

/// Format a byte count as megabytes or gigabytes.
pub fn format_size(bytes: u64) -> String {
    const MIB: f64 = 1024.0 * 1024.0;
    if bytes == 0 {
        return "unknown size".to_string();
    }
    let mib = bytes as f64 / MIB;
    if mib >= 1024.0 {
        format!("{:.2} GB", mib / 1024.0)
    } else {
        format!("{:.1} MB", mib)
    }
}

/// Format a clip duration in seconds: 65 -> "1:05", 3723 -> "1:02:03".
pub fn format_duration(seconds: u64) -> String {
    let hours = seconds / 3600;
    let minutes = (seconds % 3600) / 60;
    let secs = seconds % 60;
    if hours > 0 {
        format!("{hours}:{minutes:02}:{secs:02}")
    } else {
        format!("{minutes}:{secs:02}")
    }
}

fn month_name(month: &str, short: bool) -> Option<&'static str> {
    const LONG: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    const SHORT: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let index: usize = month.parse().ok()?;
    if !(1..=12).contains(&index) {
        return None;
    }
    Some(if short {
        SHORT[index - 1]
    } else {
        LONG[index - 1]
    })
}

fn format_date_with(iso: &str, short: bool) -> String {
    let date = iso.get(0..10).unwrap_or(iso);
    let mut parts = date.split('-');
    let (Some(year), Some(month), Some(day)) = (parts.next(), parts.next(), parts.next()) else {
        return date.to_string();
    };
    let Some(month_name) = month_name(month, short) else {
        return date.to_string();
    };
    match (day.parse::<u32>(), year.parse::<u32>()) {
        (Ok(day_number), Ok(year_number)) => format!("{month_name} {day_number}, {year_number}"),
        _ => date.to_string(),
    }
}

/// Format an ISO 8601 timestamp as "December 15, 2026".
pub fn format_date(iso: &str) -> String {
    format_date_with(iso, false)
}

/// Format an ISO 8601 timestamp as "Dec 15, 2026".
pub fn format_date_short(iso: &str) -> String {
    format_date_with(iso, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    const GAMES_JSON: &str = r#"{
        "games": [
            { "name": "Valorant", "igdb": { "id": 1, "name": "Valorant", "cover_image_id": "a" } },
            { "name": "Counter-Strike 2", "igdb": { "id": 2, "name": "Counter-Strike 2", "cover_image_id": "b" } },
            { "name": "Fortnite", "igdb": { "id": 3, "name": "Fortnite", "cover_image_id": "c" } }
        ]
    }"#;

    const VIDEOS_JSON: &str = r#"[
        {
            "id": "7611339b-077c-450d-9eb0-edee17904faa",
            "user_id": "6b16ab54-acbe-4d5b-949e-3467ee1d66d9",
            "title": "This Guy.",
            "description": "",
            "duration": 55,
            "created_at": "2026-12-17T06:35:36.621916+00:00",
            "updated_at": "2026-12-17T06:37:09.175+00:00",
            "game_id": 2,
            "privacy": "public",
            "no_game": false,
            "nano_id": "RYPlzmHDeOLi",
            "slug": "this-guy",
            "game_exe_path": null,
            "profiles": { "username": "Hade", "avatar_url": "https://cdn.segra.tv/avatars/a.jpg" },
            "likes_count": [{ "count": 0 }],
            "comments_count": [{ "count": 0 }]
        },
        {
            "id": "ada3d2ed-cd0e-4c0b-8ee4-e49db69e0bce",
            "user_id": "141b3477-2076-4e16-a722-751e131a3605",
            "title": "Valorant ace",
            "description": "clutch",
            "duration": 3723,
            "created_at": "2026-01-02T00:06:31.32333+00:00",
            "game_id": 1,
            "privacy": "public",
            "no_game": false,
            "nano_id": "XiAJCgefNiZ3",
            "slug": "valorant-ace",
            "profiles": { "username": "OlleS", "avatar_url": null },
            "likes_count": [{ "count": 3 }],
            "comments_count": [{ "count": 2 }]
        }
    ]"#;

    const RELEASE_JSON: &str = r#"{
        "tag_name": "v2.0.3",
        "published_at": "2026-12-15T12:00:00Z",
        "assets": [
            { "name": "Segra-win-Setup.exe", "size": 88199741, "browser_download_url": "https://example.test/Segra-win-Setup.exe" },
            { "name": "checksums.txt", "size": 512, "browser_download_url": "https://example.test/checksums.txt" }
        ]
    }"#;

    #[test]
    fn parses_and_sorts_games() {
        let games = parse_games(GAMES_JSON).unwrap();
        assert_eq!(games, vec!["Counter-Strike 2", "Fortnite", "Valorant"]);
    }

    #[test]
    fn parses_game_catalog_with_ids() {
        let catalog = parse_games_catalog(GAMES_JSON).unwrap();
        assert_eq!(
            catalog[0],
            Game {
                name: "Counter-Strike 2".to_string(),
                igdb_id: Some(2)
            }
        );
    }

    #[test]
    fn rejects_bad_game_json() {
        assert!(parse_games("{}").is_err());
        assert!(parse_games("not json").is_err());
    }

    #[test]
    fn parses_videos() {
        let videos = parse_videos(VIDEOS_JSON).unwrap();
        assert_eq!(videos.len(), 2);
        let first = &videos[0];
        assert_eq!(first.display_title(), "This Guy.");
        assert_eq!(first.username(), "Hade");
        assert_eq!(first.duration, 55);
        assert_eq!(first.likes(), 0);
        assert_eq!(first.comments(), 0);
        assert_eq!(first.game_id, Some(2));
        assert_eq!(
            first.thumbnail_url(),
            "https://cdn.segra.tv/thumbnails/6b16ab54-acbe-4d5b-949e-3467ee1d66d9/7611339b-077c-450d-9eb0-edee17904faa.jpg"
        );
        assert_eq!(
            first.stream_url(),
            "https://cdn.segra.tv/videos/6b16ab54-acbe-4d5b-949e-3467ee1d66d9/7611339b-077c-450d-9eb0-edee17904faa.mp4"
        );
        assert_eq!(first.share_url(), "https://segra.tv/video/RYPlzmHDeOLi");
        assert_eq!(first.avatar_url(), "https://cdn.segra.tv/avatars/a.jpg");
        assert_eq!(videos[1].likes(), 3);
        assert_eq!(videos[1].comments(), 2);
    }

    #[test]
    fn rejects_bad_video_json_and_drops_broken_rows() {
        assert!(parse_videos("{}").is_err());
        assert!(parse_videos("not json").is_err());
        let videos = parse_videos(r#"[{"id": "", "user_id": "x"}, {"id": "v1"}]"#).unwrap();
        assert!(videos.is_empty());
    }

    #[test]
    fn video_round_trips_through_json() {
        let video = parse_videos(VIDEOS_JSON).unwrap().remove(0);
        let json = serde_json::to_string(&video).unwrap();
        let again: Video = serde_json::from_str(&json).unwrap();
        assert_eq!(video, again);
    }

    #[test]
    fn filters_videos_by_query_and_game() {
        let videos = parse_videos(VIDEOS_JSON).unwrap();
        let catalog = parse_games_catalog(GAMES_JSON).unwrap();

        let latest = filter_videos(&videos, &catalog, "", None, VideoSort::Latest);
        assert_eq!(latest[0].id, "7611339b-077c-450d-9eb0-edee17904faa");

        let oldest = filter_videos(&videos, &catalog, "", None, VideoSort::Oldest);
        assert_eq!(oldest[0].id, "ada3d2ed-cd0e-4c0b-8ee4-e49db69e0bce");

        let popular = filter_videos(&videos, &catalog, "", None, VideoSort::Popular);
        assert_eq!(popular[0].id, "ada3d2ed-cd0e-4c0b-8ee4-e49db69e0bce");

        let by_creator = filter_videos(&videos, &catalog, "hade", None, VideoSort::Latest);
        assert_eq!(by_creator.len(), 1);

        let by_game = filter_videos(&videos, &catalog, "", Some("Valorant"), VideoSort::Latest);
        assert_eq!(by_game.len(), 1);
        assert_eq!(by_game[0].username(), "OlleS");

        let by_game_query = filter_videos(&videos, &catalog, "counter", None, VideoSort::Latest);
        assert_eq!(by_game_query.len(), 1);
        assert_eq!(by_game_query[0].username(), "Hade");

        let none = filter_videos(&videos, &catalog, "zzz", None, VideoSort::Latest);
        assert!(none.is_empty());
    }

    #[test]
    fn formats_duration() {
        assert_eq!(format_duration(0), "0:00");
        assert_eq!(format_duration(55), "0:55");
        assert_eq!(format_duration(65), "1:05");
        assert_eq!(format_duration(3723), "1:02:03");
    }

    #[test]
    fn formats_short_dates() {
        assert_eq!(format_date_short("2026-12-15T12:00:00Z"), "Dec 15, 2026");
        assert_eq!(format_date_short("2024-01-05"), "Jan 5, 2024");
        assert_eq!(format_date_short("nonsense"), "nonsense");
    }

    #[test]
    fn searches_games_case_insensitively() {
        let games: Vec<String> = ["Valorant", "Counter-Strike 2", "Fortnite"]
            .iter()
            .map(|name| name.to_string())
            .collect();
        let (page, total) = search_games(&games, "sTrIkE", 10);
        assert_eq!(page, vec!["Counter-Strike 2"]);
        assert_eq!(total, 1);

        let (page, total) = search_games(&games, "", 2);
        assert_eq!(page.len(), 2);
        assert_eq!(total, 3);

        let (page, total) = search_games(&games, "zzz", 10);
        assert!(page.is_empty());
        assert_eq!(total, 0);
    }

    #[test]
    fn parses_release_asset() {
        let release = parse_release(RELEASE_JSON).unwrap();
        assert_eq!(release.version, "2.0.3");
        assert_eq!(release.published, "December 15, 2026");
        assert_eq!(release.size, "84.1 MB");
        assert_eq!(release.download_url, "https://example.test/Segra-win-Setup.exe");
    }

    #[test]
    fn falls_back_when_no_asset_exists() {
        let json = r#"{ "tag_name": "v1.0.0", "assets": [] }"#;
        let release = parse_release(json).unwrap();
        assert_eq!(release.download_url, FALLBACK_WINDOWS_DOWNLOAD_URL);
        assert_eq!(release.published, "unknown date");
        assert_eq!(release.size, "unknown size");
    }

    #[test]
    fn parses_repo_stats() {
        let json = r#"{ "stargazers_count": 1234, "forks_count": 56 }"#;
        let stats = parse_repo(json).unwrap();
        assert_eq!(stats, RepoStats { stars: 1234, forks: 56 });
    }

    #[test]
    fn formats_counts() {
        assert_eq!(format_count(0), "0");
        assert_eq!(format_count(999), "999");
        assert_eq!(format_count(1234), "1,234");
        assert_eq!(format_count(21048), "21,048");
        assert_eq!(format_count(1234567), "1,234,567");
    }

    #[test]
    fn formats_sizes() {
        assert_eq!(format_size(0), "unknown size");
        assert_eq!(format_size(1_048_576), "1.0 MB");
        assert_eq!(format_size(88199741), "84.1 MB");
        assert_eq!(format_size(2 * 1024 * 1024 * 1024), "2.00 GB");
    }

    #[test]
    fn formats_dates() {
        assert_eq!(format_date("2026-12-15T12:00:00Z"), "December 15, 2026");
        assert_eq!(format_date("2024-01-05"), "January 5, 2024");
        assert_eq!(format_date("nonsense"), "nonsense");
    }

    #[test]
    fn rejects_bad_creator_id() {
        assert!(fetch_user_videos("").is_err());
        assert!(fetch_user_videos("x?y=1").is_err());
    }
}
