//! Library sync through a shared folder: a folder inside Dropbox (or Google
//! Drive, OneDrive, iCloud Drive, Syncthing), whose own app moves the files.
//!
//! Each computer writes only its own file, `lectio-<device id>.json`, so two
//! computers never write the same file. It holds the library without PDFs, API
//! keys or .bib paths: items with their tags and collections, collections,
//! notes, inbox suggestions, interests and remembered deletions. Every
//! computer merges the other files into its own database: the newer change
//! wins (by modification time), deletions travel as tombstones, and the same
//! paper added on two computers is kept once.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::bibtex;
use crate::db::{item_from_row, Db, ITEM_COLUMNS};
use crate::models::*;

const FILE_PREFIX: &str = "lectio-";
const FORMAT: u32 = 1;

// ---------- Settings of this computer (never synced) ----------

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SyncConfig {
    /// The shared folder, or "" when sync is off.
    pub folder: String,
    pub device_id: String,
    pub device_name: String,
}

fn config_path(config_dir: &Path) -> PathBuf {
    config_dir.join("lectio").join("sync.json")
}

/// This computer's sync settings, creating its device id on first use.
pub fn load_config(config_dir: &Path) -> SyncConfig {
    let mut cfg: SyncConfig =
        std::fs::read_to_string(config_path(config_dir)).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    if cfg.device_id.is_empty() {
        cfg.device_id = new_id()[..12].to_string();
        cfg.device_name = host_name();
        let _ = save_config(config_dir, &cfg);
    }
    cfg
}

pub fn save_config(config_dir: &Path, cfg: &SyncConfig) -> Result<(), String> {
    let path = config_path(config_dir);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::write(&path, serde_json::to_string_pretty(cfg).unwrap_or_default()).map_err(|e| e.to_string())
}

fn host_name() -> String {
    let from_file = std::fs::read_to_string("/etc/hostname").ok();
    let name = from_file.or_else(|| {
        let cmd = if cfg!(target_os = "macos") { ("scutil", vec!["--get", "ComputerName"]) } else { ("hostname", vec![]) };
        std::process::Command::new(cmd.0).args(cmd.1).output().ok().map(|o| String::from_utf8_lossy(&o.stdout).to_string())
    });
    let name = name.unwrap_or_default().trim().to_string();
    if name.is_empty() { "This computer".into() } else { name }
}

/// `~/Dropbox/Apps/Lectio` when a Dropbox folder exists, to offer as the default.
pub fn suggested_folder() -> Option<String> {
    let home = std::env::var_os("HOME").map(PathBuf::from)?;
    ["Dropbox", "Library/CloudStorage/Dropbox"]
        .iter()
        .map(|d| home.join(d))
        .find(|d| d.is_dir())
        .map(|d| d.join("Apps").join("Lectio").to_string_lossy().to_string())
}

