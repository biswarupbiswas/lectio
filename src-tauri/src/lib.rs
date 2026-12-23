mod ai;
mod bibtex;
mod db;
mod digest;
mod models;
mod sources;
mod sync;
mod update;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::Serialize;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};
use tauri_plugin_autostart::ManagerExt as _;
use tauri_plugin_opener::OpenerExt as _;

use ai::Provider;
use db::Db;
use digest::DigestReport;
use models::*;

/// Passed by the login item so Lectio starts hidden in the tray.
const BACKGROUND_FLAG: &str = "--background";

struct Paths {
    /// `<data dir>/lectio`: library.db and storage/.
    data: PathBuf,
    /// The user's config dir; API keys live in `<config>/lectio/`.
    config: PathBuf,
}

impl Paths {
    fn storage(&self, item_id: &str) -> PathBuf {
        self.data.join("storage").join(item_id)
    }
}

#[derive(Default)]
struct DigestState {
    running: AtomicBool,
}

type Res<T> = Result<T, String>;

fn provider(id: &str) -> Res<Provider> {
    Provider::parse(id).ok_or_else(|| format!("Unknown AI provider “{id}”."))
}

// ---------- Auto-exported .bib files ----------

const BIB_HEADER: &str = "% This file is written by Lectio and updated whenever your library changes.\n% Edit the entries in Lectio, not here: changes made here are overwritten.\n\n";

/// Rewrites every auto-export .bib file whose contents changed. Returns errors by path.
fn sync_bib_exports(db: &Db) -> Vec<String> {
    let mut errors = Vec::new();
    for e in db.list_bib_exports().unwrap_or_default() {
        let contents = match db.bibtex_for_collection(e.collection_id.as_deref()) {
            Ok(b) => format!("{BIB_HEADER}{b}"),
            Err(err) => {
                errors.push(format!("{}: {err}", e.path));
                continue;
            }
        };
        if std::fs::read_to_string(&e.path).ok().as_deref() == Some(contents.as_str()) {
            continue;
        }
        match std::fs::write(&e.path, contents) {
            Ok(()) => {
                let _ = db.mark_bib_written(&e.id);
            }
            Err(err) => errors.push(format!("{}: {err}", e.path)),
        }
    }
    errors
}

#[tauri::command]
fn list_bib_exports(db: State<Db>) -> Res<Vec<BibExport>> {
    db.list_bib_exports()
}

/// Starts keeping `path` in sync with a collection (None = whole library) and writes it now.
#[tauri::command]
fn add_bib_export(db: State<Db>, collection_id: Option<String>, path: String) -> Res<BibExport> {
    let parent = PathBuf::from(&path).parent().map(|p| p.to_path_buf()).unwrap_or_default();
    if !parent.as_os_str().is_empty() && !parent.is_dir() {
        return Err(format!("The folder {} doesn't exist.", parent.display()));
    }
    let e = db.add_bib_export(collection_id.as_deref(), &path)?;
    if let Some(err) = sync_bib_exports(&db).into_iter().find(|err| err.starts_with(&path)) {
        let _ = db.delete_bib_export(&e.id);
        return Err(format!("Couldn't write the file. {err}"));
    }
    Ok(e)
}

#[tauri::command]
fn delete_bib_export(db: State<Db>, id: String) -> Res<()> {
    db.delete_bib_export(&id)
}

/// Whether a file exists and doesn't look like one Lectio wrote (so the UI can warn before replacing it).
#[tauri::command]
fn file_is_foreign(path: String) -> bool {
    match std::fs::read_to_string(&path) {
        Ok(s) => !s.starts_with(BIB_HEADER.lines().next().unwrap_or("")),
        Err(_) => false,
    }
}

#[tauri::command]
fn read_binary_file(path: String) -> Res<tauri::ipc::Response> {
    std::fs::read(&path).map(tauri::ipc::Response::new).map_err(|e| format!("Couldn't read {path}: {e}"))
}

