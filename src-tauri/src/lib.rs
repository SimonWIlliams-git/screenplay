mod spellcheck;

use screenplay_core::beat_svg::export_beat_board_svg;
use screenplay_core::calibration::{
    compare_with_reference_pdf, generate_fd13_calibration_script, CalibrationReport,
};
use screenplay_core::diff::{compute_script_diff, export_diff_pdf, ScriptDiffReport};
use screenplay_core::doc_import::{import_docx, import_rtf};
use screenplay_core::docx_export::export_docx_bytes;
use screenplay_core::fdr_import::import_fdr;
use screenplay_core::fdx::{parse_fdx, serialize_fdx};
use screenplay_core::fountain::{export_fountain, import_fountain};
use screenplay_core::model::{
    BeatCard, BeatConnection, Bookmark, ContentBlock, Document, ElementType, OutlineGroup,
    Paragraph, ScriptTag, TextRun,
};
use screenplay_core::ops::{
    clear_all_revisions, compare_with_previous_draft, delete_text_range, merge_into_dual_dialogue,
    paste_screenplay_text, rename_character, rename_location, reorder_scene, replace_all_text,
    search_blocks, split_dual_dialogue, toggle_omit_scene, toggle_run_style_utf16,
};
use screenplay_core::paginator::{
    diff_layout, lock_pages, number_and_lock_scenes, paginate_with_cache, unlock_pages,
    LayoutDelta, LayoutDocument, PaginationWrapCache,
};
use screenplay_core::pdf::{export_pdf, export_pdf_with_options, PdfExportOptions};
use screenplay_core::pdf_import::import_pdf;
use screenplay_core::reports::{
    breakdown_to_csv, breakdown_to_movie_magic_sex, generate_reports_from_layout, reports_to_csv,
    ProductionReports,
};
use serde::{Deserialize, Serialize};
use spellcheck::{ScriptSpellIssue, SpellIssue};
use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{Emitter, Manager, State, WindowEvent};

const MAX_UNDO_ENTRIES: usize = 200;
const MAX_SNAPSHOT_ENTRIES: usize = 35;

#[derive(Clone)]
pub struct MetaSnapshot {
    pub beats: Vec<BeatCard>,
    pub beat_connections: Vec<BeatConnection>,
    pub beat_board_template: String,
    pub character_highlights: std::collections::BTreeMap<String, String>,
    pub outline_groups: Vec<OutlineGroup>,
    pub bookmarks: Vec<Bookmark>,
    pub tags: Vec<ScriptTag>,
}

impl MetaSnapshot {
    fn from_doc(doc: &Document) -> Self {
        Self {
            beats: doc.beats.clone(),
            beat_connections: doc.beat_connections.clone(),
            beat_board_template: doc.beat_board_template.clone(),
            character_highlights: doc.character_highlights.clone(),
            outline_groups: doc.outline_groups.clone(),
            bookmarks: doc.bookmarks.clone(),
            tags: doc.tags.clone(),
        }
    }

    fn apply_to(&self, doc: &mut Document) {
        doc.beats = self.beats.clone();
        doc.beat_connections = self.beat_connections.clone();
        doc.beat_board_template = self.beat_board_template.clone();
        doc.character_highlights = self.character_highlights.clone();
        doc.outline_groups = self.outline_groups.clone();
        doc.bookmarks = self.bookmarks.clone();
        doc.tags = self.tags.clone();
    }
}

#[derive(Clone)]
pub enum HistoryEntry {
    Paragraph {
        block_index: usize,
        before: Box<Paragraph>,
        after: Box<Paragraph>,
    },
    Meta {
        before: Box<MetaSnapshot>,
        after: Box<MetaSnapshot>,
    },
    Snapshot {
        doc: Arc<Document>,
    },
}

fn now_epoch_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

fn push_bounded_history(stack: &mut Vec<HistoryEntry>, entry: HistoryEntry) {
    stack.push(entry);
    if stack.len() <= MAX_UNDO_ENTRIES {
        let snaps = stack
            .iter()
            .filter(|e| matches!(e, HistoryEntry::Snapshot { .. }))
            .count();
        if snaps <= MAX_SNAPSHOT_ENTRIES {
            return;
        }
    }
    let mut kept = Vec::with_capacity(MAX_UNDO_ENTRIES);
    let mut snap_count = 0usize;
    for item in stack.drain(..).rev() {
        if matches!(item, HistoryEntry::Snapshot { .. }) {
            if snap_count >= MAX_SNAPSHOT_ENTRIES {
                continue;
            }
            snap_count += 1;
        }
        kept.push(item);
        if kept.len() >= MAX_UNDO_ENTRIES {
            break;
        }
    }
    kept.reverse();
    *stack = kept;
}

pub struct TabCache {
    pub doc: Arc<Document>,
    pub layout: Arc<LayoutDocument>,
    pub wrap_cache: PaginationWrapCache,
    pub dirty: bool,
    pub undo_stack: Vec<HistoryEntry>,
    pub redo_stack: Vec<HistoryEntry>,
    pub last_para_undo_ms: u128,
}

impl TabCache {
    fn new(
        doc: Arc<Document>,
        layout: Arc<LayoutDocument>,
        wrap_cache: PaginationWrapCache,
        dirty: bool,
    ) -> Self {
        Self {
            doc,
            layout,
            wrap_cache,
            dirty,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            last_para_undo_ms: 0,
        }
    }

    fn record_undo(&mut self, entry: HistoryEntry) {
        push_bounded_history(&mut self.undo_stack, entry);
        self.redo_stack.clear();
    }

    fn record_paragraph_undo(
        &mut self,
        block_index: usize,
        before: Paragraph,
        after: Paragraph,
        coalesce: bool,
    ) {
        let now = now_epoch_ms();
        if coalesce && now.saturating_sub(self.last_para_undo_ms) <= 650 {
            if let Some(HistoryEntry::Paragraph {
                block_index: prev_idx,
                after: prev_after,
                ..
            }) = self.undo_stack.last_mut()
            {
                if *prev_idx == block_index {
                    **prev_after = after;
                    self.redo_stack.clear();
                    return;
                }
            }
        }
        self.last_para_undo_ms = now;
        self.record_undo(HistoryEntry::Paragraph {
            block_index,
            before: Box::new(before),
            after: Box::new(after),
        });
    }
}

pub struct AppRuntimeState {
    pub active_tab_id: Mutex<String>,
    pub tabs: Mutex<HashMap<String, TabCache>>,
    pub settings: Mutex<Option<UserSettings>>,
    pub dirty: Mutex<bool>,
    pub allow_close: Mutex<bool>,
}

impl Default for AppRuntimeState {
    fn default() -> Self {
        Self {
            active_tab_id: Mutex::new("default".to_string()),
            tabs: Mutex::new(HashMap::new()),
            settings: Mutex::new(None),
            dirty: Mutex::new(false),
            allow_close: Mutex::new(false),
        }
    }
}

fn detect_system_locale() -> String {
    #[cfg(windows)]
    {
        let mut buf = [0u16; 85];
        let len = unsafe { windows::Win32::Globalization::GetUserDefaultLocaleName(&mut buf) };
        if len > 1 {
            let s = String::from_utf16_lossy(&buf[..(len as usize - 1)]);
            if !s.trim().is_empty() {
                return s;
            }
        }
    }
    for var in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(val) = std::env::var(var) {
            let trimmed = val.trim();
            if !trimmed.is_empty() && !trimmed.eq_ignore_ascii_case("C") && !trimmed.eq_ignore_ascii_case("POSIX") {
                return trimmed.to_string();
            }
        }
    }
    "en-US".to_string()
}

fn default_ui_language() -> String {
    let loc = detect_system_locale().to_ascii_lowercase();
    if loc.starts_with("it") {
        "it".to_string()
    } else {
        "en".to_string()
    }
}

fn default_spell_lang() -> String {
    let loc = detect_system_locale().to_ascii_lowercase();
    if loc.starts_with("it") {
        "it-IT".to_string()
    } else {
        "en-US".to_string()
    }
}

fn default_true_bool() -> bool {
    true
}

