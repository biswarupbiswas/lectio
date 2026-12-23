//! SQLite storage: items, collections, tags, notes, attachments, suggestions,
//! settings and synced .bib files.
//!
//! The database lives at `<data dir>/lectio/library.db` (on Linux
//! `~/.local/share/lectio/library.db`, on macOS
//! `~/Library/Application Support/lectio/library.db`).

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Mutex;

use rusqlite::{params, Connection, OptionalExtension, Row};

use crate::bibtex;
use crate::models::*;

pub struct Db(Mutex<Connection>);

const MIGRATIONS: &[&str] = &[
    // v1
    "CREATE TABLE items (
        id TEXT PRIMARY KEY,
        item_type TEXT NOT NULL DEFAULT 'article',
        title TEXT NOT NULL DEFAULT '',
        creators TEXT NOT NULL DEFAULT '[]',
        year TEXT NOT NULL DEFAULT '',
        venue TEXT NOT NULL DEFAULT '',
        volume TEXT NOT NULL DEFAULT '',
        issue TEXT NOT NULL DEFAULT '',
        pages TEXT NOT NULL DEFAULT '',
        publisher TEXT NOT NULL DEFAULT '',
        doi TEXT NOT NULL DEFAULT '',
        arxiv_id TEXT NOT NULL DEFAULT '',
        url TEXT NOT NULL DEFAULT '',
        abstract TEXT NOT NULL DEFAULT '',
        citekey TEXT NOT NULL UNIQUE,
        extra TEXT NOT NULL DEFAULT '',
        starred INTEGER NOT NULL DEFAULT 0,
        read_status TEXT NOT NULL DEFAULT 'unread',
        bibtex TEXT NOT NULL DEFAULT '',
        date_added INTEGER NOT NULL,
        date_modified INTEGER NOT NULL
    );
    CREATE INDEX items_doi ON items(doi);
    CREATE INDEX items_arxiv ON items(arxiv_id);
    CREATE TABLE collections (
        id TEXT PRIMARY KEY,
        name TEXT NOT NULL,
        parent_id TEXT REFERENCES collections(id) ON DELETE CASCADE
    );
    CREATE TABLE item_collections (
        item_id TEXT NOT NULL REFERENCES items(id) ON DELETE CASCADE,
        collection_id TEXT NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
        PRIMARY KEY (item_id, collection_id)
    );
    CREATE TABLE tags (
        item_id TEXT NOT NULL REFERENCES items(id) ON DELETE CASCADE,
        tag TEXT NOT NULL,
        PRIMARY KEY (item_id, tag)
    );
    CREATE TABLE notes (
        id TEXT PRIMARY KEY,
        item_id TEXT NOT NULL REFERENCES items(id) ON DELETE CASCADE,
        content TEXT NOT NULL,
        created_at INTEGER NOT NULL,
        updated_at INTEGER NOT NULL
    );
    CREATE TABLE attachments (
        id TEXT PRIMARY KEY,
        item_id TEXT NOT NULL REFERENCES items(id) ON DELETE CASCADE,
        filename TEXT NOT NULL,
        added_at INTEGER NOT NULL
    );
    CREATE TABLE suggestions (
        id TEXT PRIMARY KEY,
        source TEXT NOT NULL,
        paper TEXT NOT NULL,
        pdf_url TEXT NOT NULL DEFAULT '',
        published TEXT NOT NULL DEFAULT '',
        matched_keywords TEXT NOT NULL DEFAULT '[]',
        score REAL NOT NULL DEFAULT 0,
        summary TEXT NOT NULL DEFAULT '',
        reason TEXT NOT NULL DEFAULT '',
        status TEXT NOT NULL DEFAULT 'new',
        fetched_at INTEGER NOT NULL
    );
    CREATE INDEX suggestions_status ON suggestions(status);
    CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
    CREATE TABLE bib_exports (
        id TEXT PRIMARY KEY,
        collection_id TEXT REFERENCES collections(id) ON DELETE CASCADE,
        path TEXT NOT NULL,
        last_written INTEGER NOT NULL DEFAULT 0
    );",
    // v2: library sync. Deletions are remembered so they reach other computers,
    // and collections and inbox decisions get a time so the newer change wins.
    "CREATE TABLE tombstones (
        kind TEXT NOT NULL,
        id TEXT NOT NULL,
        deleted_at INTEGER NOT NULL,
        PRIMARY KEY (kind, id)
    );
    ALTER TABLE collections ADD COLUMN modified INTEGER NOT NULL DEFAULT 0;
    ALTER TABLE suggestions ADD COLUMN status_changed INTEGER NOT NULL DEFAULT 0;
    -- Settings saved before sync count as changed now, so a new computer takes them.
    INSERT OR IGNORE INTO settings (key, value)
        SELECT 'settings_modified', CAST(strftime('%s', 'now') AS INTEGER) * 1000 WHERE EXISTS (SELECT 1 FROM settings WHERE key = 'settings');",
];