// ---------- The file each computer writes ----------

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SnapCollection {
    pub id: String,
    pub name: String,
    pub parent_id: Option<String>,
    pub modified: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SnapSuggestion {
    #[serde(flatten)]
    pub s: Suggestion,
    pub status_changed: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Tombstone {
    /// "item", "collection" or "note".
    pub kind: String,
    pub id: String,
    pub deleted_at: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Snapshot {
    pub format: u32,
    pub device_id: String,
    pub device_name: String,
    pub written_at: i64,
    pub app_version: String,
    pub items: Vec<Item>,
    pub collections: Vec<SnapCollection>,
    pub notes: Vec<Note>,
    pub suggestions: Vec<SnapSuggestion>,
    pub tombstones: Vec<Tombstone>,
    pub settings: Option<serde_json::Value>,
    pub settings_modified: i64,
    pub last_digest: i64,
    pub last_report: Option<String>,
}

/// What a merge did to items, so their PDF folders can follow.
#[derive(Debug, Default)]
pub struct MergeOutcome {
    pub changed: bool,
    /// Items deleted on another computer.
    pub removed_items: Vec<String>,
    /// (old id, new id): a duplicate of a paper added on another computer was folded into it.
    pub moved_items: Vec<(String, String)>,
}

fn value_i64(c: &Connection, key: &str) -> rusqlite::Result<i64> {
    let v: Option<String> = c.query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| r.get(0)).optional()?;
    Ok(v.and_then(|v| v.parse().ok()).unwrap_or(0))
}

fn set_value(c: &Connection, key: &str, value: &str) -> rusqlite::Result<()> {
    c.execute("INSERT INTO settings (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = ?2", [key, value]).map(|_| ())
}

fn tombstone_at(c: &Connection, kind: &str, id: &str) -> rusqlite::Result<Option<i64>> {
    c.query_row("SELECT deleted_at FROM tombstones WHERE kind = ?1 AND id = ?2", [kind, id], |r| r.get(0)).optional()
}

/// Records a deletion, keeping the later time if one is already known. Changes nothing when it is.
fn record_tombstone(c: &Connection, kind: &str, id: &str, at: i64) -> rusqlite::Result<()> {
    c.execute(
        "INSERT INTO tombstones (kind, id, deleted_at) VALUES (?1, ?2, ?3)
         ON CONFLICT(kind, id) DO UPDATE SET deleted_at = excluded.deleted_at WHERE excluded.deleted_at > deleted_at",
        params![kind, id, at],
    )
    .map(|_| ())
}

/// Sort key deciding which of two copies of a paper (or of two papers claiming
/// one citation key) is kept: the earlier added, then the smaller id. Every
/// computer decides the same way, so they agree without talking to each other.
fn rank(date_added: i64, id: &str) -> (i64, String) {
    (date_added, id.to_string())
}

fn get_item(c: &Connection, id: &str) -> rusqlite::Result<Option<Item>> {
    c.query_row(&format!("SELECT {ITEM_COLUMNS} FROM items WHERE id = ?1"), [id], item_from_row).optional()
}

fn key_taken(c: &Connection, key: &str, except: &[&str]) -> bool {
    let mut stmt = match c.prepare("SELECT id FROM items WHERE citekey = ?1") {
        Ok(s) => s,
        Err(_) => return true,
    };
    let ids: Vec<String> = stmt.query_map([key], |r| r.get(0)).map(|rows| rows.filter_map(Result::ok).collect()).unwrap_or_default();
    ids.iter().any(|id| !except.contains(&id.as_str()))
}

/// Gives `item` a citation key no other item has, keeping it when it is free.
fn free_citekey(c: &Connection, item: &Item) -> String {
    let taken = |k: &str| key_taken(c, k, &[&item.id]);
    if !item.citekey.is_empty() && !taken(&item.citekey) {
        return item.citekey.clone();
    }
    bibtex::make_citekey(item, &taken)
}

/// Writes an item from another computer, with its tags and collections.
/// The item's modification time is kept, so the copies stay equal.
fn write_item(c: &Connection, r: &Item) -> rusqlite::Result<()> {
    let mut it = r.clone();
    // Another item may hold the same citation key: the earlier one keeps it.
    let other: Option<(String, i64)> = c
        .query_row("SELECT id, date_added FROM items WHERE citekey = ?1 AND id != ?2", [&it.citekey, &it.id], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })
        .optional()?;
    if let Some((oid, oadded)) = other {
        if rank(it.date_added, &it.id) < rank(oadded, &oid) {
            if let Some(mut o) = get_item(c, &oid)? {
                let taken = |k: &str| k == it.citekey || key_taken(c, k, &[&oid]);
                o.citekey = bibtex::make_citekey(&o, &taken);
                c.execute("UPDATE items SET citekey = ?2, bibtex = ?3 WHERE id = ?1", params![oid, o.citekey, bibtex::to_bibtex(&o)])?;
            }
        } else {
            it.citekey = String::new();
            it.citekey = free_citekey(c, &it);
        }
    } else if it.citekey.is_empty() {
        it.citekey = free_citekey(c, &it);
    }
    let creators = serde_json::to_string(&it.creators).unwrap_or_else(|_| "[]".into());
    c.execute(
        "INSERT INTO items (id, item_type, title, creators, year, venue, volume, issue, pages, publisher, doi,
            arxiv_id, url, abstract, citekey, extra, starred, read_status, bibtex, date_added, date_modified)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21)
         ON CONFLICT(id) DO UPDATE SET item_type = ?2, title = ?3, creators = ?4, year = ?5, venue = ?6,
            volume = ?7, issue = ?8, pages = ?9, publisher = ?10, doi = ?11, arxiv_id = ?12, url = ?13,
            abstract = ?14, citekey = ?15, extra = ?16, starred = ?17, read_status = ?18, bibtex = ?19,
            date_added = ?20, date_modified = ?21",
        params![
            it.id, it.item_type, it.title, creators, it.year, it.venue, it.volume, it.issue, it.pages, it.publisher,
            it.doi, it.arxiv_id, it.url, it.abstract_text, it.citekey, it.extra, it.starred, it.read_status,
            bibtex::to_bibtex(&it), it.date_added, it.date_modified
        ],
    )?;
    c.execute("DELETE FROM tags WHERE item_id = ?1", [&it.id])?;
    for t in &it.tags {
        c.execute("INSERT OR IGNORE INTO tags (item_id, tag) VALUES (?1, ?2)", [&it.id, t])?;
    }
    c.execute("DELETE FROM item_collections WHERE item_id = ?1", [&it.id])?;
    add_memberships(c, &it.id, &it.collections)?;
    Ok(())
}

