//! Local SQLite storage: favorites, watch history, recent searches and settings.

use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection, OptionalExtension};

use crate::Video;

const MAX_RECENT_SEARCHES: i64 = 8;
const MAX_HISTORY_ROWS: i64 = 100;
const SCHEMA_VERSION: i64 = 1;

/// Small wrapper around a SQLite connection with schema migrations.
pub struct Store {
    conn: Connection,
}

impl Store {
    /// Open or create the database file and run migrations.
    pub fn open(path: &str) -> Result<Self, String> {
        let conn = Connection::open(path).map_err(|error| format!("db open error: {error}"))?;
        Self::from_connection(conn)
    }

    /// Open a temporary in-memory database (used by tests).
    pub fn open_in_memory() -> Result<Self, String> {
        let conn = Connection::open_in_memory().map_err(|error| format!("db error: {error}"))?;
        Self::from_connection(conn)
    }

    fn from_connection(conn: Connection) -> Result<Self, String> {
        conn.execute_batch("PRAGMA foreign_keys = ON;")
            .map_err(|error| format!("db pragma error: {error}"))?;
        let store = Store { conn };
        store.migrate()?;
        Ok(store)
    }

    fn migrate(&self) -> Result<(), String> {
        let version: i64 = self
            .conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .map_err(|error| format!("db version error: {error}"))?;
        if version < 1 {
            self.conn
                .execute_batch(
                    "BEGIN;
                     CREATE TABLE IF NOT EXISTS favorites (
                         id TEXT PRIMARY KEY,
                         saved_at INTEGER NOT NULL,
                         video_json TEXT NOT NULL
                     );
                     CREATE TABLE IF NOT EXISTS history (
                         id TEXT PRIMARY KEY,
                         watched_at INTEGER NOT NULL,
                         video_json TEXT NOT NULL
                     );
                     CREATE TABLE IF NOT EXISTS searches (
                         query TEXT PRIMARY KEY,
                         searched_at INTEGER NOT NULL
                     );
                     CREATE TABLE IF NOT EXISTS settings (
                         key TEXT PRIMARY KEY,
                         value TEXT NOT NULL
                     );
                     CREATE INDEX IF NOT EXISTS idx_favorites_saved ON favorites(saved_at DESC);
                     CREATE INDEX IF NOT EXISTS idx_history_watched ON history(watched_at DESC);
                     PRAGMA user_version = 1;
                     COMMIT;",
                )
                .map_err(|error| format!("db migrate error: {error}"))?;
        }
        let version: i64 = self
            .conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .map_err(|error| format!("db version error: {error}"))?;
        if version != SCHEMA_VERSION {
            return Err(format!("unsupported db version {version}"));
        }
        Ok(())
    }

    // ---------- Favorites ----------

    pub fn save_favorite(&self, video: &Video) -> Result<(), String> {
        let json = serde_json::to_string(video).map_err(|error| error.to_string())?;
        self.conn
            .execute(
                "INSERT INTO favorites (id, saved_at, video_json) VALUES (?1, ?2, ?3)
                 ON CONFLICT(id) DO UPDATE SET saved_at = excluded.saved_at, video_json = excluded.video_json",
                params![video.id, now_timestamp(), json],
            )
            .map_err(|error| format!("db error: {error}"))?;
        Ok(())
    }

    pub fn remove_favorite(&self, id: &str) -> Result<(), String> {
        self.conn
            .execute("DELETE FROM favorites WHERE id = ?1", params![id])
            .map_err(|error| format!("db error: {error}"))?;
        Ok(())
    }

    pub fn is_favorite(&self, id: &str) -> bool {
        self.conn
            .query_row(
                "SELECT 1 FROM favorites WHERE id = ?1",
                params![id],
                |_row| Ok(()),
            )
            .optional()
            .ok()
            .flatten()
            .is_some()
    }