fn default_ui_theme() -> String {
    "dark".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserSettings {
    pub paper_theme: String,
    pub zoom: f64,
    pub typewriter_mode: bool,
    #[serde(default = "default_ui_language")]
    pub language: String,
    pub default_watermark: String,
    #[serde(default = "default_true_bool")]
    pub spellcheck_enabled: bool,
    #[serde(default = "default_spell_lang")]
    pub spellcheck_language: String,
    #[serde(default)]
    pub custom_dictionary: Vec<String>,
    #[serde(default = "default_ui_theme")]
    pub ui_theme: String,
}

impl Default for UserSettings {
    fn default() -> Self {
        Self {
            paper_theme: "white".to_string(),
            zoom: 1.0,
            typewriter_mode: false,
            language: default_ui_language(),
            default_watermark: String::new(),
            spellcheck_enabled: spellcheck::is_available(),
            spellcheck_language: default_spell_lang(),
            custom_dictionary: Vec::new(),
            ui_theme: "dark".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct DocumentBundle {
    pub document: Arc<Document>,
    pub layout: Arc<LayoutDocument>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ReorderResult {
    pub bundle: DocumentBundle,
    pub new_block_index: Option<usize>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ReplaceResult {
    pub bundle: DocumentBundle,
    pub replaced_count: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct PasteResult {
    pub bundle: DocumentBundle,
    pub target_block_index: Option<usize>,
    pub pasted_count: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct HistoryState {
    pub can_undo: bool,
    pub can_redo: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct UndoRedoResult {
    pub bundle: DocumentBundle,
    pub selected_block_index: Option<usize>,
    pub can_undo: bool,
    pub can_redo: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct CompareResult {
    pub bundle: DocumentBundle,
    pub changed_paragraphs: usize,
    pub revised_pages: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupEntry {
    pub path: String,
    pub name: String,
    pub modified_epoch: u64,
    pub size_bytes: u64,
}

static RESOLVED_APP_DATA_DIR: OnceLock<PathBuf> = OnceLock::new();

fn fallback_app_data_dir() -> PathBuf {
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        PathBuf::from(local).join("Screenplay")
    } else if let Ok(xdg) = std::env::var("XDG_DATA_HOME") {
        PathBuf::from(xdg).join("com.screenplay.app")
    } else if let Ok(home) = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")) {
        #[cfg(target_os = "macos")]
        {
            PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join("com.screenplay.app")
        }
        #[cfg(not(target_os = "macos"))]
        {
            PathBuf::from(home)
                .join(".local")
                .join("share")
                .join("com.screenplay.app")
        }
    } else {
        PathBuf::from(".").join(".screenplay")
    }
}

fn init_app_data_dir(app: &tauri::App) {
    // Preserve existing Windows %LOCALAPPDATA%\Screenplay folder if already populated by the user;
    // otherwise use Tauri's standard OS-conventional app_data_dir on Windows, macOS, and Linux.
    #[cfg(windows)]
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        let legacy = PathBuf::from(local).join("Screenplay");
        if legacy.exists() {
            let _ = RESOLVED_APP_DATA_DIR.set(legacy);
            return;
        }
    }
    if let Ok(dir) = app.path().app_data_dir() {
        let _ = RESOLVED_APP_DATA_DIR.set(dir);
    }
}

fn app_data_dir() -> PathBuf {
    RESOLVED_APP_DATA_DIR
        .get()
        .cloned()
        .unwrap_or_else(fallback_app_data_dir)
}

fn backups_dir() -> PathBuf {
    app_data_dir().join("backups")
}

fn recent_json_path() -> PathBuf {
    app_data_dir().join("recent.json")
}

fn settings_json_path() -> PathBuf {
    app_data_dir().join("settings.json")
}

/// Maximum input file size allowed for screenplay/PDF/DOCX/RTF loading (128 MB DoS cap).
const MAX_INPUT_FILE_BYTES: u64 = 128 * 1024 * 1024;

/// Defense-in-depth IPC path guard: rejects NUL bytes and enforces the expected file extension
/// so a compromised WebView cannot read arbitrary system text files or overwrite executables.
fn validate_ipc_path_ext(path: &Path, allowed_exts: &[&str]) -> Result<(), String> {
    let raw = path.to_string_lossy();
    if raw.is_empty() || raw.contains('\0') {
        return Err("Invalid file path.".to_string());
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    if !allowed_exts.iter().any(|a| *a == ext) {
        return Err(format!(
            "Unsupported file extension '.{}' (allowed: {}).",
            ext,
            allowed_exts.join(", ")
        ));
    }
    Ok(())
}

fn read_bytes_bounded(path: &str, allowed_exts: &[&str]) -> Result<Vec<u8>, String> {
    let p = Path::new(path);
    validate_ipc_path_ext(p, allowed_exts)?;
    let meta = fs::metadata(p).map_err(|e| format!("Failed to stat {}: {}", path, e))?;
    if !meta.is_file() {
        return Err(format!("Path is not a regular file: {}", path));
    }
    if meta.len() > MAX_INPUT_FILE_BYTES {
        return Err(format!(
            "File {} exceeds maximum allowed size ({} MB).",
            path,
            MAX_INPUT_FILE_BYTES / (1024 * 1024)
        ));
    }
    fs::read(p).map_err(|e| format!("Failed to read {}: {}", path, e))
}

fn read_text_bounded(path: &str, allowed_exts: &[&str]) -> Result<String, String> {
    let bytes = read_bytes_bounded(path, allowed_exts)?;
    String::from_utf8(bytes).map_err(|e| format!("Invalid UTF-8 in {}: {}", path, e))
}

/// Crash-safe, symlink-safe atomic write: creates a brand-new temporary sibling file with
/// `OpenOptions::create_new(true)` (never following pre-existing symlinks), flushes to OS,
/// then atomically replaces the destination via `fs::rename`.
fn write_bytes_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create directory {}: {}", parent.display(), e))?;
        }
    }
    let pid = std::process::id();
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".to_string());

    let mut tmp_path = PathBuf::new();
    let mut created_file: Option<fs::File> = None;
    for attempt in 0u32..32 {
        let candidate =
            path.with_file_name(format!(".{}.{}.{}.{}.tmp", file_name, pid, stamp, attempt));
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(f) => {
                tmp_path = candidate;
                created_file = Some(f);
                break;
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => {
                return Err(format!(
                    "Failed to create temp file {}: {}",
                    candidate.display(),
                    e
                ));
            }
        }
    }
    let mut file = created_file
        .ok_or_else(|| "Failed to allocate unique temporary file for atomic save.".to_string())?;
    if let Err(e) = file.write_all(bytes) {
        drop(file);
        let _ = fs::remove_file(&tmp_path);
        return Err(format!(
            "Failed to write temp file {}: {}",
            tmp_path.display(),
            e
        ));
    }
    let _ = file.sync_all();
    drop(file);

    fs::rename(&tmp_path, path).map_err(|e| {
        let _ = fs::remove_file(&tmp_path);
        format!("Failed to commit atomic save to {}: {}", path.display(), e)
    })
}

fn sanitize_filename(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches('_');
    if trimmed.is_empty() {
        "untitled".to_string()
    } else {
        trimmed.chars().take(48).collect()
    }
}

fn active_tab_key(state: &State<'_, AppRuntimeState>) -> String {
    state
        .active_tab_id
        .lock()
        .map(|g| g.clone())
        .unwrap_or_else(|_| "default".to_string())
}

fn sync_global_dirty_from_tabs(state: &State<'_, AppRuntimeState>) {
    let any_dirty = state
        .tabs
        .lock()
        .map(|tabs| tabs.values().any(|t| t.dirty))
        .unwrap_or(false);
    if let Ok(mut d) = state.dirty.lock() {
        *d = any_dirty;
    }
}

fn cache_doc_and_layout(
    state: &State<'_, AppRuntimeState>,
    doc: Arc<Document>,
    layout: Arc<LayoutDocument>,
    wrap_cache: PaginationWrapCache,
    dirty: bool,
) {
    let key = active_tab_key(state);
    if let Ok(mut tabs) = state.tabs.lock() {
        tabs.insert(key, TabCache::new(doc, layout, wrap_cache, dirty));
    }
    sync_global_dirty_from_tabs(state);
}

fn cache_doc_only(state: &State<'_, AppRuntimeState>, doc: Arc<Document>, dirty: bool) {
    let key = active_tab_key(state);
    if let Ok(mut tabs) = state.tabs.lock() {
        if let Some(tab) = tabs.get_mut(&key) {
            tab.doc = doc;
            tab.dirty = dirty;
        } else {
            let mut wc = PaginationWrapCache::new();
            let layout = Arc::new(paginate_with_cache(&doc, &mut wc));
            tabs.insert(key, TabCache::new(doc, layout, wc, dirty));
        }
    }
    sync_global_dirty_from_tabs(state);
}

fn set_active_tab_dirty(state: &State<'_, AppRuntimeState>, dirty: bool) {
    let key = active_tab_key(state);
    if let Ok(mut tabs) = state.tabs.lock() {
        if let Some(tab) = tabs.get_mut(&key) {
            tab.dirty = dirty;
        }
    }
    sync_global_dirty_from_tabs(state);
}

fn resolve_doc_arc(
    doc: Option<Document>,
    state: &State<'_, AppRuntimeState>,
) -> Result<Arc<Document>, String> {
    if let Some(d) = doc {
        return Ok(Arc::new(d));
    }
    let key = active_tab_key(state);
    let tabs = state.tabs.lock().map_err(|e| e.to_string())?;
    tabs.get(&key)
        .map(|t| Arc::clone(&t.doc))
        .ok_or_else(|| "No active document cached in Rust state".to_string())
}

fn resolve_doc_and_layout_arcs(
    doc: Option<Document>,
    state: &State<'_, AppRuntimeState>,
) -> Result<(Arc<Document>, Option<Arc<LayoutDocument>>), String> {
    if let Some(d) = doc {
        return Ok((Arc::new(d), None));
    }
    let key = active_tab_key(state);
    let tabs = state.tabs.lock().map_err(|e| e.to_string())?;
    tabs.get(&key)
        .map(|t| (Arc::clone(&t.doc), Some(Arc::clone(&t.layout))))
        .ok_or_else(|| "No active document cached in Rust state".to_string())
}

fn read_settings_from_disk() -> UserSettings {
    let path = settings_json_path();
    let Ok(raw) = fs::read_to_string(path) else {
        return UserSettings::default();
    };
    serde_json::from_str::<UserSettings>(&raw).unwrap_or_default()
}

fn get_cached_settings(state: &State<'_, AppRuntimeState>) -> UserSettings {
    if let Ok(mut guard) = state.settings.lock() {
        if let Some(s) = guard.as_ref() {
            return s.clone();
        }
        let loaded = read_settings_from_disk();
        *guard = Some(loaded.clone());
        return loaded;
    }
    read_settings_from_disk()
}

fn paginate_fresh_bundle(doc: Document) -> (Arc<Document>, Arc<LayoutDocument>, PaginationWrapCache) {
    let mut wc = PaginationWrapCache::new();
    let layout = paginate_with_cache(&doc, &mut wc);
    (Arc::new(doc), Arc::new(layout), wc)
}

#[tauri::command]
fn new_document(state: State<'_, AppRuntimeState>) -> DocumentBundle {
    let mut doc = Document::new_us_letter_screenplay();
    doc.refresh_smart_type();
    let (doc_arc, layout_arc, wc) = paginate_fresh_bundle(doc);
    cache_doc_and_layout(&state, Arc::clone(&doc_arc), Arc::clone(&layout_arc), wc, false);
    DocumentBundle {
        document: doc_arc,
        layout: layout_arc,
    }
}

#[tauri::command]
fn paginate_document(
    mut doc: Document,
    record_undo: Option<bool>,
    state: State<'_, AppRuntimeState>,
) -> DocumentBundle {
    doc.refresh_smart_type();
    let key = active_tab_key(&state);
    let mut tabs = match state.tabs.lock() {
        Ok(g) => g,
        Err(_) => {
            let (d, l, _) = paginate_fresh_bundle(doc);
            return DocumentBundle {
                document: d,
                layout: l,
            };
        }
    };
    let (doc_arc, layout_arc) = if let Some(tab) = tabs.get_mut(&key) {
        if record_undo.unwrap_or(true) {
            let prev_arc = Arc::clone(&tab.doc);
            tab.record_undo(HistoryEntry::Snapshot { doc: prev_arc });
        }
        let layout_arc = Arc::new(paginate_with_cache(&doc, &mut tab.wrap_cache));
        let doc_arc = Arc::new(doc);
        tab.doc = Arc::clone(&doc_arc);
        tab.layout = Arc::clone(&layout_arc);
        tab.dirty = true;
        (doc_arc, layout_arc)
    } else {
        let mut wc = PaginationWrapCache::new();
        let layout_arc = Arc::new(paginate_with_cache(&doc, &mut wc));
        let doc_arc = Arc::new(doc);
        tabs.insert(
            key,
            TabCache::new(Arc::clone(&doc_arc), Arc::clone(&layout_arc), wc, true),
        );
        (doc_arc, layout_arc)
    };
    let any_dirty = tabs.values().any(|t| t.dirty);
    drop(tabs);
    if let Ok(mut d) = state.dirty.lock() {
        *d = any_dirty;
    }
    DocumentBundle {
        document: doc_arc,
        layout: layout_arc,
    }
}

/// Ultra-fast bidirectional delta pagination with persistent per-block `PaginationWrapCache`:
/// - Request: JS sends ONLY the modified paragraph's runs/type (~100 bytes instead of 850 KB).
/// - Rust re-wraps ONLY the edited paragraph (all unchanged paragraphs hit `PaginationWrapCache`).
/// - Response: Rust computes `diff_layout(prev, next)` and sends ONLY the 1–2 changed pages.
#[tauri::command]
fn update_paragraph_delta(
    block_index: usize,
    runs: Vec<TextRun>,
    element_type: Option<ElementType>,
    revision_id: Option<u32>,
    coalesce: Option<bool>,
    state: State<'_, AppRuntimeState>,
) -> Result<LayoutDelta, String> {
    let key = active_tab_key(&state);
    let mut tabs = state.tabs.lock().map_err(|e| e.to_string())?;
    let tab = tabs
        .get_mut(&key)
        .ok_or_else(|| "No active document cached in Rust state".to_string())?;
    let (before_para, after_para) = {
        let doc = Arc::make_mut(&mut tab.doc);
        let blk = doc
            .blocks
            .get_mut(block_index)
            .ok_or_else(|| format!("Block index {} out of range", block_index))?;
        match blk {
            ContentBlock::Paragraph(p) => {
                let before = p.clone();
                p.runs = runs;
                if let Some(et) = element_type {
                    p.element_type = et;
                }
                p.revision_id = revision_id;
                if !p.alternates.is_empty() && p.active_alternate < p.alternates.len() {
                    p.alternates[p.active_alternate] = p.plain_text();
                }
                (before, p.clone())
            }
            ContentBlock::DualDialogue(_) => {
                return Err("Delta update targets DualDialogue block".to_string());
            }
        }
    };
    tab.record_paragraph_undo(block_index, before_para, after_para, coalesce.unwrap_or(true));
    let next_layout = paginate_with_cache(&tab.doc, &mut tab.wrap_cache);
    let delta = diff_layout(Some(tab.layout.as_ref()), &next_layout);
    tab.layout = Arc::new(next_layout);
    tab.dirty = true;
    drop(tabs);
    if let Ok(mut d) = state.dirty.lock() {
        *d = true;
    }
    Ok(delta)
}

#[tauri::command]
fn new_document_from_template(
    template_id: String,
    state: State<'_, AppRuntimeState>,
) -> DocumentBundle {
    let mut doc = Document::new_from_template(&template_id);
    doc.refresh_smart_type();
    let (doc_arc, layout_arc, wc) = paginate_fresh_bundle(doc);
    cache_doc_and_layout(&state, Arc::clone(&doc_arc), Arc::clone(&layout_arc), wc, false);
    DocumentBundle {
        document: doc_arc,
        layout: layout_arc,
    }
}

/// Applies a formatting template (`feature`, `feature_a4`, `tv_drama_1hr`, `sitcom`, `stageplay`,
/// `comic`, `av_doc`) IN-PLACE to the active screenplay without losing any text, notes, or beats,
/// and immediately repaginates the entire script.
#[tauri::command]
fn apply_format_template_cmd(
    doc: Option<Document>,
    template_id: String,
    state: State<'_, AppRuntimeState>,
) -> Result<DocumentBundle, String> {
    let (bundle, _) = mutate_active_doc(doc, &state, |d| d.apply_format_template(&template_id))?;
    Ok(bundle)
}

/// Instant metadata-only sync (Beats, Highlights, Outline Groups, Bookmarks, Breakdown Tags):
/// updates Rust cache in <0.1ms WITHOUT re-paginating the entire screenplay!
#[tauri::command]
#[allow(clippy::too_many_arguments)]
fn update_doc_meta(
    beats: Option<Vec<BeatCard>>,
    beat_connections: Option<Vec<BeatConnection>>,
    beat_board_template: Option<String>,
    character_highlights: Option<std::collections::BTreeMap<String, String>>,
    outline_groups: Option<Vec<OutlineGroup>>,
    bookmarks: Option<Vec<Bookmark>>,
    tags: Option<Vec<ScriptTag>>,
    state: State<'_, AppRuntimeState>,
) -> Result<(), String> {
    let key = active_tab_key(&state);
    let mut tabs = state.tabs.lock().map_err(|e| e.to_string())?;
    if let Some(tab) = tabs.get_mut(&key) {
        let before = MetaSnapshot::from_doc(&tab.doc);
        {
            let doc = Arc::make_mut(&mut tab.doc);
            if let Some(b) = beats {
                doc.beats = b;
            }
            if let Some(bc) = beat_connections {
                doc.beat_connections = bc;
            }
            if let Some(tpl) = beat_board_template {
                doc.beat_board_template = tpl;
            }
            if let Some(h) = character_highlights {
                doc.character_highlights = h;
            }
            if let Some(og) = outline_groups {
                doc.outline_groups = og;
            }
            if let Some(bm) = bookmarks {
                doc.bookmarks = bm;
            }
            if let Some(tg) = tags {
                doc.tags = tg;
            }
        }
        let after = MetaSnapshot::from_doc(&tab.doc);
        tab.record_undo(HistoryEntry::Meta {
            before: Box::new(before),
            after: Box::new(after),
        });
        tab.dirty = true;
    }
    drop(tabs);
    sync_global_dirty_from_tabs(&state);
    Ok(())
}

#[tauri::command]
fn set_scene_color_cmd(
    block_index: usize,
    color: Option<String>,
    state: State<'_, AppRuntimeState>,
) -> Result<(), String> {
    let key = active_tab_key(&state);
    let mut tabs = state.tabs.lock().map_err(|e| e.to_string())?;
    if let Some(tab) = tabs.get_mut(&key) {
        let doc = Arc::make_mut(&mut tab.doc);
        if let Some(ContentBlock::Paragraph(p)) = doc.blocks.get_mut(block_index) {
            let sp = p
                .scene_properties
                .get_or_insert_with(screenplay_core::model::SceneProperties::default);
            sp.color = color;
            tab.dirty = true;
        }
    }
    drop(tabs);
    sync_global_dirty_from_tabs(&state);
    Ok(())
}

#[tauri::command]
fn set_paragraph_alternates_cmd(
    block_index: usize,
    alternates: Vec<String>,
    active_alternate: usize,
    state: State<'_, AppRuntimeState>,
) -> Result<(), String> {
    let key = active_tab_key(&state);
    let mut tabs = state.tabs.lock().map_err(|e| e.to_string())?;
    if let Some(tab) = tabs.get_mut(&key) {
        let doc = Arc::make_mut(&mut tab.doc);
        if let Some(ContentBlock::Paragraph(p)) = doc.blocks.get_mut(block_index) {
            p.alternates = alternates;
            p.active_alternate = active_alternate;
            tab.dirty = true;
        }
    }
    drop(tabs);
    sync_global_dirty_from_tabs(&state);
    Ok(())
}

/// Associates the active Rust tab slot with the frontend's tab UUID so subsequent
/// `Ctrl+Tab` switches operate in O(1) with zero JSON document payload!
/// - If migrating from the initial `"default"` startup slot, re-keys it to `tab_id`.
/// - Otherwise preserves the previous tab in `tabs` and points `active_tab_id` at `tab_id`
///   so a subsequent `new_document` / `open_fdx` populates the new tab without overwriting old tabs.
#[tauri::command]
fn register_active_tab_id_cmd(tab_id: String, state: State<'_, AppRuntimeState>) {
    let prev_key = active_tab_key(&state);
    if prev_key == tab_id {
        return;
    }
    if prev_key == "default" {
        if let Ok(mut tabs) = state.tabs.lock() {
            if !tabs.contains_key(&tab_id) {
                if let Some(entry) = tabs.remove(&prev_key) {
                    tabs.insert(tab_id.clone(), entry);
                }
            }
        }
    }
    if let Ok(mut active) = state.active_tab_id.lock() {
        *active = tab_id;
    }
}

/// Zero-payload O(1) tab switch in Rust RAM cache. Returns `true` if `tab_id` was already
/// cached in Rust; `false` if the frontend should hydrate it via `restore_cached_doc_cmd`.
#[tauri::command]
fn switch_cached_tab_cmd(
    tab_id: String,
    any_dirty: bool,
    state: State<'_, AppRuntimeState>,
) -> bool {
    if let Ok(mut d) = state.dirty.lock() {
        *d = any_dirty;
    }
    let has_tab = state
        .tabs
        .lock()
        .map(|t| t.contains_key(&tab_id))
        .unwrap_or(false);
    if has_tab {
        if let Ok(mut active) = state.active_tab_id.lock() {
            *active = tab_id;
        }
    }
    has_tab
}

/// Drops a closed tab's cached document, layout, and wrap cache from Rust RAM.
#[tauri::command]
fn close_cached_tab_cmd(tab_id: String, state: State<'_, AppRuntimeState>) {
    if let Ok(mut tabs) = state.tabs.lock() {
        tabs.remove(&tab_id);
    }
    sync_global_dirty_from_tabs(&state);
}

#[tauri::command]
fn restore_cached_doc_cmd(
    doc: Document,
    layout: LayoutDocument,
    any_dirty: bool,
    tab_id: Option<String>,
    state: State<'_, AppRuntimeState>,
) {
    if let Some(tid) = tab_id {
        if let Ok(mut active) = state.active_tab_id.lock() {
            *active = tid;
        }
    }
    cache_doc_and_layout(
        &state,
        Arc::new(doc),
        Arc::new(layout),
        PaginationWrapCache::new(),
        any_dirty,
    );
    if let Ok(mut d) = state.dirty.lock() {
        *d = any_dirty;
    }
}

#[tauri::command]
fn set_dirty_state(dirty: bool, state: State<'_, AppRuntimeState>) {
    if let Ok(mut d) = state.dirty.lock() {
        *d = dirty;
    }
}

#[tauri::command]
fn confirm_close_window(app: tauri::AppHandle, state: State<'_, AppRuntimeState>) {
    if let Ok(mut allow) = state.allow_close.lock() {
        *allow = true;
    }
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.close();
    }
}

#[tauri::command]
fn get_startup_file() -> Option<String> {
    std::env::args().skip(1).find(|arg| {
        let lower = arg.to_ascii_lowercase();
        (lower.ends_with(".fdx")
            || lower.ends_with(".fdr")
            || lower.ends_with(".fdt")
            || lower.ends_with(".fountain")
            || lower.ends_with(".pdf")
            || lower.ends_with(".docx")
            || lower.ends_with(".rtf"))
            && PathBuf::from(arg).exists()
    })
}

#[tauri::command]
async fn import_docx_file(
    path: String,
    state: State<'_, AppRuntimeState>,
) -> Result<DocumentBundle, String> {
    let (doc_arc, layout_arc, wc) = tauri::async_runtime::spawn_blocking(move || {
        let bytes = read_bytes_bounded(&path, &["docx"])?;
        let doc = import_docx(&bytes)?;
        Ok::<_, String>(paginate_fresh_bundle(doc))
    })
    .await
    .map_err(|e| format!("DOCX import task failed: {}", e))??;

    cache_doc_and_layout(&state, Arc::clone(&doc_arc), Arc::clone(&layout_arc), wc, true);
    Ok(DocumentBundle {
        document: doc_arc,
        layout: layout_arc,
    })
}

#[tauri::command]
async fn import_rtf_file(
    path: String,
    state: State<'_, AppRuntimeState>,
) -> Result<DocumentBundle, String> {
    let (doc_arc, layout_arc, wc) = tauri::async_runtime::spawn_blocking(move || {
        let bytes = read_bytes_bounded(&path, &["rtf"])?;
        let doc = import_rtf(&bytes)?;
        Ok::<_, String>(paginate_fresh_bundle(doc))
    })
    .await
    .map_err(|e| format!("RTF import task failed: {}", e))??;

    cache_doc_and_layout(&state, Arc::clone(&doc_arc), Arc::clone(&layout_arc), wc, true);
    Ok(DocumentBundle {
        document: doc_arc,
        layout: layout_arc,
    })
}

#[tauri::command]
async fn import_fdr_file(
    path: String,
    state: State<'_, AppRuntimeState>,
) -> Result<DocumentBundle, String> {
    let (doc_arc, layout_arc, wc) = tauri::async_runtime::spawn_blocking(move || {
        let bytes = read_bytes_bounded(&path, &["fdr", "fdt"])?;
        let doc = import_fdr(&bytes)?;
        Ok::<_, String>(paginate_fresh_bundle(doc))
    })
    .await
    .map_err(|e| format!("FDR import task failed: {}", e))??;

    cache_doc_and_layout(&state, Arc::clone(&doc_arc), Arc::clone(&layout_arc), wc, true);
    Ok(DocumentBundle {
        document: doc_arc,
        layout: layout_arc,
    })
}

#[tauri::command]
async fn export_breakdown_file(
    path: String,
    doc: Option<Document>,
    format: String,
    state: State<'_, AppRuntimeState>,
) -> Result<usize, String> {
    validate_ipc_path_ext(Path::new(&path), &["csv", "sex", "xml"])?;
    let (doc_arc, cached_layout) = resolve_doc_and_layout_arcs(doc, &state)?;
    tauri::async_runtime::spawn_blocking(move || {
        let layout_arc = cached_layout.unwrap_or_else(|| {
            let mut wc = PaginationWrapCache::new();
            Arc::new(paginate_with_cache(&doc_arc, &mut wc))
        });
        let content = if format.eq_ignore_ascii_case("sex") || format.eq_ignore_ascii_case("xml") {
            breakdown_to_movie_magic_sex(&doc_arc, &layout_arc)
        } else {
            breakdown_to_csv(&doc_arc, &layout_arc)
        };
        write_bytes_atomic(Path::new(&path), content.as_bytes())?;
        Ok(content.len())
    })
    .await
    .map_err(|e| format!("Breakdown export task failed: {}", e))?
}

#[tauri::command]
async fn import_pdf_file(
    path: String,
    state: State<'_, AppRuntimeState>,
) -> Result<DocumentBundle, String> {
    let (doc_arc, layout_arc, wc) = tauri::async_runtime::spawn_blocking(move || {
        let bytes = read_bytes_bounded(&path, &["pdf"])?;
        let doc = import_pdf(&bytes)?;
        Ok::<_, String>(paginate_fresh_bundle(doc))
    })
    .await
    .map_err(|e| format!("PDF import task failed: {}", e))??;

    cache_doc_and_layout(&state, Arc::clone(&doc_arc), Arc::clone(&layout_arc), wc, true);
    Ok(DocumentBundle {
        document: doc_arc,
        layout: layout_arc,
    })
}

#[tauri::command]
async fn open_fdx(
    path: String,
    state: State<'_, AppRuntimeState>,
) -> Result<DocumentBundle, String> {
    let path_for_recent = path.clone();
    let (doc_arc, layout_arc, wc) = tauri::async_runtime::spawn_blocking(move || {
        let xml = read_text_bounded(&path, &["fdx", "xml"])?;
        let doc = parse_fdx(&xml).map_err(|e| format!("Failed to parse FDX: {}", e))?;
        let bundle = paginate_fresh_bundle(doc);
        let _ = remember_recent_file(path_for_recent);
        Ok::<_, String>(bundle)
    })
    .await
    .map_err(|e| format!("Open FDX task failed: {}", e))??;

    cache_doc_and_layout(&state, Arc::clone(&doc_arc), Arc::clone(&layout_arc), wc, false);
    Ok(DocumentBundle {
        document: doc_arc,
        layout: layout_arc,
    })
}

#[tauri::command]
async fn save_fdx(
    path: String,
    doc: Option<Document>,
    state: State<'_, AppRuntimeState>,
) -> Result<(), String> {
    validate_ipc_path_ext(Path::new(&path), &["fdx", "xml"])?;
    let explicit = doc.is_some();
    let doc_arc = resolve_doc_arc(doc, &state)?;
    let doc_for_write = Arc::clone(&doc_arc);
    let path_for_write = path.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let xml = serialize_fdx(&doc_for_write)
            .map_err(|e| format!("Failed to serialize FDX: {}", e))?;
        write_bytes_atomic(Path::new(&path_for_write), xml.as_bytes())?;
        let _ = remember_recent_file(path_for_write);
        Ok::<_, String>(())
    })
    .await
    .map_err(|e| format!("Save FDX task failed: {}", e))??;

    if explicit {
        cache_doc_only(&state, doc_arc, false);
    } else {
        set_active_tab_dirty(&state, false);
    }
    Ok(())
}

#[tauri::command]
async fn import_fountain_file(
    path: String,
    state: State<'_, AppRuntimeState>,
) -> Result<DocumentBundle, String> {
    let (doc_arc, layout_arc, wc) = tauri::async_runtime::spawn_blocking(move || {
        let txt = read_text_bounded(&path, &["fountain", "spmd", "txt"])?;
        let doc = import_fountain(&txt);
        Ok::<_, String>(paginate_fresh_bundle(doc))
    })
    .await
    .map_err(|e| format!("Fountain import task failed: {}", e))??;

    cache_doc_and_layout(&state, Arc::clone(&doc_arc), Arc::clone(&layout_arc), wc, true);
    Ok(DocumentBundle {
        document: doc_arc,
        layout: layout_arc,
    })
}

#[tauri::command]
async fn export_fountain_file(
    path: String,
    doc: Option<Document>,
    state: State<'_, AppRuntimeState>,
) -> Result<(), String> {
    validate_ipc_path_ext(Path::new(&path), &["fountain", "spmd", "txt"])?;
    let doc_arc = resolve_doc_arc(doc, &state)?;
    tauri::async_runtime::spawn_blocking(move || {
        let txt = export_fountain(&doc_arc);
        write_bytes_atomic(Path::new(&path), txt.as_bytes())
    })
    .await
    .map_err(|e| format!("Fountain export task failed: {}", e))?
}

#[tauri::command]
async fn export_pdf_file(
    path: String,
    doc: Option<Document>,
    state: State<'_, AppRuntimeState>,
) -> Result<usize, String> {
    validate_ipc_path_ext(Path::new(&path), &["pdf"])?;
    let doc_arc = resolve_doc_arc(doc, &state)?;
    tauri::async_runtime::spawn_blocking(move || {
        let bytes = export_pdf(&doc_arc);
        let len = bytes.len();
        write_bytes_atomic(Path::new(&path), &bytes)?;
        Ok(len)
    })
    .await
    .map_err(|e| format!("PDF export task failed: {}", e))?
}

#[tauri::command]
async fn export_pdf_with_options_file(
    path: String,
    doc: Option<Document>,
    options: PdfExportOptions,
    state: State<'_, AppRuntimeState>,
) -> Result<usize, String> {
    validate_ipc_path_ext(Path::new(&path), &["pdf"])?;
    let (doc_arc, cached_layout) = resolve_doc_and_layout_arcs(doc, &state)?;
    tauri::async_runtime::spawn_blocking(move || {
        let layout_arc = cached_layout.unwrap_or_else(|| {
            let mut wc = PaginationWrapCache::new();
            Arc::new(paginate_with_cache(&doc_arc, &mut wc))
        });
        let bytes = export_pdf_with_options(&doc_arc, &layout_arc, &options);
        let len = bytes.len();
        write_bytes_atomic(Path::new(&path), &bytes)?;
        Ok(len)
    })
    .await
    .map_err(|e| format!("PDF export task failed: {}", e))?
}

#[tauri::command]
async fn get_reports(
    doc: Option<Document>,
    state: State<'_, AppRuntimeState>,
) -> Result<ProductionReports, String> {
    let (doc_arc, cached_layout) = resolve_doc_and_layout_arcs(doc, &state)?;
    tauri::async_runtime::spawn_blocking(move || {
        let layout_arc = cached_layout.unwrap_or_else(|| {
            let mut wc = PaginationWrapCache::new();
            Arc::new(paginate_with_cache(&doc_arc, &mut wc))
        });
        generate_reports_from_layout(&doc_arc, &layout_arc)
    })
    .await
    .map_err(|e| format!("Reports task failed: {}", e))
}

#[tauri::command]
async fn export_report_csv(
    path: String,
    doc: Option<Document>,
    section: String,
    state: State<'_, AppRuntimeState>,
) -> Result<usize, String> {
    validate_ipc_path_ext(Path::new(&path), &["csv"])?;
    let (doc_arc, cached_layout) = resolve_doc_and_layout_arcs(doc, &state)?;
    tauri::async_runtime::spawn_blocking(move || {
        let layout_arc = cached_layout.unwrap_or_else(|| {
            let mut wc = PaginationWrapCache::new();
            Arc::new(paginate_with_cache(&doc_arc, &mut wc))
        });
        let reports = generate_reports_from_layout(&doc_arc, &layout_arc);
        let csv = reports_to_csv(&reports, &section);
        let len = csv.len();
        write_bytes_atomic(Path::new(&path), csv.as_bytes())?;
        Ok(len)
    })
    .await
    .map_err(|e| format!("CSV report export task failed: {}", e))?
}

#[tauri::command]
async fn compare_with_fdx(
    doc: Option<Document>,
    baseline_path: String,
    state: State<'_, AppRuntimeState>,
) -> Result<CompareResult, String> {
    let doc_arc = resolve_doc_arc(doc, &state)?;
    let (next_doc, next_layout, wc, changed_paragraphs, revised_pages) =
        tauri::async_runtime::spawn_blocking(move || {
            let xml = read_text_bounded(&baseline_path, &["fdx", "xml"])?;
            let baseline =
                parse_fdx(&xml).map_err(|e| format!("Failed to parse baseline FDX: {}", e))?;
            let mut owned = (*doc_arc).clone();
            let changed_paragraphs = compare_with_previous_draft(&mut owned, &baseline);
            let (d_arc, l_arc, wc) = paginate_fresh_bundle(owned);
            let revised_pages = l_arc.pages.iter().filter(|p| p.has_revisions).count();
            Ok::<_, String>((d_arc, l_arc, wc, changed_paragraphs, revised_pages))
        })
        .await
        .map_err(|e| format!("Compare FDX task failed: {}", e))??;

    let key = active_tab_key(&state);
    if let Ok(mut tabs) = state.tabs.lock() {
        if let Some(tab) = tabs.get_mut(&key) {
            let prev = Arc::clone(&tab.doc);
            tab.record_undo(HistoryEntry::Snapshot { doc: prev });
            tab.doc = Arc::clone(&next_doc);
            tab.layout = Arc::clone(&next_layout);
            tab.wrap_cache = wc;
            tab.dirty = true;
        } else {
            tabs.insert(
                key,
                TabCache::new(Arc::clone(&next_doc), Arc::clone(&next_layout), wc, true),
            );
        }
    }
    sync_global_dirty_from_tabs(&state);
    Ok(CompareResult {
        bundle: DocumentBundle {
            document: next_doc,
            layout: next_layout,
        },
        changed_paragraphs,
        revised_pages,
    })
}

fn mutate_active_doc<F, R>(
    doc: Option<Document>,
    state: &State<'_, AppRuntimeState>,
    f: F,
) -> Result<(DocumentBundle, R), String>
where
    F: FnOnce(&mut Document) -> R,
{
    let key = active_tab_key(state);
    let mut tabs = state.tabs.lock().map_err(|e| e.to_string())?;
    let (doc_arc, layout_arc, res) = if let Some(mut d) = doc {
        let res = f(&mut d);
        if let Some(tab) = tabs.get_mut(&key) {
            let prev_arc = Arc::clone(&tab.doc);
            tab.record_undo(HistoryEntry::Snapshot { doc: prev_arc });
            let layout_arc = Arc::new(paginate_with_cache(&d, &mut tab.wrap_cache));
            let doc_arc = Arc::new(d);
            tab.doc = Arc::clone(&doc_arc);
            tab.layout = Arc::clone(&layout_arc);
            tab.dirty = true;
            (doc_arc, layout_arc, res)
        } else {
            let mut wc = PaginationWrapCache::new();
            let layout_arc = Arc::new(paginate_with_cache(&d, &mut wc));
            let doc_arc = Arc::new(d);
            tabs.insert(
                key,
                TabCache::new(Arc::clone(&doc_arc), Arc::clone(&layout_arc), wc, true),
            );
            (doc_arc, layout_arc, res)
        }
    } else if let Some(tab) = tabs.get_mut(&key) {
        let prev_arc = Arc::clone(&tab.doc);
        tab.record_undo(HistoryEntry::Snapshot { doc: prev_arc });
        let doc_mut = Arc::make_mut(&mut tab.doc);
        let res = f(doc_mut);
        let next_layout = Arc::new(paginate_with_cache(doc_mut, &mut tab.wrap_cache));
        tab.layout = Arc::clone(&next_layout);
        tab.dirty = true;
        (Arc::clone(&tab.doc), next_layout, res)
    } else {
        return Err("No active document cached in Rust state".to_string());
    };
    let any_dirty = tabs.values().any(|t| t.dirty);
    drop(tabs);
    if let Ok(mut d) = state.dirty.lock() {
        *d = any_dirty;
    }

    Ok((
        DocumentBundle {
            document: doc_arc,
            layout: layout_arc,
        },
        res,
    ))
}

#[tauri::command]
fn get_history_state_cmd(state: State<'_, AppRuntimeState>) -> HistoryState {
    let key = active_tab_key(&state);
    state
        .tabs
        .lock()
        .ok()
        .and_then(|tabs| {
            tabs.get(&key).map(|t| HistoryState {
                can_undo: !t.undo_stack.is_empty(),
                can_redo: !t.redo_stack.is_empty(),
            })
        })
        .unwrap_or(HistoryState {
            can_undo: false,
            can_redo: false,
        })
}

fn apply_history_step(
    state: &State<'_, AppRuntimeState>,
    is_undo: bool,
) -> Result<Option<UndoRedoResult>, String> {
    let key = active_tab_key(state);
    let mut tabs = state.tabs.lock().map_err(|e| e.to_string())?;
    let Some(tab) = tabs.get_mut(&key) else {
        return Ok(None);
    };
    let entry = if is_undo {
        tab.undo_stack.pop()
    } else {
        tab.redo_stack.pop()
    };
    let Some(entry) = entry else {
        return Ok(None);
    };

    let mut selected_block_index = None;
    match entry {
        HistoryEntry::Paragraph {
            block_index,
            before,
            after,
        } => {
            let target_para = if is_undo {
                (*before).clone()
            } else {
                (*after).clone()
            };
            {
                let doc_mut = Arc::make_mut(&mut tab.doc);
                if let Some(blk) = doc_mut.blocks.get_mut(block_index) {
                    *blk = ContentBlock::Paragraph(target_para);
                }
            }
            let next_layout = Arc::new(paginate_with_cache(&tab.doc, &mut tab.wrap_cache));
            tab.layout = next_layout;
            selected_block_index = Some(block_index);
            let pushed = HistoryEntry::Paragraph {
                block_index,
                before,
                after,
            };
            if is_undo {
                push_bounded_history(&mut tab.redo_stack, pushed);
            } else {
                push_bounded_history(&mut tab.undo_stack, pushed);
            }
        }
        HistoryEntry::Meta { before, after } => {
            {
                let doc_mut = Arc::make_mut(&mut tab.doc);
                if is_undo {
                    before.apply_to(doc_mut);
                } else {
                    after.apply_to(doc_mut);
                }
            }
            let pushed = HistoryEntry::Meta { before, after };
            if is_undo {
                push_bounded_history(&mut tab.redo_stack, pushed);
            } else {
                push_bounded_history(&mut tab.undo_stack, pushed);
            }
        }
        HistoryEntry::Snapshot { doc: restored } => {
            let current_arc = Arc::clone(&tab.doc);
            let pushed = HistoryEntry::Snapshot { doc: current_arc };
            if is_undo {
                push_bounded_history(&mut tab.redo_stack, pushed);
            } else {
                push_bounded_history(&mut tab.undo_stack, pushed);
            }
            let next_layout = Arc::new(paginate_with_cache(&restored, &mut tab.wrap_cache));
            tab.doc = restored;
            tab.layout = next_layout;
        }
    }

    tab.dirty = true;
    let res = UndoRedoResult {
        bundle: DocumentBundle {
            document: Arc::clone(&tab.doc),
            layout: Arc::clone(&tab.layout),
        },
        selected_block_index,
        can_undo: !tab.undo_stack.is_empty(),
        can_redo: !tab.redo_stack.is_empty(),
    };
    drop(tabs);
    if let Ok(mut d) = state.dirty.lock() {
        *d = true;
    }
    Ok(Some(res))
}

#[tauri::command]
fn undo_cmd(state: State<'_, AppRuntimeState>) -> Result<Option<UndoRedoResult>, String> {
    apply_history_step(&state, true)
}

#[tauri::command]
fn redo_cmd(state: State<'_, AppRuntimeState>) -> Result<Option<UndoRedoResult>, String> {
    apply_history_step(&state, false)
}

#[tauri::command]
fn clear_revisions_cmd(
    doc: Option<Document>,
    state: State<'_, AppRuntimeState>,
) -> Result<DocumentBundle, String> {
    let (bundle, _) = mutate_active_doc(doc, &state, clear_all_revisions)?;
    Ok(bundle)
}

#[tauri::command]
fn toggle_lock_pages(
    doc: Option<Document>,
    lock: bool,
    state: State<'_, AppRuntimeState>,
) -> Result<DocumentBundle, String> {
    let (bundle, _) = mutate_active_doc(doc, &state, |d| {
        if lock {
            lock_pages(d);
        } else {
            unlock_pages(d);
        }
    })?;
    Ok(bundle)
}

#[tauri::command]
fn lock_scene_numbers(
    doc: Option<Document>,
    state: State<'_, AppRuntimeState>,
) -> Result<DocumentBundle, String> {
    let (bundle, _) = mutate_active_doc(doc, &state, number_and_lock_scenes)?;
    Ok(bundle)
}

#[tauri::command]
fn reorder_scene_cmd(
    doc: Option<Document>,
    from_scene_ord: usize,
    to_scene_ord: usize,
    state: State<'_, AppRuntimeState>,
) -> Result<ReorderResult, String> {
    let (bundle, new_block_index) =
        mutate_active_doc(doc, &state, |d| reorder_scene(d, from_scene_ord, to_scene_ord))?;
    Ok(ReorderResult {
        bundle,
        new_block_index,
    })
}

#[tauri::command]
fn merge_dual_dialogue_cmd(
    doc: Option<Document>,
    block_index: usize,
    state: State<'_, AppRuntimeState>,
) -> Result<ReorderResult, String> {
    let (bundle, new_block_index) =
        mutate_active_doc(doc, &state, |d| merge_into_dual_dialogue(d, block_index))?;
    Ok(ReorderResult {
        bundle,
        new_block_index,
    })
}

#[tauri::command]
fn split_dual_dialogue_cmd(
    doc: Option<Document>,
    block_index: usize,
    state: State<'_, AppRuntimeState>,
) -> Result<ReorderResult, String> {
    let (bundle, new_block_index) =
        mutate_active_doc(doc, &state, |d| split_dual_dialogue(d, block_index))?;
    Ok(ReorderResult {
        bundle,
        new_block_index,
    })
}

#[tauri::command]
fn rename_character_cmd(
    doc: Option<Document>,
    old_name: String,
    new_name: String,
    also_in_body: bool,
    state: State<'_, AppRuntimeState>,
) -> Result<ReplaceResult, String> {
    let (bundle, replaced_count) = mutate_active_doc(doc, &state, |d| {
        rename_character(d, &old_name, &new_name, also_in_body)
    })?;
    Ok(ReplaceResult {
        bundle,
        replaced_count,
    })
}

#[tauri::command]
fn rename_location_cmd(
    doc: Option<Document>,
    old_loc: String,
    new_loc: String,
    state: State<'_, AppRuntimeState>,
) -> Result<ReplaceResult, String> {
    let (bundle, replaced_count) =
        mutate_active_doc(doc, &state, |d| rename_location(d, &old_loc, &new_loc))?;
    Ok(ReplaceResult {
        bundle,
        replaced_count,
    })
}

#[tauri::command]
fn toggle_omit_scene_cmd(
    doc: Option<Document>,
    block_index: usize,
    state: State<'_, AppRuntimeState>,
) -> Result<DocumentBundle, String> {
    let (bundle, _) = mutate_active_doc(doc, &state, |d| toggle_omit_scene(d, block_index))?;
    Ok(bundle)
}

#[tauri::command]
fn replace_all_cmd(
    doc: Option<Document>,
    needle: String,
    replacement: String,
    case_sensitive: bool,
    state: State<'_, AppRuntimeState>,
) -> Result<ReplaceResult, String> {
    let (bundle, replaced_count) = mutate_active_doc(doc, &state, |d| {
        replace_all_text(d, &needle, &replacement, case_sensitive)
    })?;
    Ok(ReplaceResult {
        bundle,
        replaced_count,
    })
}

#[tauri::command]
fn search_blocks_cmd(
    query: String,
    case_sensitive: bool,
    state: State<'_, AppRuntimeState>,
) -> Result<Vec<usize>, String> {
    let doc_arc = resolve_doc_arc(None, &state)?;
    Ok(search_blocks(&doc_arc, &query, case_sensitive))
}

#[tauri::command]
fn paste_screenplay_text_cmd(
    doc: Option<Document>,
    block_index: usize,
    raw_text: String,
    state: State<'_, AppRuntimeState>,
) -> Result<PasteResult, String> {
    let (bundle, outcome) =
        mutate_active_doc(doc, &state, |d| paste_screenplay_text(d, block_index, &raw_text))?;
    let (target_block_index, pasted_count) = match outcome {
        Some((t, c)) => (Some(t), c),
        None => (None, 0),
    };
    Ok(PasteResult {
        bundle,
        target_block_index,
        pasted_count,
    })
}

#[tauri::command]
fn toggle_paragraph_style_cmd(
    block_index: usize,
    prop: String,
    sel_start: usize,
    sel_end: usize,
    state: State<'_, AppRuntimeState>,
) -> Result<LayoutDelta, String> {
    let key = active_tab_key(&state);
    let mut tabs = state.tabs.lock().map_err(|e| e.to_string())?;
    let tab = tabs
        .get_mut(&key)
        .ok_or_else(|| "No active document cached in Rust state".to_string())?;
    let (before_para, after_para) = {
        let doc = Arc::make_mut(&mut tab.doc);
        let active_rev = if doc.revisions.active {
            Some(doc.revisions.active_set_id)
        } else {
            None
        };
        let blk = doc
            .blocks
            .get_mut(block_index)
            .ok_or_else(|| format!("Block index {} out of range", block_index))?;
        match blk {
            ContentBlock::Paragraph(p) => {
                let before = p.clone();
                p.runs = toggle_run_style_utf16(&p.runs, &prop, sel_start, sel_end, active_rev);
                if let Some(rev) = active_rev {
                    p.revision_id = Some(rev);
                }
                (before, p.clone())
            }
            ContentBlock::DualDialogue(_) => {
                return Err("Style toggle targets DualDialogue block".to_string());
            }
        }
    };
    tab.record_paragraph_undo(block_index, before_para, after_para, false);
    let next_layout = paginate_with_cache(&tab.doc, &mut tab.wrap_cache);
    let delta = diff_layout(Some(tab.layout.as_ref()), &next_layout);
    tab.layout = Arc::new(next_layout);
    tab.dirty = true;
    drop(tabs);
    if let Ok(mut d) = state.dirty.lock() {
        *d = true;
    }
    Ok(delta)
}

#[tauri::command]
fn load_user_settings(state: State<'_, AppRuntimeState>) -> UserSettings {
    get_cached_settings(&state)
}

#[tauri::command]
fn save_user_settings(
    settings: UserSettings,
    state: State<'_, AppRuntimeState>,
) -> Result<(), String> {
    if let Ok(mut guard) = state.settings.lock() {
        *guard = Some(settings.clone());
    }
    let json = serde_json::to_string_pretty(&settings).map_err(|e| e.to_string())?;
    write_bytes_atomic(&settings_json_path(), json.as_bytes())
}

#[tauri::command]
async fn autosave_backup(
    doc: Option<Document>,
    current_path: Option<String>,
    state: State<'_, AppRuntimeState>,
) -> Result<String, String> {
    let doc_arc = resolve_doc_arc(doc, &state)?;
    tauri::async_runtime::spawn_blocking(move || {
        let dir = backups_dir();
        fs::create_dir_all(&dir).map_err(|e| format!("Cannot create backups dir: {}", e))?;

        let xml = serialize_fdx(&doc_arc).map_err(|e| format!("Serialize backup failed: {}", e))?;
        let epoch = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);

        let stem = current_path
            .as_deref()
            .and_then(|p| {
                PathBuf::from(p)
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
            })
            .unwrap_or_else(|| sanitize_filename(&doc_arc.title_page.title));

        let backup_path = dir.join(format!("{}_{}.fdx", sanitize_filename(&stem), epoch));
        write_bytes_atomic(&backup_path, xml.as_bytes())?;

        // Prune older backups beyond 25 snapshots
        if let Ok(entries) = fs::read_dir(&dir) {
            let mut files: Vec<(u64, PathBuf)> = entries
                .flatten()
                .filter_map(|e| {
                    let p = e.path();
                    if p.extension().and_then(|x| x.to_str()) != Some("fdx") {
                        return None;
                    }
                    let mtime = e
                        .metadata()
                        .ok()
                        .and_then(|m| m.modified().ok())
                        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                        .map(|d| d.as_secs())
                        .unwrap_or(0);
                    Some((mtime, p))
                })
                .collect();
            files.sort_by_key(|a| std::cmp::Reverse(a.0));
            for (_, old) in files.into_iter().skip(25) {
                let _ = fs::remove_file(old);
            }
        }

        Ok(backup_path.to_string_lossy().into_owned())
    })
    .await
    .map_err(|e| format!("Autosave backup task failed: {}", e))?
}

#[tauri::command]
fn list_backups() -> Vec<BackupEntry> {
    let dir = backups_dir();
    let Ok(entries) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut out: Vec<BackupEntry> = entries
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            if p.extension().and_then(|x| x.to_str()) != Some("fdx") {
                return None;
            }
            let meta = e.metadata().ok()?;
            let modified_epoch = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0);
            Some(BackupEntry {
                path: p.to_string_lossy().into_owned(),
                name: p
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                modified_epoch,
                size_bytes: meta.len(),
            })
        })
        .collect();
    out.sort_by_key(|a| std::cmp::Reverse(a.modified_epoch));
    out
}