/// Adds an item to the collections that exist here. Returns how many were new.
fn add_memberships(c: &Connection, item_id: &str, collections: &[String]) -> rusqlite::Result<usize> {
    let mut n = 0;
    for coll in collections {
        let exists = c.query_row("SELECT 1 FROM collections WHERE id = ?1", [coll], |_| Ok(())).optional()?.is_some();
        if exists {
            n += c.execute("INSERT OR IGNORE INTO item_collections (item_id, collection_id) VALUES (?1, ?2)", [item_id, coll])?;
        }
    }
    Ok(n)
}

/// A different item here that is the same paper (same DOI or arXiv id).
fn same_paper(c: &Connection, r: &Item) -> rusqlite::Result<Option<(String, i64)>> {
    if !r.doi.is_empty() {
        let found = c
            .query_row("SELECT id, date_added FROM items WHERE lower(doi) = lower(?1) AND id != ?2", [&r.doi, &r.id], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .optional()?;
        if found.is_some() {
            return Ok(found);
        }
    }
    if !r.arxiv_id.is_empty() {
        return c
            .query_row("SELECT id, date_added FROM items WHERE arxiv_id = ?1 AND id != ?2", [&r.arxiv_id, &r.id], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .optional();
    }
    Ok(None)
}

fn merge_item(c: &Connection, r: &Item, out: &mut MergeOutcome, item_map: &mut HashMap<String, String>) -> rusqlite::Result<()> {
    if tombstone_at(c, "item", &r.id)?.is_some_and(|d| d >= r.date_modified) {
        return Ok(());
    }
    let local: Option<i64> = c.query_row("SELECT date_modified FROM items WHERE id = ?1", [&r.id], |row| row.get(0)).optional()?;
    if let Some(modified) = local {
        if r.date_modified > modified {
            write_item(c, r)?;
        }
        return Ok(());
    }
    let Some((dup, dup_added)) = same_paper(c, r)? else {
        return write_item(c, r);
    };
    let now = now_ms();
    if rank(dup_added, &dup) <= rank(r.date_added, &r.id) {
        // The copy here is kept: forget the other one, keep its tags and collections.
        record_tombstone(c, "item", &r.id, now.max(r.date_modified))?;
        let mut added = 0;
        for t in &r.tags {
            added += c.execute("INSERT OR IGNORE INTO tags (item_id, tag) VALUES (?1, ?2)", [&dup, t])?;
        }
        added += add_memberships(c, &dup, &r.collections)?;
        if added > 0 {
            c.execute("UPDATE items SET date_modified = ?2 WHERE id = ?1", params![dup, now])?;
        }
        item_map.insert(r.id.clone(), dup);
    } else {
        // The other copy is kept: move this one's tags, collections, notes and PDFs to it.
        let old = get_item(c, &dup)?.unwrap_or_default();
        let old_modified = old.date_modified;
        c.execute("UPDATE items SET citekey = citekey || '~' || id WHERE id = ?1", [&dup])?;
        write_item(c, r)?;
        let mut added = c.execute("INSERT OR IGNORE INTO tags (item_id, tag) SELECT ?2, tag FROM tags WHERE item_id = ?1", [&dup, &r.id])?;
        added += c.execute(
            "INSERT OR IGNORE INTO item_collections (item_id, collection_id) SELECT ?2, collection_id FROM item_collections WHERE item_id = ?1",
            [&dup, &r.id],
        )?;
        // The kept copy gained tags or collections: make it newer so they reach the other computer.
        if added > 0 {
            c.execute("UPDATE items SET date_modified = ?2 WHERE id = ?1", params![r.id, now])?;
        }
        c.execute("UPDATE notes SET item_id = ?2 WHERE item_id = ?1", [&dup, &r.id])?;
        c.execute("UPDATE attachments SET item_id = ?2 WHERE item_id = ?1", [&dup, &r.id])?;
        c.execute("DELETE FROM items WHERE id = ?1", [&dup])?;
        record_tombstone(c, "item", &dup, now.max(old_modified))?;
        out.moved_items.push((dup, r.id.clone()));
    }
    Ok(())
}

impl Db {
    /// The library as this computer's sync file.
    pub fn export_snapshot(&self, cfg: &SyncConfig, app_version: &str) -> Result<Snapshot, String> {
        let items = self.list_items()?;
        self.with(|c| {
            let mut stmt = c.prepare("SELECT id, name, parent_id, modified FROM collections")?;
            let collections = stmt
                .query_map([], |r| Ok(SnapCollection { id: r.get(0)?, name: r.get(1)?, parent_id: r.get(2)?, modified: r.get(3)? }))?
                .collect::<Result<_, _>>()?;
            let mut stmt = c.prepare("SELECT id, item_id, content, created_at, updated_at FROM notes")?;
            let notes = stmt
                .query_map([], |r| {
                    Ok(Note { id: r.get(0)?, item_id: r.get(1)?, content: r.get(2)?, created_at: r.get(3)?, updated_at: r.get(4)? })
                })?
                .collect::<Result<_, _>>()?;
            let mut stmt = c.prepare(
                "SELECT id, source, paper, pdf_url, published, matched_keywords, score, summary, reason, status, fetched_at, status_changed
                 FROM suggestions",
            )?;
            let suggestions = stmt
                .query_map([], |r| {
                    let paper: String = r.get(2)?;
                    let kws: String = r.get(5)?;
                    Ok(SnapSuggestion {
                        s: Suggestion {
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
                        },
                        status_changed: r.get(11)?,
                    })
                })?
                .collect::<Result<_, _>>()?;
            let mut stmt = c.prepare("SELECT kind, id, deleted_at FROM tombstones")?;
            let tombstones = stmt
                .query_map([], |r| Ok(Tombstone { kind: r.get(0)?, id: r.get(1)?, deleted_at: r.get(2)? }))?
                .collect::<Result<_, _>>()?;
            let settings: Option<String> = c.query_row("SELECT value FROM settings WHERE key = 'settings'", [], |r| r.get(0)).optional()?;
            let last_report: Option<String> = c.query_row("SELECT value FROM settings WHERE key = 'last_report'", [], |r| r.get(0)).optional()?;
            Ok(Snapshot {
                format: FORMAT,
                device_id: cfg.device_id.clone(),
                device_name: cfg.device_name.clone(),
                written_at: now_ms(),
                app_version: app_version.into(),
                items,
                collections,
                notes,
                suggestions,
                tombstones,
                settings: settings.and_then(|s| serde_json::from_str(&s).ok()),
                settings_modified: value_i64(c, "settings_modified")?,
                last_digest: value_i64(c, "last_digest")?,
                last_report,
            })
        })
    }

    /// Merges another computer's sync file into this library. With `joining`
    /// (this computer just started syncing) its interests replace the ones here.
    pub fn merge_snapshot(&self, snap: &Snapshot, joining: bool) -> Result<MergeOutcome, String> {
        self.with(|c| {
            let before = c.total_changes();
            let tx = c.unchecked_transaction()?;
            let mut out = MergeOutcome::default();

            for t in &snap.tombstones {
                record_tombstone(&tx, &t.kind, &t.id, t.deleted_at)?;
            }

            // Collections, parents before children.
            let incoming: HashSet<&str> = snap.collections.iter().map(|c| c.id.as_str()).collect();
            let mut pending: Vec<&SnapCollection> = snap.collections.iter().collect();
            while !pending.is_empty() {
                let exists = |id: &str| tx.query_row("SELECT 1 FROM collections WHERE id = ?1", [id], |_| Ok(())).optional().map(|o| o.is_some());
                let mut ready = Vec::new();
                let mut later = Vec::new();
                for col in pending {
                    let parent_ready = match &col.parent_id {
                        None => true,
                        Some(p) => exists(p)? || !incoming.contains(p.as_str()),
                    };
                    if parent_ready { ready.push(col) } else { later.push(col) }
                }
                // A parent that can't be placed (deleted here, or a loop): place the rest at the top.
                let stuck = ready.is_empty();
                for col in if stuck { later.drain(..).collect() } else { ready } {
                    if tombstone_at(&tx, "collection", &col.id)?.is_some_and(|d| d >= col.modified) {
                        continue;
                    }
                    let parent = match &col.parent_id {
                        Some(p) if exists(p)? => Some(p.clone()),
                        _ => None,
                    };
                    let local: Option<i64> =
                        tx.query_row("SELECT modified FROM collections WHERE id = ?1", [&col.id], |r| r.get(0)).optional()?;
                    match local {
                        None => {
                            tx.execute(
                                "INSERT INTO collections (id, name, parent_id, modified) VALUES (?1, ?2, ?3, ?4)",
                                params![col.id, col.name, parent, col.modified],
                            )?;
                        }
                        Some(m) if col.modified > m => {
                            tx.execute(
                                "UPDATE collections SET name = ?2, parent_id = ?3, modified = ?4 WHERE id = ?1",
                                params![col.id, col.name, parent, col.modified],
                            )?;
                        }
                        _ => {}
                    }
                }
                pending = later;
            }

            let mut item_map: HashMap<String, String> = HashMap::new();
            for r in &snap.items {
                merge_item(&tx, r, &mut out, &mut item_map)?;
            }

            for n in &snap.notes {
                if tombstone_at(&tx, "note", &n.id)?.is_some_and(|d| d >= n.updated_at) {
                    continue;
                }
                let item_id = item_map.get(&n.item_id).cloned().unwrap_or_else(|| n.item_id.clone());
                let item_here = tx.query_row("SELECT 1 FROM items WHERE id = ?1", [&item_id], |_| Ok(())).optional()?.is_some();
                if !item_here {
                    continue;
                }
                let local: Option<i64> = tx.query_row("SELECT updated_at FROM notes WHERE id = ?1", [&n.id], |r| r.get(0)).optional()?;
                if local.is_none_or(|m| n.updated_at > m) {
                    tx.execute(
                        "INSERT INTO notes (id, item_id, content, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5)
                         ON CONFLICT(id) DO UPDATE SET item_id = ?2, content = ?3, updated_at = ?5",
                        params![n.id, item_id, n.content, n.created_at, n.updated_at],
                    )?;
                }
            }

            for ss in &snap.suggestions {
                let s = &ss.s;
                let local: Option<i64> =
                    tx.query_row("SELECT status_changed FROM suggestions WHERE id = ?1", [&s.id], |r| r.get(0)).optional()?;
                match local {
                    None => {
                        tx.execute(
                            "INSERT INTO suggestions (id, source, paper, pdf_url, published, matched_keywords, score, summary,
                                reason, status, fetched_at, status_changed)
                             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
                            params![
                                s.id,
                                s.source,
                                serde_json::to_string(&s.paper).unwrap_or_default(),
                                s.pdf_url,
                                s.published,
                                serde_json::to_string(&s.matched_keywords).unwrap_or_default(),
                                s.score,
                                s.summary,
                                s.reason,
                                s.status,
                                s.fetched_at,
                                ss.status_changed
                            ],
                        )?;
                    }
                    Some(m) if ss.status_changed > m => {
                        tx.execute(
                            "UPDATE suggestions SET status = ?2, status_changed = ?3 WHERE id = ?1",
                            params![s.id, s.status, ss.status_changed],
                        )?;
                    }
                    _ => {}
                }
            }

            // Deletions made on the other computer, unless the thing was changed here afterwards.
            for t in &snap.tombstones {
                match t.kind.as_str() {
                    "item" => {
                        if tx.execute("DELETE FROM items WHERE id = ?1 AND date_modified <= ?2", params![t.id, t.deleted_at])? > 0 {
                            out.removed_items.push(t.id.clone());
                        }
                    }
                    "collection" => {
                        tx.execute("DELETE FROM collections WHERE id = ?1 AND modified <= ?2", params![t.id, t.deleted_at])?;
                    }
                    "note" => {
                        tx.execute("DELETE FROM notes WHERE id = ?1 AND updated_at <= ?2", params![t.id, t.deleted_at])?;
                    }
                    _ => {}
                }
            }

            // Interests and the daily check: the newer settings win; starting at login stays per computer.
            let local_modified = value_i64(&tx, "settings_modified")?;
            if let Some(remote) = &snap.settings {
                if snap.settings_modified > local_modified || (joining && snap.settings_modified > 0) {
                    if let Ok(mut s) = serde_json::from_value::<Settings>(remote.clone()) {
                        let here: Option<Settings> = tx
                            .query_row("SELECT value FROM settings WHERE key = 'settings'", [], |r| r.get::<_, String>(0))
                            .optional()?
                            .and_then(|v| serde_json::from_str(&v).ok());
                        if let Some(h) = &here {
                            s.background = h.background;
                        }
                        if here.as_ref() != Some(&s) {
                            set_value(&tx, "settings", &serde_json::to_string(&s).unwrap_or_default())?;
                        }
                        if snap.settings_modified != local_modified {
                            set_value(&tx, "settings_modified", &snap.settings_modified.to_string())?;
                        }
                    }
                }
            }
            // A check that ran on another computer counts here too, so the AI isn't asked twice.
            if snap.last_digest > value_i64(&tx, "last_digest")? {
                set_value(&tx, "last_digest", &snap.last_digest.to_string())?;
                if let Some(r) = &snap.last_report {
                    set_value(&tx, "last_report", r)?;
                }
            }

            tx.commit()?;
            out.changed = c.total_changes() != before;
            Ok(out)
        })
    }
}

// ---------- Reading and writing the folder ----------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceInfo {
    pub name: String,
    pub written_at: i64,
}

