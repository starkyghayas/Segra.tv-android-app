//! Platform-independent logic for the Segra TV Android app.
//!
//! This crate talks to the public segra.tv and GitHub APIs, parses the
//! responses and prepares the text shown in the native UI. It has no
//! Android dependencies, so it can be tested on any host.

use std::time::Duration;

use serde::Deserialize;

// ---------- Links ----------

pub const SITE_URL: &str = "https://segra.tv/";
pub const DOWNLOAD_PAGE_URL: &str = "https://segra.tv/download";
pub const PRIVACY_URL: &str = "https://segra.tv/privacy";
pub const TERMS_URL: &str = "https://segra.tv/terms";
pub const SUPPORTERS_URL: &str = "https://segra.tv/supporters";
pub const GITHUB_REPO_URL: &str = "https://github.com/Segergren/Segra";
pub const GITHUB_RELEASES_URL: &str = "https://github.com/Segergren/Segra/releases";
pub const DISCORD_URL: &str = "https://discord.gg/6JbPTS9weF";
pub const FALLBACK_WINDOWS_DOWNLOAD_URL: &str =
    "https://github.com/Segergren/Segra/releases/latest/download/Segra-win-Setup.exe";

// ---------- Endpoints ----------

pub const GAMES_API_URL: &str = "https://segra.tv/api/games";
pub const GITHUB_REPO_API_URL: &str = "https://api.github.com/repos/Segergren/Segra";
pub const GITHUB_RELEASE_API_URL: &str =
    "https://api.github.com/repos/Segergren/Segra/releases/latest";

pub const USER_AGENT: &str = "SegraTV-Android/1.0 (+https://segra.tv)";

/// Maximum number of game rows the UI renders at once.
pub const MAX_SEARCH_RESULTS: usize = 100;

// ---------- HTTP ----------

/// Fetch a URL as text with a timeout and a proper user agent.
pub fn http_get(url: &str) -> Result<String, String> {
    let response = ureq::get(url)
        .set("User-Agent", USER_AGENT)
        .set("Accept", "application/json")
        .timeout(Duration::from_secs(25))
        .call()
        .map_err(|error| format!("network error: {error}"))?;
    response
        .into_string()
        .map_err(|error| format!("read error: {error}"))
}

// ---------- Games ----------

#[derive(Debug, Deserialize)]
struct GamesPayload {
    games: Vec<GameEntry>,
}

#[derive(Debug, Deserialize)]
struct GameEntry {
    name: String,
}

/// Parse the segra.tv games API response into a sorted list of game names.
pub fn parse_games(json: &str) -> Result<Vec<String>, String> {
    let payload: GamesPayload =
        serde_json::from_str(json).map_err(|error| format!("bad games data: {error}"))?;
    let mut names: Vec<String> = payload
        .games
        .into_iter()
        .map(|entry| entry.name.trim().to_string())
        .filter(|name| !name.is_empty())
        .collect();
    names.sort_by_key(|name| name.to_lowercase());
    Ok(names)
}

/// Download and parse the full games list from segra.tv.
pub fn fetch_games() -> Result<Vec<String>, String> {
    let json = http_get(GAMES_API_URL)?;
    parse_games(&json)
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

/// Format an ISO 8601 timestamp as "December 15, 2026".
pub fn format_date(iso: &str) -> String {
    let date = iso.get(0..10).unwrap_or(iso);
    let mut parts = date.split('-');
    let (Some(year), Some(month), Some(day)) = (parts.next(), parts.next(), parts.next()) else {
        return date.to_string();
    };
    let month_name = match month {
        "01" => "January",
        "02" => "February",
        "03" => "March",
        "04" => "April",
        "05" => "May",
        "06" => "June",
        "07" => "July",
        "08" => "August",
        "09" => "September",
        "10" => "October",
        "11" => "November",
        "12" => "December",
        _ => return date.to_string(),
    };
    match (day.parse::<u32>(), year.parse::<u32>()) {
        (Ok(day_number), Ok(year_number)) => format!("{month_name} {day_number}, {year_number}"),
        _ => date.to_string(),
    }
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
    fn rejects_bad_game_json() {
        assert!(parse_games("{}").is_err());
        assert!(parse_games("not json").is_err());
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
}