    pub fn favorite_ids(&self) -> Vec<String> {
        let Ok(mut statement) = self
            .conn
            .prepare("SELECT id FROM favorites ORDER BY saved_at DESC, rowid DESC")
        else {
            return Vec::new();
        };
        let Ok(rows) = statement.query_map([], |row| row.get::<_, String>(0)) else {
            return Vec::new();
        };
        rows.filter_map(|row| row.ok()).collect()
    }

    pub fn favorites(&self) -> Vec<Video> {
        query_videos(
            &self.conn,
            "SELECT video_json FROM favorites ORDER BY saved_at DESC, rowid DESC",
        )
    }

    // ---------- Watch history ----------

    pub fn record_watch(&self, video: &Video) -> Result<(), String> {
        let json = serde_json::to_string(video).map_err(|error| error.to_string())?;
        self.conn
            .execute(
                "INSERT INTO history (id, watched_at, video_json) VALUES (?1, ?2, ?3)
                 ON CONFLICT(id) DO UPDATE SET watched_at = excluded.watched_at, video_json = excluded.video_json",
                params![video.id, now_timestamp(), json],
            )
            .map_err(|error| format!("db error: {error}"))?;
        self.conn
            .execute(
                "DELETE FROM history WHERE id NOT IN
                 (SELECT id FROM history ORDER BY watched_at DESC, rowid DESC LIMIT ?1)",
                params![MAX_HISTORY_ROWS],
            )
            .map_err(|error| format!("db error: {error}"))?;
        Ok(())
    }

    pub fn history(&self) -> Vec<Video> {
        query_videos(
            &self.conn,
            "SELECT video_json FROM history ORDER BY watched_at DESC, rowid DESC",
        )
    }

    pub fn clear_history(&self) -> Result<(), String> {
        self.conn
            .execute("DELETE FROM history", [])
            .map_err(|error| format!("db error: {error}"))?;
        Ok(())
    }

    // ---------- Recent searches ----------

    pub fn add_search(&self, query: &str) -> Result<(), String> {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return Ok(());
        }
        self.conn
            .execute(
                "INSERT INTO searches (query, searched_at) VALUES (?1, ?2)
                 ON CONFLICT(query) DO UPDATE SET searched_at = excluded.searched_at",
                params![trimmed, now_timestamp()],
            )
            .map_err(|error| format!("db error: {error}"))?;
        self.conn
            .execute(
                "DELETE FROM searches WHERE query NOT IN
                 (SELECT query FROM searches ORDER BY searched_at DESC, rowid DESC LIMIT ?1)",
                params![MAX_RECENT_SEARCHES],
            )
            .map_err(|error| format!("db error: {error}"))?;
        Ok(())
    }

    pub fn recent_searches(&self) -> Vec<String> {
        let Ok(mut statement) = self
            .conn
            .prepare("SELECT query FROM searches ORDER BY searched_at DESC, rowid DESC LIMIT ?1")
        else {
            return Vec::new();
        };
        let Ok(rows) = statement.query_map(params![MAX_RECENT_SEARCHES], |row| {
            row.get::<_, String>(0)
        }) else {
            return Vec::new();
        };
        rows.filter_map(|row| row.ok()).collect()
    }

    pub fn clear_searches(&self) -> Result<(), String> {
        self.conn
            .execute("DELETE FROM searches", [])
            .map_err(|error| format!("db error: {error}"))?;
        Ok(())
    }

    // ---------- Settings ----------

    pub fn get_setting(&self, key: &str) -> Option<String> {
        self.conn
            .query_row(
                "SELECT value FROM settings WHERE key = ?1",
                params![key],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .ok()
            .flatten()
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<(), String> {
        self.conn
            .execute(
                "INSERT INTO settings (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![key, value],
            )
            .map_err(|error| format!("db error: {error}"))?;
        Ok(())
    }
}

fn now_timestamp() -> i64 {
    // Nanoseconds keep ordering deterministic for rows written in one second.
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos() as i64)
        .unwrap_or(0)
}