#[tauri::command]
fn list_recent_files() -> Vec<String> {
    let path = recent_json_path();
    let Ok(raw) = fs::read_to_string(path) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<String>>(&raw)
        .unwrap_or_default()
        .into_iter()
        .filter(|p| PathBuf::from(p).exists())
        .collect()
}

#[tauri::command]
fn remember_recent_file(path: String) -> Result<Vec<String>, String> {
    let dir = app_data_dir();
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut items = list_recent_files();
    items.retain(|p| !p.eq_ignore_ascii_case(&path));
    items.insert(0, path);
    items.truncate(12);
    let json = serde_json::to_string_pretty(&items).map_err(|e| e.to_string())?;
    write_bytes_atomic(&recent_json_path(), json.as_bytes())?;
    Ok(items)
}

#[tauri::command]
async fn generate_calibration_fdx(
    path: String,
    state: State<'_, AppRuntimeState>,
) -> Result<DocumentBundle, String> {
    validate_ipc_path_ext(Path::new(&path), &["fdx", "xml"])?;
    let (doc_arc, layout_arc, wc) = tauri::async_runtime::spawn_blocking(move || {
        let doc = generate_fd13_calibration_script();
        let xml = serialize_fdx(&doc)
            .map_err(|e| format!("Failed to serialize calibration FDX: {}", e))?;
        write_bytes_atomic(Path::new(&path), xml.as_bytes())?;
        Ok::<_, String>(paginate_fresh_bundle(doc))
    })
    .await
    .map_err(|e| format!("Calibration FDX task failed: {}", e))??;

    cache_doc_and_layout(&state, Arc::clone(&doc_arc), Arc::clone(&layout_arc), wc, false);
    Ok(DocumentBundle {
        document: doc_arc,
        layout: layout_arc,
    })
}