impl Db {
    pub fn open(path: &Path) -> rusqlite::Result<Self> {
        let conn = Connection::open(path)?;
        migrate(&conn)?;
        Ok(Db(Mutex::new(conn)))
    }

    #[cfg(test)]
    pub fn in_memory() -> Self {
        let conn = Connection::open_in_memory().unwrap();
        migrate(&conn).unwrap();
        Db(Mutex::new(conn))
    }

    pub(crate) fn with<T>(&self, f: impl FnOnce(&Connection) -> rusqlite::Result<T>) -> Result<T, String> {
        let conn = self.0.lock().unwrap_or_else(|p| p.into_inner());
        f(&conn).map_err(|e| e.to_string())
    }
}

fn migrate(conn: &Connection) -> rusqlite::Result<()> {
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.pragma_update(None, "foreign_keys", true)?;
    conn.busy_timeout(std::time::Duration::from_secs(5))?;
    let version: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
    for (i, sql) in MIGRATIONS.iter().enumerate().skip(version as usize) {
        conn.execute_batch(sql)?;
        conn.pragma_update(None, "user_version", i as i64 + 1)?;
    }
    Ok(())
}

pub(crate) const ITEM_COLUMNS: &str = "id, item_type, title, creators, year, venue, volume, issue, pages, publisher, doi, arxiv_id,
    url, abstract, citekey, extra, starred, read_status, date_added, date_modified";

pub(crate) fn item_from_row(r: &Row) -> rusqlite::Result<Item> {
    let creators: String = r.get(3)?;
    Ok(Item {
        id: r.get(0)?,
        item_type: r.get(1)?,
        title: r.get(2)?,
        creators: serde_json::from_str(&creators).unwrap_or_default(),
        year: r.get(4)?,
        venue: r.get(5)?,
        volume: r.get(6)?,
        issue: r.get(7)?,
        pages: r.get(8)?,
        publisher: r.get(9)?,
        doi: r.get(10)?,
        arxiv_id: r.get(11)?,
        url: r.get(12)?,
        abstract_text: r.get(13)?,
        citekey: r.get(14)?,
        extra: r.get(15)?,
        starred: r.get(16)?,
        read_status: r.get(17)?,
        date_added: r.get(18)?,
        date_modified: r.get(19)?,
        ..Default::default()
    })
}

