//! Everything AUREL remembers itself. Cookies and cache belong to Chromium.
use rusqlite::{Connection, OptionalExtension, Result, params};
use serde::Serialize;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Page {
    pub url: String,
    pub title: String,
}

pub struct Store(Connection);

const SCHEMA: &str = "
CREATE TABLE history(url TEXT PRIMARY KEY, title TEXT NOT NULL, visits INTEGER NOT NULL, last INTEGER NOT NULL);
CREATE INDEX history_last ON history(last);
CREATE TABLE bookmarks(url TEXT PRIMARY KEY, title TEXT NOT NULL);
CREATE TABLE session(position INTEGER PRIMARY KEY, url TEXT NOT NULL, title TEXT NOT NULL, active INTEGER NOT NULL);
CREATE TABLE settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);
PRAGMA user_version = 1;";

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        Self::init(Connection::open(path)?)
    }

    pub fn in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(db: Connection) -> Result<Self> {
        db.execute_batch("PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL;")?;
        if db.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))? == 0 {
            db.execute_batch(&format!("BEGIN; {SCHEMA} COMMIT;"))?;
        }
        Ok(Self(db))
    }

    pub fn visit(&self, url: &str) -> Result<()> {
        self.0.execute(
            "INSERT INTO history VALUES(?1, '', 1, unixepoch())
             ON CONFLICT(url) DO UPDATE SET visits = visits + 1, last = unixepoch()",
            [url],
        )?;
        Ok(())
    }

    /// Updates the title of a page already in history.
    pub fn set_title(&self, url: &str, title: &str) -> Result<()> {
        self.0.execute("UPDATE history SET title = ?2 WHERE url = ?1", [url, title])?;
        Ok(())
    }

    pub fn remove_visit(&self, url: &str) -> Result<()> {
        self.0.execute("DELETE FROM history WHERE url = ?1", [url])?;
        Ok(())
    }

    pub fn clear_history(&self) -> Result<()> {
        self.0.execute("DELETE FROM history", [])?;
        Ok(())
    }

    pub fn recent(&self, limit: u32) -> Result<Vec<Page>> {
        self.pages("SELECT url, title FROM history ORDER BY last DESC, rowid DESC LIMIT ?1", params![limit])
    }

    /// Bookmarks and history that contain every word of `query`, bookmarks and frequent pages first.
    pub fn suggest(&self, query: &str, limit: u32) -> Result<Vec<Page>> {
        let words: Vec<_> = query.split_whitespace().map(|w| w.to_lowercase()).collect();
        if words.is_empty() {
            return Ok(Vec::new());
        }
        let matches: String =
            (2..words.len() + 2).map(|i| format!(" AND instr(lower(url || ' ' || title), ?{i}) > 0")).collect();
        let sql = format!(
            "SELECT url, title FROM (
               SELECT b.url, b.title, 1 AS saved, coalesce(h.visits, 0) AS visits FROM bookmarks b LEFT JOIN history h USING(url)
               UNION ALL
               SELECT url, title, 0, visits FROM history WHERE url NOT IN (SELECT url FROM bookmarks)
             ) WHERE 1{matches} ORDER BY saved DESC, visits DESC, length(url) LIMIT ?1"
        );
        let args = [limit.to_string()].into_iter().chain(words);
        self.pages(&sql, rusqlite::params_from_iter(args))
    }

    pub fn bookmarks(&self) -> Result<Vec<Page>> {
        self.pages("SELECT url, title FROM bookmarks ORDER BY rowid DESC", [])
    }

    pub fn is_bookmarked(&self, url: &str) -> Result<bool> {
        self.0.query_row("SELECT EXISTS(SELECT 1 FROM bookmarks WHERE url = ?1)", [url], |r| r.get(0))
    }

    pub fn toggle_bookmark(&self, page: &Page) -> Result<()> {
        if self.0.execute("DELETE FROM bookmarks WHERE url = ?1", [&page.url])? == 0 {
            self.0.execute("INSERT INTO bookmarks VALUES(?1, ?2)", [&page.url, &page.title])?;
        }
        Ok(())
    }

    /// Replaces the saved session in one transaction, so a crash leaves the old or the new one.
    pub fn save_session<'a>(&mut self, tabs: impl Iterator<Item = (&'a Page, bool)>) -> Result<()> {
        let tx = self.0.transaction()?;
        tx.execute("DELETE FROM session", [])?;
        for (i, (page, active)) in tabs.enumerate() {
            tx.execute("INSERT INTO session VALUES(?1, ?2, ?3, ?4)", params![i, page.url, page.title, active])?;
        }
        tx.commit()
    }

    pub fn session(&self) -> Result<Vec<(Page, bool)>> {
        let mut q = self.0.prepare("SELECT url, title, active FROM session ORDER BY position")?;
        q.query_map([], |r| Ok((Page { url: r.get(0)?, title: r.get(1)? }, r.get(2)?)))?.collect()
    }

    pub fn setting(&self, key: &str) -> Result<Option<String>> {
        self.0.query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| r.get(0)).optional()
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        self.0.execute("INSERT OR REPLACE INTO settings VALUES(?1, ?2)", [key, value])?;
        Ok(())
    }

    fn pages(&self, sql: &str, args: impl rusqlite::Params) -> Result<Vec<Page>> {
        self.0.prepare(sql)?.query_map(args, |r| Ok(Page { url: r.get(0)?, title: r.get(1)? }))?.collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(url: &str, title: &str) -> Page {
        Page { url: url.into(), title: title.into() }
    }

    #[test]
    fn remembers() -> Result<()> {
        let mut s = Store::in_memory()?;
        for url in ["https://a.com/", "https://b.com/", "https://b.com/"] {
            s.visit(url)?;
        }
        s.set_title("https://a.com/", "Alpha 100%")?;
        let b = page("https://b.com/", "");
        assert_eq!(s.suggest("COM", 9)?[0], b, "most visited first");
        assert_eq!(s.suggest("alpha a.com", 9)?.len(), 1);
        assert_eq!(s.suggest("100%", 9)?.len(), 1, "no wildcards");
        assert!(s.suggest(" ", 9)?.is_empty());

        let a = page("https://a.com/", "Alpha 100%");
        s.toggle_bookmark(&a)?;
        assert!(s.is_bookmarked(&a.url)?);
        assert_eq!(s.suggest("com", 9)?, [a.clone(), b.clone()], "bookmark first, listed once");
        s.toggle_bookmark(&a)?;
        assert!(s.bookmarks()?.is_empty());

        s.save_session([(&a, false), (&b, true)].into_iter())?;
        s.save_session([(&b, true)].into_iter())?;
        assert_eq!(s.session()?, [(b, true)]);

        s.set_setting("theme", "dark")?;
        s.set_setting("theme", "light")?;
        assert_eq!(s.setting("theme")?.as_deref(), Some("light"));
        s.remove_visit("https://a.com/")?;
        assert_eq!(s.recent(9)?.len(), 1);
        s.clear_history()?;
        assert!(s.recent(9)?.is_empty());
        Ok(())
    }
}