#[tauri::command]
fn delete_text_range_cmd(
    doc: Option<Document>,
    start_block: usize,
    start_offset: usize,
    end_block: usize,
    end_offset: usize,
    state: State<'_, AppRuntimeState>,
) -> Result<ReorderResult, String> {
    let (bundle, focused) = mutate_active_doc(doc, &state, |d| {
        delete_text_range(d, start_block, start_offset, end_block, end_offset)
    })?;
    Ok(ReorderResult {
        bundle,
        new_block_index: Some(focused),
    })
}

#[tauri::command]
fn spellcheck_available_cmd() -> bool {
    spellcheck::is_available()
}

#[tauri::command]
async fn spellcheck_languages_cmd() -> Vec<String> {
    tauri::async_runtime::spawn_blocking(spellcheck::supported_languages)
        .await
        .unwrap_or_default()
}

#[tauri::command]
async fn spellcheck_text_cmd(
    text: String,
    language: String,
    extra_ignore: Vec<String>,
    state: State<'_, AppRuntimeState>,
) -> Result<Vec<SpellIssue>, String> {
    let custom_dict = get_cached_settings(&state).custom_dictionary;
    tauri::async_runtime::spawn_blocking(move || {
        spellcheck::check_text(&text, &language, &custom_dict, &extra_ignore, 6)
    })
    .await
    .map_err(|e| format!("Spellcheck task failed: {}", e))
}