/// Lowercased title with only letters and digits, for duplicate checks.
pub fn title_fingerprint(title: &str) -> String {
    title.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// Remembers a deletion so sync can pass it on to other computers.
pub(crate) fn tombstone(c: &Connection, kind: &str, id: &str) -> rusqlite::Result<()> {
    c.execute(
        "INSERT INTO tombstones (kind, id, deleted_at) VALUES (?1, ?2, ?3)
         ON CONFLICT(kind, id) DO UPDATE SET deleted_at = max(deleted_at, ?3)",
        params![kind, id, now_ms()],
    )
    .map(|_| ())
}

/// Marks an item as changed, so its tags and collections win over older copies when syncing.
fn touch_item(c: &Connection, id: &str) -> rusqlite::Result<()> {
    c.execute("UPDATE items SET date_modified = ?2 WHERE id = ?1", params![id, now_ms()]).map(|_| ())
}

impl Db {
    // ---------- Items ----------

    pub fn list_items(&self) -> Result<Vec<Item>, String> {
        self.with(|c| {
            let mut tags: HashMap<String, Vec<String>> = HashMap::new();
            let mut stmt = c.prepare("SELECT item_id, tag FROM tags ORDER BY tag")?;
            for row in stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
                let (id, tag) = row?;
                tags.entry(id).or_default().push(tag);
            }
            let mut colls: HashMap<String, Vec<String>> = HashMap::new();
            let mut stmt = c.prepare("SELECT item_id, collection_id FROM item_collections")?;
            for row in stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
                let (id, coll) = row?;
                colls.entry(id).or_default().push(coll);
            }
            let mut stmt = c.prepare("SELECT DISTINCT item_id FROM attachments")?;
            let with_pdf: HashSet<String> = stmt.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;

            let mut stmt = c.prepare(&format!("SELECT {ITEM_COLUMNS} FROM items ORDER BY date_added DESC"))?;
            let items = stmt.query_map([], item_from_row)?;
            items
                .map(|it| {
                    it.map(|mut it| {
                        it.tags = tags.remove(&it.id).unwrap_or_default();
                        it.collections = colls.remove(&it.id).unwrap_or_default();
                        it.has_pdf = with_pdf.contains(&it.id);
                        it
                    })
                })
                .collect()
        })
    }

    pub fn get_item(&self, id: &str) -> Result<Option<Item>, String> {
        self.with(|c| c.query_row(&format!("SELECT {ITEM_COLUMNS} FROM items WHERE id = ?1"), [id], item_from_row).optional())
    }

    /// Returns the id of an item with the same DOI, arXiv id or title.
    pub fn find_duplicate(&self, item: &Item) -> Result<Option<String>, String> {
        self.with(|c| {
            if !item.doi.is_empty() {
                let found = c
                    .query_row("SELECT id FROM items WHERE lower(doi) = lower(?1) AND id != ?2", [&item.doi, &item.id], |r| r.get(0))
                    .optional()?;
                if found.is_some() {
                    return Ok(found);
                }
            }
            if !item.arxiv_id.is_empty() {
                let found = c
                    .query_row("SELECT id FROM items WHERE arxiv_id = ?1 AND id != ?2", [&item.arxiv_id, &item.id], |r| r.get(0))
                    .optional()?;
                if found.is_some() {
                    return Ok(found);
                }
            }
            let fp = title_fingerprint(&item.title);
            if fp.len() < 12 {
                return Ok(None);
            }
            let mut stmt = c.prepare("SELECT id, title FROM items WHERE id != ?1")?;
            let rows = stmt.query_map([&item.id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
            for row in rows {
                let (id, title) = row?;
                if title_fingerprint(&title) == fp {
                    return Ok(Some(id));
                }
            }
            Ok(None)
        })
    }

    /// Inserts or updates an item, assigning an id and citation key if missing,
    /// and regenerating its BibTeX. Returns the saved item.
    pub fn save_item(&self, item: &Item) -> Result<Item, String> {
        self.with(|c| {
            let mut it = item.clone();
            let now = now_ms();
            if it.id.is_empty() {
                it.id = new_id();
                it.date_added = now;
            }
            if it.item_type.is_empty() {
                it.item_type = "article".into();
            }
            if it.read_status.is_empty() {
                it.read_status = "unread".into();
            }
            it.date_modified = now;
            let key_taken = |k: &str| {
                c.query_row("SELECT 1 FROM items WHERE citekey = ?1 AND id != ?2", [k, &it.id], |_| Ok(()))
                    .optional()
                    .map(|o| o.is_some())
                    .unwrap_or(true)
            };
            let citekey = it.citekey.trim().to_string();
            it.citekey = if citekey.is_empty() || key_taken(&citekey) { bibtex::make_citekey(&it, &key_taken) } else { citekey };
            let bib = bibtex::to_bibtex(&it);
            let creators = serde_json::to_string(&it.creators).unwrap_or_else(|_| "[]".into());
            if it.date_added == 0 {
                it.date_added = now;
            }
            c.execute(
                "INSERT INTO items (id, item_type, title, creators, year, venue, volume, issue, pages, publisher, doi,
                    arxiv_id, url, abstract, citekey, extra, starred, read_status, bibtex, date_added, date_modified)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21)
                 ON CONFLICT(id) DO UPDATE SET item_type = ?2, title = ?3, creators = ?4, year = ?5, venue = ?6,
                    volume = ?7, issue = ?8, pages = ?9, publisher = ?10, doi = ?11, arxiv_id = ?12, url = ?13,
                    abstract = ?14, citekey = ?15, extra = ?16, starred = ?17, read_status = ?18, bibtex = ?19,
                    date_modified = ?21",
                params![
                    it.id, it.item_type, it.title, creators, it.year, it.venue, it.volume, it.issue, it.pages,
                    it.publisher, it.doi, it.arxiv_id, it.url, it.abstract_text, it.citekey, it.extra, it.starred,
                    it.read_status, bib, it.date_added, it.date_modified
                ],
            )?;
            Ok(it)
        })
    }

    pub fn delete_items(&self, ids: &[String]) -> Result<(), String> {
        self.with(|c| {
            for id in ids {
                if c.execute("DELETE FROM items WHERE id = ?1", [id])? > 0 {
                    tombstone(c, "item", id)?;
                }
            }
            Ok(())
        })
    }

    pub fn bibtex_for(&self, ids: &[String]) -> Result<String, String> {
        self.with(|c| {
            let mut out = Vec::new();
            for id in ids {
                if let Some(b) = c.query_row("SELECT bibtex FROM items WHERE id = ?1", [id], |r| r.get::<_, String>(0)).optional()? {
                    out.push(b);
                }
            }
            Ok(if out.is_empty() { String::new() } else { format!("{}\n", out.join("\n\n")) })
        })
    }

    // ---------- Tags ----------

    pub fn set_tags(&self, item_id: &str, tags: &[String]) -> Result<(), String> {
        self.with(|c| {
            c.execute("DELETE FROM tags WHERE item_id = ?1", [item_id])?;
            for t in tags.iter().map(|t| t.trim()).filter(|t| !t.is_empty()) {
                c.execute("INSERT OR IGNORE INTO tags (item_id, tag) VALUES (?1, ?2)", [item_id, t])?;
            }
            touch_item(c, item_id)
        })
    }

    pub fn rename_tag(&self, from: &str, to: &str) -> Result<(), String> {
        self.with(|c| {
            let to = to.trim();
            c.execute("UPDATE items SET date_modified = ?2 WHERE id IN (SELECT item_id FROM tags WHERE tag = ?1)", params![from, now_ms()])?;
            if to.is_empty() {
                c.execute("DELETE FROM tags WHERE tag = ?1", [from])?;
            } else {
                c.execute("UPDATE OR IGNORE tags SET tag = ?2 WHERE tag = ?1", [from, to])?;
                c.execute("DELETE FROM tags WHERE tag = ?1", [from])?;
            }
            Ok(())
        })
    }

    // ---------- Collections ----------

    pub fn list_collections(&self) -> Result<Vec<Collection>, String> {
        self.with(|c| {
            let mut stmt = c.prepare("SELECT id, name, parent_id FROM collections ORDER BY name COLLATE NOCASE")?;
            let rows = stmt.query_map([], |r| Ok(Collection { id: r.get(0)?, name: r.get(1)?, parent_id: r.get(2)? }))?;
            rows.collect()
        })
    }

    pub fn create_collection(&self, name: &str, parent_id: Option<&str>) -> Result<Collection, String> {
        let coll = Collection { id: new_id(), name: name.trim().to_string(), parent_id: parent_id.map(String::from) };
        self.with(|c| {
            c.execute(
                "INSERT INTO collections (id, name, parent_id, modified) VALUES (?1, ?2, ?3, ?4)",
                params![coll.id, coll.name, coll.parent_id, now_ms()],
            )
        })?;
        Ok(coll)
    }

    pub fn rename_collection(&self, id: &str, name: &str) -> Result<(), String> {
        self.with(|c| c.execute("UPDATE collections SET name = ?2, modified = ?3 WHERE id = ?1", params![id, name.trim(), now_ms()]).map(|_| ()))
    }

    /// Deletes a collection and its subcollections. Items stay in the library.
    pub fn delete_collection(&self, id: &str) -> Result<(), String> {
        self.with(|c| {
            let mut stmt = c.prepare(
                "WITH RECURSIVE tree(id) AS (
                    SELECT ?1 UNION SELECT collections.id FROM collections JOIN tree ON collections.parent_id = tree.id
                 ) SELECT id FROM tree",
            )?;
            let ids: Vec<String> = stmt.query_map([id], |r| r.get(0))?.collect::<Result<_, _>>()?;
            for i in &ids {
                tombstone(c, "collection", i)?;
            }
            c.execute("DELETE FROM collections WHERE id = ?1", [id]).map(|_| ())
        })
    }

    pub fn add_to_collection(&self, item_ids: &[String], collection_id: &str) -> Result<(), String> {
        self.with(|c| {
            for id in item_ids {
                if c.execute("INSERT OR IGNORE INTO item_collections (item_id, collection_id) VALUES (?1, ?2)", [id, collection_id])? > 0 {
                    touch_item(c, id)?;
                }
            }
            Ok(())
        })
    }

    pub fn remove_from_collection(&self, item_ids: &[String], collection_id: &str) -> Result<(), String> {
        self.with(|c| {
            for id in item_ids {
                if c.execute("DELETE FROM item_collections WHERE item_id = ?1 AND collection_id = ?2", [id, collection_id])? > 0 {
                    touch_item(c, id)?;
                }
            }
            Ok(())
        })
    }

    pub fn list_notes(&self, item_id: &str) -> Result<Vec<Note>, String> {
        self.with(|c| {
            let mut stmt =
                c.prepare("SELECT id, item_id, content, created_at, updated_at FROM notes WHERE item_id = ?1 ORDER BY created_at")?;
            let rows = stmt.query_map([item_id], |r| {
                Ok(Note { id: r.get(0)?, item_id: r.get(1)?, content: r.get(2)?, created_at: r.get(3)?, updated_at: r.get(4)? })
            })?;
            rows.collect()
        })
    }

    pub fn save_note(&self, item_id: &str, id: Option<&str>, content: &str) -> Result<Note, String> {
        let now = now_ms();
        let id = id.map(String::from).unwrap_or_else(new_id);
        self.with(|c| {
            c.execute(
                "INSERT INTO notes (id, item_id, content, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?4)
                 ON CONFLICT(id) DO UPDATE SET content = ?3, updated_at = ?4",
                params![id, item_id, content, now],
            )?;
            c.query_row("SELECT id, item_id, content, created_at, updated_at FROM notes WHERE id = ?1", [&id], |r| {
                Ok(Note { id: r.get(0)?, item_id: r.get(1)?, content: r.get(2)?, created_at: r.get(3)?, updated_at: r.get(4)? })
            })
        })
    }

    pub fn delete_note(&self, id: &str) -> Result<(), String> {
        self.with(|c| {
            if c.execute("DELETE FROM notes WHERE id = ?1", [id])? > 0 {
                tombstone(c, "note", id)?;
            }
            Ok(())
        })
    }

    // ---------- Attachments ----------

    pub fn list_attachments(&self, item_id: &str) -> Result<Vec<Attachment>, String> {
        self.with(|c| {
            let mut stmt = c.prepare("SELECT id, item_id, filename, added_at FROM attachments WHERE item_id = ?1 ORDER BY added_at")?;
            let rows = stmt.query_map([item_id], |r| {
                Ok(Attachment { id: r.get(0)?, item_id: r.get(1)?, filename: r.get(2)?, added_at: r.get(3)? })
            })?;
            rows.collect()
        })
    }

    pub fn get_attachment(&self, id: &str) -> Result<Option<Attachment>, String> {
        self.with(|c| {
            c.query_row("SELECT id, item_id, filename, added_at FROM attachments WHERE id = ?1", [id], |r| {
                Ok(Attachment { id: r.get(0)?, item_id: r.get(1)?, filename: r.get(2)?, added_at: r.get(3)? })
            })
            .optional()
        })
    }

    pub fn add_attachment(&self, a: &Attachment) -> Result<(), String> {
        self.with(|c| {
            c.execute(
                "INSERT INTO attachments (id, item_id, filename, added_at) VALUES (?1, ?2, ?3, ?4)",
                params![a.id, a.item_id, a.filename, a.added_at],
            )
            .map(|_| ())
        })
    }

    pub fn delete_attachment(&self, id: &str) -> Result<(), String> {
        self.with(|c| c.execute("DELETE FROM attachments WHERE id = ?1", [id]).map(|_| ()))
    }

    // ---------- Suggestions ----------

    pub fn suggestion_exists(&self, id: &str) -> Result<bool, String> {
        self.with(|c| c.query_row("SELECT 1 FROM suggestions WHERE id = ?1", [id], |_| Ok(())).optional().map(|o| o.is_some()))
    }

    pub fn insert_suggestion(&self, s: &Suggestion) -> Result<(), String> {
        let paper = serde_json::to_string(&s.paper).map_err(|e| e.to_string())?;
        let kws = serde_json::to_string(&s.matched_keywords).map_err(|e| e.to_string())?;
        self.with(|c| {
            c.execute(
                "INSERT OR IGNORE INTO suggestions (id, source, paper, pdf_url, published, matched_keywords, score, summary,
                    reason, status, fetched_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                params![s.id, s.source, paper, s.pdf_url, s.published, kws, s.score, s.summary, s.reason, s.status, s.fetched_at],
            )
            .map(|_| ())
        })
    }

    pub fn list_suggestions(&self, status: &str) -> Result<Vec<Suggestion>, String> {
        self.with(|c| {
            let mut stmt = c.prepare(
                "SELECT id, source, paper, pdf_url, published, matched_keywords, score, summary, reason, status, fetched_at
                 FROM suggestions WHERE status = ?1 ORDER BY score DESC, published DESC",
            )?;
            let rows = stmt.query_map([status], |r| {
                let paper: String = r.get(2)?;
                let kws: String = r.get(5)?;
                Ok(Suggestion {
                    id: r.get(0)?,
                    source: r.get(1)?,
                    paper: serde_json::from_str(&paper).unwrap_or_default(),
                    pdf_url: r.get(3)?,
                    published: r.get(4)?,
                    matched_keywords: serde_json::from_str(&kws).unwrap_or_default(),
                    score: r.get(6)?,
                    summary: r.get(7)?,
                    reason: r.get(8)?,
                    status: r.get(9)?,
                    fetched_at: r.get(10)?,
                })
            })?;
            rows.collect()
        })
    }

    pub fn get_suggestion(&self, id: &str) -> Result<Option<Suggestion>, String> {
        Ok(self.list_suggestions("new")?.into_iter().find(|s| s.id == id))
    }

    pub fn set_suggestion_status(&self, ids: &[String], status: &str) -> Result<(), String> {
        self.with(|c| {
            for id in ids {
                c.execute("UPDATE suggestions SET status = ?2, status_changed = ?3 WHERE id = ?1", params![id, status, now_ms()])?;
            }
            Ok(())
        })
    }

    /// Forgets dismissed suggestions older than `days`, so the table doesn't grow forever.
    /// Their ids are still remembered for 'days' so the same paper isn't suggested twice.
    pub fn prune_suggestions(&self, days: i64) -> Result<(), String> {
        let cutoff = now_ms() - days * 86_400_000;
        self.with(|c| c.execute("DELETE FROM suggestions WHERE status != 'new' AND fetched_at < ?1", [cutoff]).map(|_| ()))
    }

    pub fn count_new_suggestions(&self, min_score: f64) -> Result<i64, String> {
        self.with(|c| c.query_row("SELECT count(*) FROM suggestions WHERE status = 'new' AND score >= ?1", [min_score], |r| r.get(0)))
    }

    /// Titles of the most recently added items, used to describe the user's interests to Claude.
    pub fn recent_titles(&self, limit: i64) -> Result<Vec<String>, String> {
        self.with(|c| {
            let mut stmt = c.prepare("SELECT title FROM items WHERE title != '' ORDER BY date_added DESC LIMIT ?1")?;
            let rows = stmt.query_map([limit], |r| r.get(0))?;
            rows.collect()
        })
    }

    // ---------- Auto-exported .bib files ----------

    pub fn list_bib_exports(&self) -> Result<Vec<BibExport>, String> {
        self.with(|c| {
            let mut stmt = c.prepare("SELECT id, collection_id, path, last_written FROM bib_exports ORDER BY path")?;
            let rows = stmt.query_map([], |r| {
                Ok(BibExport { id: r.get(0)?, collection_id: r.get(1)?, path: r.get(2)?, last_written: r.get(3)? })
            })?;
            rows.collect()
        })
    }

    pub fn add_bib_export(&self, collection_id: Option<&str>, path: &str) -> Result<BibExport, String> {
        let e = BibExport { id: new_id(), collection_id: collection_id.map(String::from), path: path.into(), last_written: 0 };
        self.with(|c| {
            c.execute("DELETE FROM bib_exports WHERE path = ?1", [path])?;
            c.execute(
                "INSERT INTO bib_exports (id, collection_id, path) VALUES (?1, ?2, ?3)",
                params![e.id, e.collection_id, e.path],
            )
        })?;
        Ok(e)
    }

    pub fn delete_bib_export(&self, id: &str) -> Result<(), String> {
        self.with(|c| c.execute("DELETE FROM bib_exports WHERE id = ?1", [id]).map(|_| ()))
    }

    pub fn mark_bib_written(&self, id: &str) -> Result<(), String> {
        self.with(|c| c.execute("UPDATE bib_exports SET last_written = ?2 WHERE id = ?1", params![id, now_ms()]).map(|_| ()))
    }

    /// The .bib contents for a collection (and its subcollections) or, with
    /// `None`, the whole library, sorted by citation key.
    pub fn bibtex_for_collection(&self, collection_id: Option<&str>) -> Result<String, String> {
        self.with(|c| {
            let entries: Vec<String> = match collection_id {
                None => {
                    let mut stmt = c.prepare("SELECT bibtex FROM items ORDER BY citekey")?;
                    let rows = stmt.query_map([], |r| r.get(0))?;
                    rows.collect::<Result<_, _>>()?
                }
                Some(id) => {
                    let mut stmt = c.prepare(
                        "WITH RECURSIVE tree(id) AS (
                            SELECT ?1 UNION SELECT collections.id FROM collections JOIN tree ON collections.parent_id = tree.id
                         )
                         SELECT DISTINCT items.bibtex, items.citekey FROM items
                         JOIN item_collections ic ON ic.item_id = items.id
                         WHERE ic.collection_id IN (SELECT id FROM tree)
                         ORDER BY items.citekey",
                    )?;
                    let rows = stmt.query_map([id], |r| r.get(0))?;
                    rows.collect::<Result<_, _>>()?
                }
            };
            Ok(if entries.is_empty() { String::new() } else { format!("{}\n", entries.join("\n\n")) })
        })
    }

    // ---------- Settings ----------

    pub fn get_value(&self, key: &str) -> Result<Option<String>, String> {
        self.with(|c| c.query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| r.get(0)).optional())
    }

    pub fn set_value(&self, key: &str, value: &str) -> Result<(), String> {
        self.with(|c| {
            c.execute("INSERT INTO settings (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = ?2", [key, value])
                .map(|_| ())
        })
    }

    pub fn settings(&self) -> Result<Settings, String> {
        Ok(self.get_value("settings")?.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default())
    }

    pub fn save_settings(&self, s: &Settings) -> Result<(), String> {
        self.set_value("settings", &serde_json::to_string(s).map_err(|e| e.to_string())?)?;
        self.set_value("settings_modified", &now_ms().to_string())
    }

    /// Changes made through this connection since it was opened (sync writes when this moves).
    pub fn total_changes(&self) -> u64 {
        self.with(|c| Ok(c.total_changes())).unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paper(title: &str, doi: &str) -> Item {
        Item {
            title: title.into(),
            doi: doi.into(),
            year: "2024".into(),
            creators: vec![Creator { family: "Shu".into(), given: "C.-W.".into() }],
            ..Default::default()
        }
    }

    #[test]
    fn save_assigns_unique_citekeys_and_bibtex() {
        let db = Db::in_memory();
        let a = db.save_item(&paper("High order WENO schemes", "10.1/a")).unwrap();
        let b = db.save_item(&paper("High order WENO schemes revisited", "10.1/b")).unwrap();
        assert_eq!(a.citekey, "shu2024high");
        assert_eq!(b.citekey, "shu2024higha");
        // Re-saving keeps the key.
        let a2 = db.save_item(&a).unwrap();
        assert_eq!(a2.citekey, "shu2024high");
        assert!(db.bibtex_for(&[a.id.clone()]).unwrap().contains("@article{shu2024high,"));
    }

    #[test]
    fn duplicates_by_doi_and_title() {
        let db = Db::in_memory();
        let a = db.save_item(&paper("Entropy stable discontinuous Galerkin", "10.1/X")).unwrap();
        assert_eq!(db.find_duplicate(&paper("other", "10.1/x")).unwrap(), Some(a.id.clone()));
        assert_eq!(db.find_duplicate(&paper("Entropy-stable discontinuous Galerkin.", "")).unwrap(), Some(a.id));
        assert_eq!(db.find_duplicate(&paper("Something new entirely", "")).unwrap(), None);
    }

    #[test]
    fn tags_collections_and_cascade() {
        let db = Db::in_memory();
        let a = db.save_item(&paper("A paper about multigrid", "")).unwrap();
        db.set_tags(&a.id, &["mg".into(), " solvers ".into(), "".into()]).unwrap();
        let coll = db.create_collection("Thesis", None).unwrap();
        db.add_to_collection(&[a.id.clone()], &coll.id).unwrap();
        let items = db.list_items().unwrap();
        assert_eq!(items[0].tags, ["mg", "solvers"]);
        assert_eq!(items[0].collections, [coll.id.clone()]);
        db.delete_collection(&coll.id).unwrap();
        assert!(db.list_items().unwrap()[0].collections.is_empty());
        db.delete_items(&[a.id]).unwrap();
        assert!(db.list_items().unwrap().is_empty());
    }

    #[test]
    fn collection_bib_includes_subcollections() {
        let db = Db::in_memory();
        let a = db.save_item(&paper("Zebra paper on WENO", "10.1/a")).unwrap();
        let b = db.save_item(&paper("Alpha paper on limiters", "10.1/b")).unwrap();
        let _c = db.save_item(&paper("Not in the collection", "10.1/c")).unwrap();
        let parent = db.create_collection("Thesis", None).unwrap();
        let child = db.create_collection("Chapter 2", Some(&parent.id)).unwrap();
        db.add_to_collection(&[a.id.clone()], &parent.id).unwrap();
        db.add_to_collection(&[b.id.clone()], &child.id).unwrap();
        let bib = db.bibtex_for_collection(Some(&parent.id)).unwrap();
        assert_eq!(bib.matches("@article{").count(), 2);
        assert!(bib.find("shu2024alpha").unwrap() < bib.find("shu2024zebra").unwrap());
        assert_eq!(db.bibtex_for_collection(None).unwrap().matches("@article{").count(), 3);
        let e = db.add_bib_export(Some(&parent.id), "/tmp/x.bib").unwrap();
        assert_eq!(db.list_bib_exports().unwrap()[0].id, e.id);
        db.delete_collection(&parent.id).unwrap();
        assert!(db.list_bib_exports().unwrap().is_empty());
    }

    #[test]
    fn suggestions_round_trip() {
        let db = Db::in_memory();
        let s = Suggestion { id: "arxiv:1".into(), source: "arXiv".into(), score: 7.0, status: "new".into(), ..Default::default() };
        db.insert_suggestion(&s).unwrap();
        db.insert_suggestion(&s).unwrap();
        assert!(db.suggestion_exists("arxiv:1").unwrap());
        assert_eq!(db.count_new_suggestions(5.0).unwrap(), 1);
        db.set_suggestion_status(&["arxiv:1".into()], "dismissed").unwrap();
        assert_eq!(db.count_new_suggestions(0.0).unwrap(), 0);
    }

    #[test]
    fn notes_and_attachments_cascade() {
        let db = Db::in_memory();
        let a = db.save_item(&paper("A paper with a note", "10.1/n")).unwrap();
        let n = db.save_note(&a.id, None, "first").unwrap();
        db.save_note(&a.id, Some(&n.id), "edited").unwrap();
        assert_eq!(db.list_notes(&a.id).unwrap()[0].content, "edited");
        db.add_attachment(&Attachment { id: "att".into(), item_id: a.id.clone(), filename: "a.pdf".into(), added_at: 0 }).unwrap();
        assert!(db.list_items().unwrap()[0].has_pdf);
        db.delete_items(&[a.id.clone()]).unwrap();
        assert!(db.list_notes(&a.id).unwrap().is_empty());
        assert!(db.get_attachment("att").unwrap().is_none());
    }

    #[test]
    fn settings_round_trip_and_defaults() {
        let db = Db::in_memory();
        let s = db.settings().unwrap();
        assert!(!s.onboarded && s.provider.is_empty() && s.keywords.is_empty());
        assert_eq!(s.arxiv_categories, ["math.NA"]);
        assert_eq!(s.journals.len(), 17);
        assert_eq!(s.journals[0], Journal { name: "Journal of Computational Physics".into(), issn: "0021-9991".into() });
        db.save_settings(&Settings { provider: "gemini".into(), keywords: vec!["CRISPR".into()], onboarded: true, ..s }).unwrap();
        let s = db.settings().unwrap();
        assert_eq!((s.provider.as_str(), s.keywords.len(), s.onboarded), ("gemini", 1, true));
    }
}