fn query_videos(conn: &Connection, sql: &str) -> Vec<Video> {
    let Ok(mut statement) = conn.prepare(sql) else {
        return Vec::new();
    };
    let Ok(rows) = statement.query_map([], |row| row.get::<_, String>(0)) else {
        return Vec::new();
    };
    rows.filter_map(|row| row.ok())
        .filter_map(|json| serde_json::from_str::<Video>(&json).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse_videos;

    const VIDEOS_JSON: &str = r#"[
        {
            "id": "v1", "user_id": "6b16ab54-acbe-4d5b-949e-3467ee1d66d9",
            "title": "First clip", "duration": 55,
            "created_at": "2026-12-17T06:35:36.621916+00:00",
            "game_id": 2, "nano_id": "nano1", "slug": "first-clip",
            "profiles": { "username": "Hade", "avatar_url": null },
            "likes_count": [{ "count": 1 }], "comments_count": [{ "count": 0 }]
        },
        {
            "id": "v2", "user_id": "141b3477-2076-4e16-a722-751e131a3605",
            "title": "Second clip", "duration": 10,
            "created_at": "2026-01-02T00:06:31.32333+00:00",
            "game_id": 1, "nano_id": "nano2", "slug": "second-clip",
            "profiles": { "username": "OlleS", "avatar_url": null },
            "likes_count": [{ "count": 0 }], "comments_count": [{ "count": 0 }]
        }
    ]"#;

    #[test]
    fn favorites_roundtrip() {
        let store = Store::open_in_memory().unwrap();
        let videos = parse_videos(VIDEOS_JSON).unwrap();
        assert!(!store.is_favorite("v1"));
        assert!(store.favorite_ids().is_empty());

        store.save_favorite(&videos[0]).unwrap();
        store.save_favorite(&videos[1]).unwrap();
        assert!(store.is_favorite("v1"));
        assert_eq!(store.favorite_ids().len(), 2);

        let favorites = store.favorites();
        assert_eq!(favorites.len(), 2);
        assert_eq!(favorites[0].title, favorites[0].display_title());

        store.remove_favorite("v1").unwrap();
        assert!(!store.is_favorite("v1"));
        assert_eq!(store.favorites().len(), 1);
    }

    #[test]
    fn history_dedupes_and_clears() {
        let store = Store::open_in_memory().unwrap();
        let videos = parse_videos(VIDEOS_JSON).unwrap();
        store.record_watch(&videos[0]).unwrap();
        store.record_watch(&videos[1]).unwrap();
        store.record_watch(&videos[0]).unwrap();
        let history = store.history();
        assert_eq!(history.len(), 2);
        assert_eq!(history[0].id, "v1");
        store.clear_history().unwrap();
        assert!(store.history().is_empty());
    }

    #[test]
    fn recent_searches_are_limited_and_cleared() {
        let store = Store::open_in_memory().unwrap();
        for index in 0..12 {
            store.add_search(&format!("term {index}")).unwrap();
        }
        store.add_search("  ").unwrap();
        let searches = store.recent_searches();
        assert_eq!(searches.len(), MAX_RECENT_SEARCHES as usize);
        assert_eq!(searches[0], "term 11");
        store.clear_searches().unwrap();
        assert!(store.recent_searches().is_empty());
    }

    #[test]
    fn settings_roundtrip() {
        let store = Store::open_in_memory().unwrap();
        assert!(store.get_setting("show_thumbnails").is_none());
        store.set_setting("show_thumbnails", "1").unwrap();
        assert_eq!(
            store.get_setting("show_thumbnails"),
            Some("1".to_string())
        );
        store.set_setting("show_thumbnails", "0").unwrap();
        assert_eq!(
            store.get_setting("show_thumbnails"),
            Some("0".to_string())
        );
    }

    #[test]
    fn migrations_are_idempotent() {
        let store = Store::open_in_memory().unwrap();
        store.migrate().unwrap();
        let version: i64 = store
            .conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();
        assert_eq!(version, SCHEMA_VERSION);
    }
}