#[tauri::command]
async fn spellcheck_document_cmd(
    doc: Option<Document>,
    language: String,
    state: State<'_, AppRuntimeState>,
) -> Result<Vec<ScriptSpellIssue>, String> {
    let doc_arc = resolve_doc_arc(doc, &state)?;
    let custom_dict = get_cached_settings(&state).custom_dictionary;
    tauri::async_runtime::spawn_blocking(move || {
        spellcheck::check_document(doc_arc, &language, &custom_dict)
    })
    .await
    .map_err(|e| format!("Spellcheck document task failed: {}", e))
}

#[tauri::command]
fn add_custom_dictionary_word_cmd(
    word: String,
    state: State<'_, AppRuntimeState>,
) -> Result<Vec<String>, String> {
    let clean = word.trim().to_string();
    let mut settings = get_cached_settings(&state);
    if clean.is_empty() {
        return Ok(settings.custom_dictionary);
    }
    if !settings
        .custom_dictionary
        .iter()
        .any(|w| w.eq_ignore_ascii_case(&clean))
    {
        settings.custom_dictionary.push(clean);
        settings.custom_dictionary.sort_by_key(|w| w.to_lowercase());
        save_user_settings(settings.clone(), state)?;
    }
    Ok(settings.custom_dictionary)
}