#[derive(Default)]
struct Inner {
    /// Size and modification time of each file already merged.
    seen: HashMap<PathBuf, (SystemTime, u64)>,
    /// `Db::total_changes` when this computer's file was last written.
    written: Option<u64>,
    last_sync: i64,
    last_error: String,
    devices: HashMap<String, DeviceInfo>,
    /// Sync was just switched on: the first pass adopts the other computers' interests.
    joining: bool,
}

/// The pass lock keeps the background pass and a "Sync now" click from overlapping.
#[derive(Default)]
pub struct SyncState(Mutex<Inner>, Mutex<()>);

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncStatus {
    pub folder: String,
    pub device_name: String,
    pub last_sync: i64,
    pub error: String,
    /// The other computers whose files are in the folder.
    pub devices: Vec<DeviceInfo>,
    pub suggested_folder: Option<String>,
}

impl SyncState {
    pub fn status(&self, cfg: &SyncConfig) -> SyncStatus {
        let g = self.0.lock().unwrap_or_else(|p| p.into_inner());
        let mut devices: Vec<DeviceInfo> = g.devices.values().cloned().collect();
        devices.sort_by(|a, b| b.written_at.cmp(&a.written_at));
        SyncStatus {
            folder: cfg.folder.clone(),
            device_name: cfg.device_name.clone(),
            last_sync: g.last_sync,
            error: g.last_error.clone(),
            devices,
            suggested_folder: suggested_folder(),
        }
    }