#[tauri::command]
fn write_text_file(path: String, contents: String) -> Res<()> {
    std::fs::write(path, contents).map_err(|e| e.to_string())
}

#[tauri::command]
fn read_text_file(path: String) -> Res<String> {
    std::fs::read_to_string(path).map_err(|e| e.to_string())
}

// ---------- Items ----------

#[tauri::command]
fn list_items(db: State<Db>) -> Res<Vec<Item>> {
    db.list_items()
}

#[tauri::command]
fn save_item(db: State<Db>, item: Item) -> Res<Item> {
    let saved = db.save_item(&item)?;
    sync_bib_exports(&db);
    Ok(saved)
}

#[tauri::command]
fn delete_items(db: State<Db>, paths: State<Paths>, ids: Vec<String>) -> Res<()> {
    db.delete_items(&ids)?;
    for id in &ids {
        let _ = std::fs::remove_dir_all(paths.storage(id));
    }
    sync_bib_exports(&db);
    Ok(())
}

#[tauri::command]
fn find_duplicate(db: State<Db>, item: Item) -> Res<Option<String>> {
    db.find_duplicate(&item)
}

#[tauri::command]
async fn lookup_identifier(input: String) -> Res<Item> {
    sources::lookup(&input).await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ImportReport {
    added: usize,
    duplicates: usize,
    ids: Vec<String>,
}

/// Adds items, skipping ones already in the library. New items go into `collection_id` if given.
#[tauri::command]
fn import_items(db: State<Db>, items: Vec<Item>, collection_id: Option<String>, tags: Option<Vec<String>>) -> Res<ImportReport> {
    let mut report = ImportReport { added: 0, duplicates: 0, ids: vec![] };
    // Items already in the library still join the collection.
    let mut existing = Vec::new();
    for mut item in items {
        item.id.clear();
        if let Some(id) = db.find_duplicate(&item)? {
            report.duplicates += 1;
            existing.push(id);
            continue;
        }
        let saved = db.save_item(&item)?;
        if let Some(t) = &tags {
            db.set_tags(&saved.id, t)?;
        }
        report.added += 1;
        report.ids.push(saved.id);
    }
    if let Some(c) = collection_id {
        db.add_to_collection(&report.ids, &c)?;
        db.add_to_collection(&existing, &c)?;
    }
    sync_bib_exports(&db);
    Ok(report)
}

#[tauri::command]
fn export_bibtex(db: State<Db>, ids: Vec<String>) -> Res<String> {
    db.bibtex_for(&ids)
}

// ---------- Tags & collections ----------

#[tauri::command]
fn set_tags(db: State<Db>, item_id: String, tags: Vec<String>) -> Res<()> {
    db.set_tags(&item_id, &tags)
}

#[tauri::command]
fn rename_tag(db: State<Db>, from: String, to: String) -> Res<()> {
    db.rename_tag(&from, &to)
}

#[tauri::command]
fn list_collections(db: State<Db>) -> Res<Vec<Collection>> {
    db.list_collections()
}

#[tauri::command]
fn create_collection(db: State<Db>, name: String, parent_id: Option<String>) -> Res<Collection> {
    db.create_collection(&name, parent_id.as_deref())
}

#[tauri::command]
fn rename_collection(db: State<Db>, id: String, name: String) -> Res<()> {
    db.rename_collection(&id, &name)
}

#[tauri::command]
fn delete_collection(db: State<Db>, id: String) -> Res<()> {
    db.delete_collection(&id)?;
    sync_bib_exports(&db);
    Ok(())
}

#[tauri::command]
fn add_to_collection(db: State<Db>, item_ids: Vec<String>, collection_id: String) -> Res<()> {
    db.add_to_collection(&item_ids, &collection_id)?;
    sync_bib_exports(&db);
    Ok(())
}

#[tauri::command]
fn remove_from_collection(db: State<Db>, item_ids: Vec<String>, collection_id: String) -> Res<()> {
    db.remove_from_collection(&item_ids, &collection_id)?;
    sync_bib_exports(&db);
    Ok(())
}

// ---------- Notes ----------

#[tauri::command]
fn list_notes(db: State<Db>, item_id: String) -> Res<Vec<Note>> {
    db.list_notes(&item_id)
}

#[tauri::command]
fn save_note(db: State<Db>, item_id: String, id: Option<String>, content: String) -> Res<Note> {
    db.save_note(&item_id, id.as_deref(), &content)
}

#[tauri::command]
fn delete_note(db: State<Db>, id: String) -> Res<()> {
    db.delete_note(&id)
}

// ---------- Attachments ----------

fn safe_filename(name: &str) -> String {
    let cleaned: String = name.chars().map(|c| if c.is_alphanumeric() || " ._-()".contains(c) { c } else { '_' }).collect();
    let cleaned = cleaned.trim().trim_start_matches('.').to_string();
    if cleaned.is_empty() { "paper.pdf".into() } else { cleaned }
}

fn store_attachment(db: &Db, paths: &Paths, item_id: &str, filename: &str, bytes: &[u8]) -> Res<Attachment> {
    let dir = paths.storage(item_id);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut name = safe_filename(filename);
    if !name.to_lowercase().ends_with(".pdf") {
        name.push_str(".pdf");
    }
    let (stem, ext) = name.rsplit_once('.').map(|(s, e)| (s.to_string(), e.to_string())).unwrap_or((name.clone(), "pdf".into()));
    let mut n = 1;
    while dir.join(&name).exists() {
        n += 1;
        name = format!("{stem} ({n}).{ext}");
    }
    std::fs::write(dir.join(&name), bytes).map_err(|e| e.to_string())?;
    let a = Attachment { id: new_id(), item_id: item_id.into(), filename: name, added_at: now_ms() };
    db.add_attachment(&a)?;
    Ok(a)
}

fn pdf_name(item: &Item) -> String {
    let author = item.creators.first().map(|c| c.family.as_str()).unwrap_or("");
    let title: String = item.title.chars().take(80).collect();
    let parts: Vec<&str> = [author, item.year.as_str(), title.as_str()].into_iter().filter(|s| !s.is_empty()).collect();
    format!("{}.pdf", if parts.is_empty() { "paper".to_string() } else { parts.join(" - ") })
}

fn attachment_file(db: &Db, paths: &Paths, id: &str) -> Res<PathBuf> {
    let a = db.get_attachment(id)?.ok_or("The PDF no longer exists.")?;
    Ok(paths.storage(&a.item_id).join(a.filename))
}

#[tauri::command]
fn list_attachments(db: State<Db>, item_id: String) -> Res<Vec<Attachment>> {
    db.list_attachments(&item_id)
}

#[tauri::command]
fn attach_file(db: State<Db>, paths: State<Paths>, item_id: String, path: String) -> Res<Attachment> {
    let bytes = std::fs::read(&path).map_err(|e| format!("Couldn't read {path}: {e}"))?;
    if !bytes.starts_with(b"%PDF") {
        return Err("Only PDF files can be attached.".into());
    }
    let filename = PathBuf::from(&path).file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
    store_attachment(&db, &paths, &item_id, &filename, &bytes)
}

/// Downloads a PDF: the given URL, or the arXiv PDF for the item.
#[tauri::command]
async fn download_pdf(app: AppHandle, item_id: String, url: Option<String>) -> Res<Attachment> {
    let db = app.state::<Db>();
    let item = db.get_item(&item_id)?.ok_or("The item no longer exists.")?;
    let url = url.filter(|u| !u.is_empty()).or_else(|| (!item.arxiv_id.is_empty()).then(|| format!("https://arxiv.org/pdf/{}", item.arxiv_id)));
    let url = url.ok_or("No free PDF link is known for this item. Download it in your browser and drop it on the item.")?;
    let bytes = sources::download_pdf(&url).await?;
    store_attachment(&db, &app.state::<Paths>(), &item_id, &pdf_name(&item), &bytes)
}

/// Opens a PDF in the system's default PDF viewer (Preview on macOS).
#[tauri::command]
fn open_attachment(app: AppHandle, db: State<Db>, paths: State<Paths>, id: String) -> Res<()> {
    let file = attachment_file(&db, &paths, &id)?;
    app.opener().open_path(file.to_string_lossy(), None::<&str>).map_err(|e| format!("Couldn't open the PDF: {e}"))
}

/// Shows the PDF in the file manager (Finder on macOS).
#[tauri::command]
fn reveal_attachment(app: AppHandle, db: State<Db>, paths: State<Paths>, id: String) -> Res<()> {
    let file = attachment_file(&db, &paths, &id)?;
    app.opener().reveal_item_in_dir(&file).map_err(|e| format!("Couldn't show the file: {e}"))
}

#[tauri::command]
fn delete_attachment(db: State<Db>, paths: State<Paths>, id: String) -> Res<()> {
    if let Ok(file) = attachment_file(&db, &paths, &id) {
        let _ = std::fs::remove_file(file);
    }
    db.delete_attachment(&id)
}

// ---------- Suggestions ----------

#[tauri::command]
fn list_suggestions(db: State<Db>, status: String) -> Res<Vec<Suggestion>> {
    db.list_suggestions(&status)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AcceptResult {
    item: Item,
    already_in_library: bool,
    pdf_error: Option<String>,
}

/// Adds a suggestion to the library, only ever called from the user's "Add" click.
#[tauri::command]
async fn accept_suggestion(app: AppHandle, id: String, collection_ids: Vec<String>, download: bool) -> Res<AcceptResult> {
    let db = app.state::<Db>();
    let s = db.get_suggestion(&id)?.ok_or("This suggestion was already handled.")?;
    let existing = db.find_duplicate(&s.paper)?;
    let item = match &existing {
        Some(eid) => db.get_item(eid)?.ok_or("Item vanished")?,
        None => db.save_item(&s.paper)?,
    };
    for c in &collection_ids {
        db.add_to_collection(&[item.id.clone()], c)?;
    }
    db.set_suggestion_status(&[id], "added")?;
    sync_bib_exports(&db);
    let mut pdf_error = None;
    if download && existing.is_none() && !s.pdf_url.is_empty() {
        match sources::download_pdf(&s.pdf_url).await {
            Ok(bytes) => {
                if let Err(e) = store_attachment(&db, &app.state::<Paths>(), &item.id, &pdf_name(&item), &bytes) {
                    pdf_error = Some(e);
                }
            }
            Err(e) => pdf_error = Some(e),
        }
    }
    Ok(AcceptResult { item, already_in_library: existing.is_some(), pdf_error })
}

#[tauri::command]
fn dismiss_suggestions(db: State<Db>, ids: Vec<String>) -> Res<()> {
    db.set_suggestion_status(&ids, "dismissed")
}

#[tauri::command]
fn restore_suggestions(db: State<Db>, ids: Vec<String>) -> Res<()> {
    db.set_suggestion_status(&ids, "new")
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DigestStatus {
    running: bool,
    last_run: Option<i64>,
    last_report: Option<serde_json::Value>,
}

#[tauri::command]
fn digest_status(db: State<Db>, state: State<DigestState>) -> Res<DigestStatus> {
    Ok(DigestStatus {
        running: state.running.load(Ordering::SeqCst),
        last_run: db.get_value("last_digest")?.and_then(|v| v.parse().ok()),
        last_report: db.get_value("last_report")?.and_then(|v| serde_json::from_str(&v).ok()),
    })
}

/// The provider, key and model to rate with, when an AI is set up.
fn ai_config(app: &AppHandle) -> Option<(Provider, String, String)> {
    let s = app.state::<Db>().settings().ok()?;
    let p = Provider::parse(&s.provider)?;
    let key = ai::read_key(&app.state::<Paths>().config, p)?;
    (!s.model.is_empty()).then_some((p, key, s.model))
}

async fn run_digest_inner(app: &AppHandle, notify: bool) -> Res<DigestReport> {
    let state = app.state::<DigestState>();
    if state.running.swap(true, Ordering::SeqCst) {
        return Err("A check is already running.".into());
    }
    let _ = app.emit("digest-started", ());
    let report = digest::run(&app.state::<Db>(), ai_config(app)).await;
    state.running.store(false, Ordering::SeqCst);
    let _ = app.emit("digest-finished", &report);
    let wants = app.state::<Db>().settings().map(|s| s.notify_suggestions).unwrap_or(true);
    if notify && wants && report.added > 0 && report.shown > 0 {
        desktop_notify(app, "New paper suggestions", &format!("{} papers are waiting in your Lectio inbox. Nothing is added until you approve it.", report.shown));
    }
    update_tray_tooltip(app);
    Ok(report)
}

#[tauri::command]
async fn run_digest(app: AppHandle) -> Res<DigestReport> {
    run_digest_inner(&app, false).await
}

#[tauri::command]
async fn search_journals(query: String) -> Res<Vec<sources::JournalHit>> {
    sources::search_journals(&query).await
}

// ---------- Sync through a shared folder ----------

/// One sync pass. When another computer's changes came in, PDF folders follow
/// moved and deleted items, .bib files are rewritten and the window reloads.
fn do_sync(app: &AppHandle, force_write: bool) -> Res<()> {
    let paths = app.state::<Paths>();
    let cfg = sync::load_config(&paths.config);
    let db = app.state::<Db>();
    let version = app.package_info().version.to_string();
    let Some(out) = sync::run_once(&db, &cfg, &app.state::<sync::SyncState>(), &version, force_write)? else { return Ok(()) };
    if out.changed {
        for id in &out.removed_items {
            let _ = std::fs::remove_dir_all(paths.storage(id));
        }
        for (old, new) in &out.moved_items {
            let (from, to) = (paths.storage(old), paths.storage(new));
            if from.is_dir() && std::fs::rename(&from, &to).is_err() {
                // Both copies had PDFs: move the files one by one.
                let _ = std::fs::create_dir_all(&to);
                for f in std::fs::read_dir(&from).into_iter().flatten().flatten() {
                    let _ = std::fs::rename(f.path(), to.join(f.file_name()));
                }
                let _ = std::fs::remove_dir_all(&from);
            }
        }
        sync_bib_exports(&db);
        update_tray_tooltip(app);
        let _ = app.emit("library-synced", ());
    }
    Ok(())
}

fn sync_status_of(app: &AppHandle) -> sync::SyncStatus {
    let cfg = sync::load_config(&app.state::<Paths>().config);
    app.state::<sync::SyncState>().status(&cfg)
}

#[tauri::command]
fn sync_status(app: AppHandle) -> sync::SyncStatus {
    sync_status_of(&app)
}

/// Starts syncing with `folder` (created if needed), or stops with None. Starting
/// runs a first pass at once, which takes the interests set on the other computers.
#[tauri::command]
async fn sync_set_folder(app: AppHandle, folder: Option<String>) -> Res<sync::SyncStatus> {
    let config = app.state::<Paths>().config.clone();
    let mut cfg = sync::load_config(&config);
    match folder.map(|f| f.trim().to_string()).filter(|f| !f.is_empty()) {
        Some(f) => {
            std::fs::create_dir_all(&f).map_err(|e| format!("Couldn't use {f}: {e}"))?;
            cfg.folder = f;
            sync::save_config(&config, &cfg)?;
            app.state::<sync::SyncState>().reset(true);
            let handle = app.clone();
            tauri::async_runtime::spawn_blocking(move || do_sync(&handle, true)).await.map_err(|e| e.to_string())??;
        }
        None => {
            cfg.folder.clear();
            sync::save_config(&config, &cfg)?;
            app.state::<sync::SyncState>().reset(false);
        }
    }
    Ok(sync_status_of(&app))
}

#[tauri::command]
async fn sync_now(app: AppHandle) -> Res<sync::SyncStatus> {
    let handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || do_sync(&handle, false)).await.map_err(|e| e.to_string())??;
    Ok(sync_status_of(&app))
}

// ---------- Settings ----------

#[tauri::command]
fn get_settings(db: State<Db>) -> Res<Settings> {
    db.settings()
}

#[tauri::command]
fn save_settings(app: AppHandle, db: State<Db>, settings: Settings) -> Res<()> {
    db.save_settings(&settings)?;
    let autostart = app.autolaunch();
    let enabled = autostart.is_enabled().unwrap_or(false);
    if settings.background != enabled {
        let r = if settings.background { autostart.enable() } else { autostart.disable() };
        r.map_err(|e| format!("Couldn't change the start-at-login setting: {e}"))?;
    }
    update_tray_tooltip(&app);
    Ok(())
}

// ---------- AI keys and models ----------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct KeyStatus {
    anthropic: bool,
    openai: bool,
    gemini: bool,
}

/// Which providers have a key (saved in Lectio or in the environment).
#[tauri::command]
fn ai_key_status(paths: State<Paths>) -> KeyStatus {
    let has = |p| ai::read_key(&paths.config, p).is_some();
    KeyStatus { anthropic: has(Provider::Anthropic), openai: has(Provider::OpenAi), gemini: has(Provider::Gemini) }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ModelList {
    models: Vec<ai::ModelInfo>,
    default_model: String,
}

/// Checks a new key by listing its models, and saves it only if that works.
#[tauri::command]
async fn ai_set_key(app: AppHandle, provider_id: String, key: String) -> Res<ModelList> {
    let p = provider(&provider_id)?;
    let key = key.trim().to_string();
    if key.is_empty() {
        return Err("Paste the API key first.".into());
    }
    let models = ai::list_models(p, &key).await?;
    if models.is_empty() {
        return Err(format!("The key works, but it can't use any {} text models.", p.name()));
    }
    ai::write_key(&app.state::<Paths>().config, p, &key)?;
    Ok(ModelList { default_model: ai::default_model(p, &models), models })
}

/// The models the saved key can use.
#[tauri::command]
async fn ai_list_models(app: AppHandle, provider_id: String) -> Res<ModelList> {
    let p = provider(&provider_id)?;
    let key = ai::read_key(&app.state::<Paths>().config, p).ok_or_else(|| format!("No {} API key is saved yet.", p.name()))?;
    let models = ai::list_models(p, &key).await?;
    Ok(ModelList { default_model: ai::default_model(p, &models), models })
}

#[tauri::command]
fn ai_remove_key(paths: State<Paths>, provider_id: String) -> Res<()> {
    ai::delete_key(&paths.config, provider(&provider_id)?)
}

/// Rates one made-up paper, to check the key and model end to end.
#[tauri::command]
async fn ai_test(app: AppHandle, provider_id: String, model: String) -> Res<()> {
    let p = provider(&provider_id)?;
    let key = ai::read_key(&app.state::<Paths>().config, p).ok_or_else(|| format!("No {} API key is saved yet.", p.name()))?;
    ai::test(p, &key, &model).await
}

// ---------- App ----------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AppInfo {
    version: String,
    /// "macos", "linux" or "windows".
    os: String,
    data_dir: String,
    key_dir: String,
    autostart: bool,
}

#[tauri::command]
fn app_info(app: AppHandle, paths: State<Paths>) -> AppInfo {
    AppInfo {
        version: env!("CARGO_PKG_VERSION").into(),
        os: std::env::consts::OS.into(),
        data_dir: paths.data.to_string_lossy().to_string(),
        key_dir: paths.config.join("lectio").to_string_lossy().to_string(),
        autostart: app.autolaunch().is_enabled().unwrap_or(false),
    }
}

/// A newer release on GitHub, or None when this is the newest.
#[tauri::command]
async fn check_update() -> Res<Option<update::UpdateInfo>> {
    update::check().await
}

#[tauri::command]
fn open_data_dir(app: AppHandle, paths: State<Paths>) -> Res<()> {
    app.opener().open_path(paths.data.to_string_lossy(), None::<&str>).map_err(|e| e.to_string())
}

#[tauri::command]
fn test_notification(app: AppHandle) {
    desktop_notify(&app, "Lectio notifications work", "You'll be told here when the daily check finds new papers for you.");
}

// ---------- Background running ----------

/// A desktop notification. On Linux, clicking it opens Lectio's inbox (Tauri's
/// notification plugin ignores clicks there); on macOS the system shows it.
fn desktop_notify(app: &AppHandle, title: &str, body: &str) {
    #[cfg(target_os = "linux")]
    {
        let shown = notify_rust::Notification::new()
            .appname("Lectio")
            .summary(title)
            .body(body)
            .icon("lectio")
            .hint(notify_rust::Hint::DesktopEntry("Lectio".into()))
            .action("default", "Open Lectio")
            .show();
        if let Ok(handle) = shown {
            let app = app.clone();
            std::thread::spawn(move || {
                handle.wait_for_action(|action| {
                    if action == "default" {
                        show_main(&app);
                        let _ = app.emit("open-inbox", ());
                    }
                });
            });
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        use tauri_plugin_notification::NotificationExt;
        let _ = app.notification().builder().title(title).body(body).show();
    }
}

fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

fn update_tray_tooltip(app: &AppHandle) {
    let db = app.state::<Db>();
    let min = db.settings().map(|s| s.min_relevance).unwrap_or(0.0);
    let n = db.count_new_suggestions(min).unwrap_or(0);
    if let Some(tray) = app.tray_by_id("main") {
        let _ = tray.set_tooltip(Some(if n > 0 { format!("Lectio: {n} new suggestions") } else { "Lectio".into() }));
    }
}

/// The most recent scheduled check time (the daily check hour, local time) at or before now, in ms.
fn last_digest_slot_ms(hour: u32) -> i64 {
    let now = chrono::Local::now();
    let mut slot = now.date_naive().and_hms_opt(hour.min(23), 0, 0).expect("valid hour");
    if now.naive_local() < slot {
        slot -= chrono::Duration::days(1);
    }
    slot.and_local_timezone(chrono::Local).earliest().map(|t| t.timestamp_millis()).unwrap_or_else(|| now.timestamp_millis())
}

/// Due when no check has run since the latest daily check hour, so a missed slot
/// (computer off or asleep) is caught up as soon as Lectio is running again.
/// Never before the first-run setup is finished.
fn digest_due(db: &Db) -> bool {
    let Ok(settings) = db.settings() else { return false };
    if !settings.onboarded || settings.keywords.is_empty() {
        return false;
    }
    let last: Option<i64> = db.get_value("last_digest").ok().flatten().and_then(|v| v.parse().ok());
    // Also due when arXiv failed last time and its retry time has come.
    let arxiv_retry: i64 = db.get_value(digest::ARXIV_RETRY_AT).ok().flatten().and_then(|v| v.parse().ok()).unwrap_or(0);
    last.is_none_or(|t| t < last_digest_slot_ms(settings.digest_hour)) || (arxiv_retry > 0 && now_ms() >= arxiv_retry)
}

fn setup_tray(app: &tauri::App) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Open Lectio", true, None::<&str>)?;
    let check = MenuItem::with_id(app, "check", "Check for new papers", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit Lectio", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &check, &quit])?;
    TrayIconBuilder::with_id("main")
        .icon(app.default_window_icon().cloned().expect("window icon"))
        .tooltip("Lectio")
        .menu(&menu)
        .show_menu_on_left_click(cfg!(target_os = "macos"))
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => show_main(app),
            "check" => {
                let app = app.clone();
                tauri::async_runtime::spawn(async move {
                    let _ = run_digest_inner(&app, true).await;
                });
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, .. } = event {
                if !cfg!(target_os = "macos") {
                    show_main(tray.app_handle());
                }
            }
        })
        .build(app)?;
    Ok(())
}