#[tauri::command]
fn remove_custom_dictionary_word_cmd(
    word: String,
    state: State<'_, AppRuntimeState>,
) -> Result<Vec<String>, String> {
    let clean = word.trim();
    let mut settings = get_cached_settings(&state);
    settings
        .custom_dictionary
        .retain(|w| !w.eq_ignore_ascii_case(clean));
    save_user_settings(settings.clone(), state)?;
    Ok(settings.custom_dictionary)
}

#[tauri::command]
async fn compare_with_fd_pdf(
    doc: Option<Document>,
    pdf_path: String,
    state: State<'_, AppRuntimeState>,
) -> Result<CalibrationReport, String> {
    let doc_arc = resolve_doc_arc(doc, &state)?;
    tauri::async_runtime::spawn_blocking(move || {
        let pdf_bytes = read_bytes_bounded(&pdf_path, &["pdf"])?;
        Ok(compare_with_reference_pdf(&doc_arc, &pdf_bytes))
    })
    .await
    .map_err(|e| format!("PDF calibration task failed: {}", e))?
}

#[tauri::command]
async fn compute_script_diff_cmd(
    doc: Option<Document>,
    baseline_path: String,
    state: State<'_, AppRuntimeState>,
) -> Result<ScriptDiffReport, String> {
    let doc_arc = resolve_doc_arc(doc, &state)?;
    tauri::async_runtime::spawn_blocking(move || {
        let lower = baseline_path.to_lowercase();
        let baseline = if lower.ends_with(".fountain") || lower.ends_with(".spmd") {
            let raw = read_text_bounded(&baseline_path, &["fountain", "spmd"])?;
            import_fountain(&raw)
        } else if lower.ends_with(".docx") {
            let bytes = read_bytes_bounded(&baseline_path, &["docx"])?;
            import_docx(&bytes)?
        } else {
            let raw = read_text_bounded(&baseline_path, &["fdx", "xml"])?;
            parse_fdx(&raw).map_err(|e| format!("Failed to parse baseline FDX: {}", e))?
        };
        let label = Path::new(&baseline_path)
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| baseline_path.clone());
        Ok(compute_script_diff(&doc_arc, &baseline, label))
    })
    .await
    .map_err(|e| format!("Script diff task failed: {}", e))?
}