    /// Forgets what was read, for a new folder.
    pub fn reset(&self, joining: bool) {
        let mut g = self.0.lock().unwrap_or_else(|p| p.into_inner());
        *g = Inner { joining, ..Default::default() };
    }
}

fn own_file(dir: &Path, cfg: &SyncConfig) -> PathBuf {
    dir.join(format!("{FILE_PREFIX}{}.json", cfg.device_id))
}

/// One sync pass: merge the other computers' files that changed, then write
/// this computer's file if the library changed. Returns the merge results, or
/// None when sync is off.
pub fn run_once(db: &Db, cfg: &SyncConfig, state: &SyncState, app_version: &str, force_write: bool) -> Result<Option<MergeOutcome>, String> {
    if cfg.folder.is_empty() {
        return Ok(None);
    }
    let _pass = state.1.lock().unwrap_or_else(|p| p.into_inner());
    let result = pass(db, cfg, state, app_version, force_write);
    let mut g = state.0.lock().unwrap_or_else(|p| p.into_inner());
    match &result {
        Ok(_) => {
            g.last_sync = now_ms();
            g.last_error.clear();
        }
        Err(e) => g.last_error = e.clone(),
    }
    result.map(Some)
}

fn pass(db: &Db, cfg: &SyncConfig, state: &SyncState, app_version: &str, force_write: bool) -> Result<MergeOutcome, String> {
    let dir = PathBuf::from(&cfg.folder);
    if !dir.is_dir() {
        return Err(format!("The sync folder {} isn't there. Is Dropbox (or your cloud drive) running and signed in?", cfg.folder));
    }
    let own = own_file(&dir, cfg);
    let joining = state.0.lock().unwrap_or_else(|p| p.into_inner()).joining;

    // Read the files that changed since the last pass, oldest settings first so the newest win.
    let mut snaps: Vec<(PathBuf, (SystemTime, u64), Snapshot)> = Vec::new();
    let entries = std::fs::read_dir(&dir).map_err(|e| format!("Couldn't read {}: {e}", cfg.folder))?;
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if path == own || !name.starts_with(FILE_PREFIX) || !name.ends_with(".json") {
            continue;
        }
        let Ok(meta) = entry.metadata() else { continue };
        let stamp = (meta.modified().unwrap_or(SystemTime::UNIX_EPOCH), meta.len());
        if state.0.lock().unwrap_or_else(|p| p.into_inner()).seen.get(&path) == Some(&stamp) {
            continue;
        }
        // A file still being downloaded doesn't parse yet: it is read again next pass.
        let Ok(text) = std::fs::read_to_string(&path) else { continue };
        let Ok(snap) = serde_json::from_str::<Snapshot>(&text) else { continue };
        if snap.device_id == cfg.device_id || snap.format > FORMAT {
            continue;
        }
        snaps.push((path, stamp, snap));
    }
    snaps.sort_by_key(|(_, _, s)| s.settings_modified);

    let mut total = MergeOutcome::default();
    for (path, stamp, snap) in snaps {
        let out = db.merge_snapshot(&snap, joining)?;
        total.changed |= out.changed;
        total.removed_items.extend(out.removed_items);
        total.moved_items.extend(out.moved_items);
        let mut g = state.0.lock().unwrap_or_else(|p| p.into_inner());
        g.seen.insert(path, stamp);
        g.devices.insert(snap.device_id.clone(), DeviceInfo { name: snap.device_name.clone(), written_at: snap.written_at });
    }

    let changes = db.total_changes();
    let written = state.0.lock().unwrap_or_else(|p| p.into_inner()).written;
    if force_write || written != Some(changes) || !own.exists() {
        let snap = db.export_snapshot(cfg, app_version)?;
        let json = serde_json::to_vec(&snap).map_err(|e| e.to_string())?;
        // Written next to the target and renamed, so other computers never see half a file.
        let tmp = dir.join(format!(".{FILE_PREFIX}{}.json.tmp", cfg.device_id));
        std::fs::write(&tmp, json).map_err(|e| format!("Couldn't write to {}: {e}", cfg.folder))?;
        std::fs::rename(&tmp, &own).map_err(|e| format!("Couldn't write to {}: {e}", cfg.folder))?;
        let mut g = state.0.lock().unwrap_or_else(|p| p.into_inner());
        g.written = Some(db.total_changes());
    }
    state.0.lock().unwrap_or_else(|p| p.into_inner()).joining = false;
    Ok(total)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg(id: &str) -> SyncConfig {
        SyncConfig { folder: String::new(), device_id: id.into(), device_name: id.into() }
    }

    fn paper(title: &str, doi: &str) -> Item {
        Item {
            title: title.into(),
            doi: doi.into(),
            year: "2024".into(),
            creators: vec![Creator { family: "Shu".into(), given: "C.-W.".into() }],
            ..Default::default()
        }
    }

    /// Lets each computer merge the other's file until nothing changes.
    fn sync(a: &Db, b: &Db) {
        for _ in 0..4 {
            let sa = a.export_snapshot(&cfg("a"), "t").unwrap();
            b.merge_snapshot(&sa, false).unwrap();
            let sb = b.export_snapshot(&cfg("b"), "t").unwrap();
            a.merge_snapshot(&sb, false).unwrap();
        }
    }

    fn titles(db: &Db) -> Vec<String> {
        let mut t: Vec<String> = db.list_items().unwrap().into_iter().map(|i| i.title).collect();
        t.sort();
        t
    }

    #[test]
    fn items_tags_collections_and_notes_reach_the_other_computer() {
        let (a, b) = (Db::in_memory(), Db::in_memory());
        let it = a.save_item(&paper("Weighted essentially non-oscillatory schemes", "10.1/a")).unwrap();
        let coll = a.create_collection("WENO", None).unwrap();
        let sub = a.create_collection("Fifth order", Some(&coll.id)).unwrap();
        a.add_to_collection(&[it.id.clone()], &sub.id).unwrap();
        a.set_tags(&it.id, &["weno".into()]).unwrap();
        a.save_note(&it.id, None, "Read section 3").unwrap();
        sync(&a, &b);
        let got = b.list_items().unwrap();
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].tags, vec!["weno"]);
        assert_eq!(got[0].collections, vec![sub.id.clone()]);
        assert_eq!(got[0].citekey, it.citekey);
        assert_eq!(b.list_collections().unwrap().len(), 2);
        assert_eq!(b.list_notes(&it.id).unwrap()[0].content, "Read section 3");
    }

    #[test]
    fn newer_edit_wins_and_echoes_settle() {
        let (a, b) = (Db::in_memory(), Db::in_memory());
        let it = a.save_item(&paper("Old title", "10.1/a")).unwrap();
        sync(&a, &b);
        std::thread::sleep(std::time::Duration::from_millis(5));
        let mut edited = b.get_item(&it.id).unwrap().unwrap();
        edited.starred = true;
        b.save_item(&edited).unwrap();
        sync(&a, &b);
        assert!(a.get_item(&it.id).unwrap().unwrap().starred);
        // Nothing left to change: another round is a no-op on both sides.
        let sa = a.export_snapshot(&cfg("a"), "t").unwrap();
        assert!(!b.merge_snapshot(&sa, false).unwrap().changed);
        let sb = b.export_snapshot(&cfg("b"), "t").unwrap();
        assert!(!a.merge_snapshot(&sb, false).unwrap().changed);
    }

    #[test]
    fn deletions_travel_but_later_edits_survive() {
        let (a, b) = (Db::in_memory(), Db::in_memory());
        let x = a.save_item(&paper("Paper X about schemes", "10.1/x")).unwrap();
        let y = a.save_item(&paper("Paper Y about limiters", "10.1/y")).unwrap();
        let coll = a.create_collection("Gone", None).unwrap();
        let note = a.save_note(&y.id, None, "temp").unwrap();
        sync(&a, &b);
        a.delete_items(&[x.id.clone()]).unwrap();
        a.delete_collection(&coll.id).unwrap();
        a.delete_note(&note.id).unwrap();
        sync(&a, &b);
        assert_eq!(titles(&b), vec!["Paper Y about limiters"]);
        assert!(b.list_collections().unwrap().is_empty());
        assert!(b.list_notes(&y.id).unwrap().is_empty());
        // Deleted on one side, edited on the other afterwards: the edit is kept.
        b.delete_items(&[y.id.clone()]).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(5));
        let mut e = a.get_item(&y.id).unwrap().unwrap();
        e.title = "Paper Y, edited".into();
        a.save_item(&e).unwrap();
        sync(&a, &b);
        assert_eq!(titles(&a), vec!["Paper Y, edited"]);
        assert_eq!(titles(&b), vec!["Paper Y, edited"]);
    }

    #[test]
    fn same_paper_added_on_both_is_kept_once() {
        let (a, b) = (Db::in_memory(), Db::in_memory());
        let first = a.save_item(&paper("A positivity-preserving scheme", "10.1/same")).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(5));
        let second = b.save_item(&paper("A positivity-preserving scheme", "10.1/SAME")).unwrap();
        b.set_tags(&second.id, &["rhd".into()]).unwrap();
        b.save_note(&second.id, None, "from b").unwrap();
        sync(&a, &b);
        for db in [&a, &b] {
            let items = db.list_items().unwrap();
            assert_eq!(items.len(), 1);
            assert_eq!(items[0].id, first.id);
            assert_eq!(items[0].tags, vec!["rhd"]);
            assert_eq!(db.list_notes(&first.id).unwrap().len(), 1);
        }
    }

    #[test]
    fn clashing_citation_keys_are_resolved_the_same_way() {
        let (a, b) = (Db::in_memory(), Db::in_memory());
        let x = a.save_item(&paper("Adaptive schemes one", "10.1/one")).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(5));
        let y = b.save_item(&paper("Adaptive schemes two", "10.1/two")).unwrap();
        assert_eq!(x.citekey, y.citekey);
        sync(&a, &b);
        let keys = |db: &Db| {
            let mut k: Vec<(String, String)> = db.list_items().unwrap().into_iter().map(|i| (i.id, i.citekey)).collect();
            k.sort();
            k
        };
        assert_eq!(keys(&a), keys(&b));
        assert_eq!(a.get_item(&x.id).unwrap().unwrap().citekey, x.citekey);
        assert_ne!(a.get_item(&y.id).unwrap().unwrap().citekey, x.citekey);
    }

    #[test]
    fn inbox_decisions_and_settings_sync_but_start_at_login_does_not() {
        let (a, b) = (Db::in_memory(), Db::in_memory());
        let s = Suggestion { id: "arxiv:1".into(), source: "arXiv".into(), status: "new".into(), ..Default::default() };
        a.insert_suggestion(&s).unwrap();
        b.save_settings(&Settings { background: true, ..Default::default() }).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(5));
        a.save_settings(&Settings { keywords: vec!["WENO".into()], background: false, onboarded: true, ..Default::default() }).unwrap();
        sync(&a, &b);
        b.set_suggestion_status(&["arxiv:1".into()], "dismissed").unwrap();
        sync(&a, &b);
        assert_eq!(a.list_suggestions("dismissed").unwrap().len(), 1);
        let got = b.settings().unwrap();
        assert_eq!(got.keywords, vec!["WENO"]);
        assert!(got.background, "start at login stays as set on this computer");
    }

    #[test]
    fn joining_adopts_the_existing_interests() {
        let (a, b) = (Db::in_memory(), Db::in_memory());
        a.save_settings(&Settings { keywords: vec!["WENO".into()], onboarded: true, ..Default::default() }).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(5));
        b.save_settings(&Settings { keywords: vec!["other".into()], onboarded: true, ..Default::default() }).unwrap();
        let sa = a.export_snapshot(&cfg("a"), "t").unwrap();
        b.merge_snapshot(&sa, true).unwrap();
        assert_eq!(b.settings().unwrap().keywords, vec!["WENO"]);
    }

    #[test]
    fn folder_pass_writes_own_file_and_reads_others() {
        let dir = std::env::temp_dir().join(format!("lectio-sync-test-{}", new_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let folder = dir.to_string_lossy().to_string();
        let (a, b) = (Db::in_memory(), Db::in_memory());
        let (ca, cb) = (SyncConfig { folder: folder.clone(), ..cfg("aaa") }, SyncConfig { folder, ..cfg("bbb") });
        let (sa, sb) = (SyncState::default(), SyncState::default());
        a.save_item(&paper("Shared paper title here", "10.1/s")).unwrap();
        run_once(&a, &ca, &sa, "t", false).unwrap();
        assert!(dir.join("lectio-aaa.json").exists());
        let out = run_once(&b, &cb, &sb, "t", false).unwrap().unwrap();
        assert!(out.changed);
        assert_eq!(titles(&b), vec!["Shared paper title here"]);
        assert_eq!(sb.status(&cb).devices[0].name, "aaa");
        // Nothing new: the next pass merges nothing and doesn't rewrite.
        let out = run_once(&b, &cb, &sb, "t", false).unwrap().unwrap();
        assert!(!out.changed);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