pub fn run() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| show_main(app)))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        // On macOS this registers a LaunchAgent (the plugin's default).
        .plugin(tauri_plugin_autostart::Builder::new().args([BACKGROUND_FLAG]).build())
        .manage(DigestState::default())
        .manage(sync::SyncState::default())
        .setup(|app| {
            let data = app.path().data_dir()?.join("lectio");
            std::fs::create_dir_all(data.join("storage"))?;
            app.manage(Db::open(&data.join("library.db"))?);
            app.manage(Paths { data, config: app.path().config_dir()? });
            sync_bib_exports(&app.state::<Db>());

            setup_tray(app)?;
            update_tray_tooltip(app.handle());
            if std::env::args().any(|a| a == BACKGROUND_FLAG) {
                if let Some(w) = app.get_webview_window("main") {
                    let _ = w.hide();
                }
            }

            // Sync with the shared folder every 10 seconds (when it is set up). The first
            // pass runs before the first daily-check test, so a check made on another
            // computer today isn't repeated here.
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                loop {
                    let h = handle.clone();
                    let _ = tauri::async_runtime::spawn_blocking(move || do_sync(&h, false)).await;
                    tokio::time::sleep(std::time::Duration::from_secs(10)).await;
                }
            });

            // Check every minute whether the daily check hour has passed since the last run.
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_secs(5)).await;
                loop {
                    if digest_due(&handle.state::<Db>()) {
                        let _ = run_digest_inner(&handle, true).await;
                    }
                    tokio::time::sleep(std::time::Duration::from_secs(60)).await;
                }
            });
            Ok(())
        })
        .on_window_event(|window, event| {
            // In background mode, closing the window keeps Lectio in the tray / menu bar.
            if let WindowEvent::CloseRequested { api, .. } = event {
                let app = window.app_handle();
                let db = app.state::<Db>();
                if db.settings().map(|s| s.background).unwrap_or(false) {
                    api.prevent_close();
                    let _ = window.hide();
                    if db.get_value("tray_hint_shown").ok().flatten().is_none() {
                        let _ = db.set_value("tray_hint_shown", "1");
                        let place = if cfg!(target_os = "macos") { "menu bar" } else { "system tray" };
                        desktop_notify(
                            app,
                            "Lectio is still running",
                            &format!("It keeps checking for new papers in the background. Open it from the {place} icon; choose Quit Lectio there to close it fully."),
                        );
                    }
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            list_items,
            save_item,
            delete_items,
            find_duplicate,
            lookup_identifier,
            import_items,
            export_bibtex,
            write_text_file,
            read_text_file,
            read_binary_file,
            set_tags,
            rename_tag,
            list_collections,
            create_collection,
            rename_collection,
            delete_collection,
            add_to_collection,
            remove_from_collection,
            list_notes,
            save_note,
            delete_note,
            list_attachments,
            attach_file,
            download_pdf,
            open_attachment,
            reveal_attachment,
            delete_attachment,
            list_suggestions,
            accept_suggestion,
            dismiss_suggestions,
            restore_suggestions,
            digest_status,
            run_digest,
            search_journals,
            get_settings,
            save_settings,
            ai_key_status,
            ai_set_key,
            ai_list_models,
            ai_remove_key,
            ai_test,
            app_info,
            open_data_dir,
            check_update,
            test_notification,
            list_bib_exports,
            add_bib_export,
            delete_bib_export,
            file_is_foreign,
            sync_status,
            sync_set_folder,
            sync_now,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Lectio");

    app.run(|_app, _event| {
        // Write the last changes to the sync folder before quitting.
        if let tauri::RunEvent::Exit = _event {
            let _ = do_sync(_app, false);
        }
        // Clicking the Dock icon brings the window back after it was closed to the menu bar.
        #[cfg(target_os = "macos")]
        if let tauri::RunEvent::Reopen { .. } = _event {
            show_main(_app);
        }
    });
}