#[tauri::command]
async fn export_diff_pdf_cmd(
    doc: Option<Document>,
    report: ScriptDiffReport,
    path: String,
    changes_only: bool,
    state: State<'_, AppRuntimeState>,
) -> Result<(), String> {
    validate_ipc_path_ext(Path::new(&path), &["pdf"])?;
    let doc_arc = resolve_doc_arc(doc, &state)?;
    tauri::async_runtime::spawn_blocking(move || {
        let bytes = export_diff_pdf(&doc_arc, &report, changes_only)
            .map_err(|e| format!("Diff PDF export failed: {}", e))?;
        write_bytes_atomic(Path::new(&path), &bytes)
    })
    .await
    .map_err(|e| format!("Diff PDF export task failed: {}", e))?
}

#[tauri::command]
async fn export_beat_board_svg_cmd(
    doc: Option<Document>,
    path: String,
    language: String,
    state: State<'_, AppRuntimeState>,
) -> Result<usize, String> {
    validate_ipc_path_ext(Path::new(&path), &["svg"])?;
    let doc_arc = resolve_doc_arc(doc, &state)?;
    tauri::async_runtime::spawn_blocking(move || {
        let svg = export_beat_board_svg(&doc_arc, &language);
        let len = svg.len();
        write_bytes_atomic(Path::new(&path), svg.as_bytes())?;
        Ok(len)
    })
    .await
    .map_err(|e| format!("Beat Board SVG export task failed: {}", e))?
}

#[tauri::command]
async fn export_docx_cmd(
    doc: Option<Document>,
    path: String,
    state: State<'_, AppRuntimeState>,
) -> Result<(), String> {
    validate_ipc_path_ext(Path::new(&path), &["docx"])?;
    let doc_arc = resolve_doc_arc(doc, &state)?;
    tauri::async_runtime::spawn_blocking(move || {
        let bytes = export_docx_bytes(&doc_arc)?;
        write_bytes_atomic(Path::new(&path), &bytes)
    })
    .await
    .map_err(|e| format!("DOCX export task failed: {}", e))?
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(AppRuntimeState::default())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            init_app_data_dir(app);
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let state = window.state::<AppRuntimeState>();
                let allow = state.allow_close.lock().map(|g| *g).unwrap_or(false);
                let dirty = state.dirty.lock().map(|g| *g).unwrap_or(false);
                if dirty && !allow {
                    api.prevent_close();
                    let _ = window.emit("app-close-requested", ());
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            new_document,
            new_document_from_template,
            apply_format_template_cmd,
            get_startup_file,
            paginate_document,
            update_paragraph_delta,
            update_doc_meta,
            undo_cmd,
            redo_cmd,
            get_history_state_cmd,
            set_scene_color_cmd,
            set_paragraph_alternates_cmd,
            register_active_tab_id_cmd,
            switch_cached_tab_cmd,
            close_cached_tab_cmd,
            restore_cached_doc_cmd,
            set_dirty_state,
            confirm_close_window,
            open_fdx,
            save_fdx,
            import_fountain_file,
            import_pdf_file,
            import_docx_file,
            import_rtf_file,
            import_fdr_file,
            export_fountain_file,
            export_beat_board_svg_cmd,
            export_docx_cmd,
            export_pdf_file,
            export_pdf_with_options_file,
            get_reports,
            export_report_csv,
            export_breakdown_file,
            compare_with_fdx,
            compute_script_diff_cmd,
            export_diff_pdf_cmd,
            clear_revisions_cmd,
            toggle_lock_pages,
            lock_scene_numbers,
            reorder_scene_cmd,
            merge_dual_dialogue_cmd,
            split_dual_dialogue_cmd,
            rename_character_cmd,
            rename_location_cmd,
            delete_text_range_cmd,
            spellcheck_available_cmd,
            spellcheck_languages_cmd,
            spellcheck_text_cmd,
            spellcheck_document_cmd,
            add_custom_dictionary_word_cmd,
            remove_custom_dictionary_word_cmd,
            toggle_omit_scene_cmd,
            replace_all_cmd,
            search_blocks_cmd,
            paste_screenplay_text_cmd,
            toggle_paragraph_style_cmd,
            load_user_settings,
            save_user_settings,
            autosave_backup,
            list_backups,
            list_recent_files,
            remember_recent_file,
            generate_calibration_fdx,
            compare_with_fd_pdf,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Screenplay");
}
