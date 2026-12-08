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
    BeatCard, BeatConnection, Bookmark, ContentBlock, CustomFormatPreset, Document, ElementType,
    OutlineGroup, Paragraph, ScriptTag, SmartTypeLists, TextRun,
};
use screenplay_core::ops::{
    clear_all_revisions, compare_with_previous_draft, delete_text_range, merge_into_dual_dialogue,
    paste_screenplay_text, rename_character, rename_location, reorder_scene, replace_all_text,
    search_blocks, split_dual_dialogue, toggle_omit_scene,
};
use screenplay_core::osf_highland_import::{import_fadein, import_highland};
use screenplay_core::paginator::{
    diff_layout, lock_pages, number_and_lock_scenes, paginate_with_cache,
    paginate_with_cache_dirty, unlock_pages, LayoutDelta, LayoutDocument, PaginationWrapCache,
};
use screenplay_core::pdf::{
    export_batch_cast_sides_with, export_batch_watermarked_pdfs_with, export_pdf_with_options,
    CastSideSummary, PdfExportOptions,
};
use screenplay_core::pdf_import::import_pdf;
use screenplay_core::reports::{
    breakdown_to_csv, breakdown_to_movie_magic_sex, generate_reports_from_layout, reports_to_csv,
    ProductionReports,
};
use serde::{Deserialize, Serialize};
use spellcheck::{ScriptSpellIssue, SpellIssue, SpellLanguageInfo};
use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::hash::{Hash, Hasher};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{Emitter, Manager, State, WindowEvent};
use tauri_plugin_updater::UpdaterExt;

const MAX_UNDO_ENTRIES: usize = 200;
const MAX_SNAPSHOT_ENTRIES: usize = 35;

#[derive(Debug, Clone, Serialize)]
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
    SpliceBlocks {
        start_index: usize,
        removed: Vec<ContentBlock>,
        inserted: Vec<ContentBlock>,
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
                // MUST break (not continue): older Paragraph deltas underneath an evicted
                // structural Snapshot would target stale block indices on undo!
                break;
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

static NEXT_DOC_SESSION_ID: AtomicU64 = AtomicU64::new(1);

pub struct TabCache {
    pub doc: Arc<Document>,
    pub layout: Arc<LayoutDocument>,
    pub wrap_cache: PaginationWrapCache,
    pub dirty: bool,
    pub doc_session_id: u64,
    pub edit_revision: u64,
    pub last_autosaved_revision: u64,
    pub undo_stack: Vec<HistoryEntry>,
    pub redo_stack: Vec<HistoryEntry>,
    pub last_para_undo_ms: u128,
    pub last_para_coalesceable: bool,
}

impl TabCache {
    fn new(
        doc: Arc<Document>,
        layout: Arc<LayoutDocument>,
        wrap_cache: PaginationWrapCache,
        dirty: bool,
    ) -> Self {
        let initial_rev = if dirty { 1 } else { 0 };
        Self {
            doc,
            layout,
            wrap_cache,
            dirty,
            doc_session_id: NEXT_DOC_SESSION_ID.fetch_add(1, Ordering::Relaxed),
            edit_revision: initial_rev,
            last_autosaved_revision: 0,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            last_para_undo_ms: 0,
            last_para_coalesceable: false,
        }
    }

    fn bump_edit_revision(&mut self) {
        self.edit_revision = self.edit_revision.wrapping_add(1);
        self.dirty = true;
    }

    fn record_undo(&mut self, entry: HistoryEntry) {
        push_bounded_history(&mut self.undo_stack, entry);
        self.redo_stack.clear();
        self.last_para_coalesceable = false;
    }

    fn record_splice_undo(
        &mut self,
        start_index: usize,
        removed: Vec<ContentBlock>,
        inserted: Vec<ContentBlock>,
        coalesce: bool,
    ) {
        let now = now_epoch_ms();
        if coalesce
            && self.last_para_coalesceable
            && removed.len() == 1
            && inserted.len() == 1
            && now.saturating_sub(self.last_para_undo_ms) <= 650
        {
            if let Some(HistoryEntry::SpliceBlocks {
                start_index: prev_start,
                removed: prev_rem,
                inserted: prev_ins,
            }) = self.undo_stack.last_mut()
            {
                if *prev_start == start_index && prev_rem.len() == 1 && prev_ins.len() == 1 {
                    *prev_ins = inserted;
                    self.last_para_undo_ms = now;
                    self.redo_stack.clear();
                    return;
                }
            }
        }
        self.last_para_undo_ms = now;
        push_bounded_history(
            &mut self.undo_stack,
            HistoryEntry::SpliceBlocks {
                start_index,
                removed,
                inserted,
            },
        );
        self.redo_stack.clear();
        self.last_para_coalesceable = coalesce;
    }

    fn record_paragraph_undo(
        &mut self,
        block_index: usize,
        before: Paragraph,
        after: Paragraph,
        coalesce: bool,
    ) {
        let now = now_epoch_ms();
        if coalesce
            && self.last_para_coalesceable
            && now.saturating_sub(self.last_para_undo_ms) <= 650
        {
            if let Some(HistoryEntry::Paragraph {
                block_index: prev_idx,
                after: prev_after,
                ..
            }) = self.undo_stack.last_mut()
            {
                if *prev_idx == block_index {
                    **prev_after = after;
                    self.last_para_undo_ms = now;
                    self.redo_stack.clear();
                    return;
                }
            }
        }
        self.last_para_undo_ms = now;
        push_bounded_history(
            &mut self.undo_stack,
            HistoryEntry::Paragraph {
                block_index,
                before: Box::new(before),
                after: Box::new(after),
            },
        );
        self.redo_stack.clear();
        self.last_para_coalesceable = coalesce;
    }
}

pub struct TabStore {
    pub active_tab_id: String,
    pub tabs: HashMap<String, TabCache>,
    pub closed_tabs: std::collections::HashSet<String>,
    pub tab_op_tokens: HashMap<String, u64>,
    pub tab_pagination_seqs: HashMap<String, u64>,
    pub tab_write_gens: HashMap<String, u64>,
}

impl Default for TabStore {
    fn default() -> Self {
        Self {
            active_tab_id: "default".to_string(),
            tabs: HashMap::new(),
            closed_tabs: std::collections::HashSet::new(),
            tab_op_tokens: HashMap::new(),
            tab_pagination_seqs: HashMap::new(),
            tab_write_gens: HashMap::new(),
        }
    }
}

type SpellWhitelistCacheEntry = (u64, Arc<HashSet<String>>);

pub struct AppRuntimeState {
    pub tab_store: Arc<Mutex<TabStore>>,
    pub settings: Mutex<Option<Arc<UserSettings>>>,
    pub spell_whitelist_cache: Mutex<Option<SpellWhitelistCacheEntry>>,
    pub dirty: Arc<AtomicBool>,
    pub allow_close: AtomicBool,
    pub pending_open_file: Mutex<Option<String>>,
}

impl Default for AppRuntimeState {
    fn default() -> Self {
        Self {
            tab_store: Arc::new(Mutex::new(TabStore::default())),
            settings: Mutex::new(None),
            spell_whitelist_cache: Mutex::new(None),
            dirty: Arc::new(AtomicBool::new(false)),
            allow_close: AtomicBool::new(false),
            pending_open_file: Mutex::new(None),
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
            if !trimmed.is_empty()
                && !trimmed.eq_ignore_ascii_case("C")
                && !trimmed.eq_ignore_ascii_case("POSIX")
            {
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
    } else if loc.starts_with("es") {
        "es".to_string()
    } else if loc.starts_with("fr") {
        "fr".to_string()
    } else if loc.starts_with("de") {
        "de".to_string()
    } else if loc.starts_with("pt") {
        "pt".to_string()
    } else {
        "en".to_string()
    }
}

fn default_spell_lang() -> String {
    let loc = detect_system_locale().to_ascii_lowercase();
    if loc.starts_with("it") {
        "it-IT".to_string()
    } else if loc.starts_with("es") {
        "es-ES".to_string()
    } else if loc.starts_with("fr") {
        "fr-FR".to_string()
    } else if loc.starts_with("de") {
        "de-DE".to_string()
    } else if loc.starts_with("pt-br") || loc.starts_with("pt_br") {
        "pt-BR".to_string()
    } else if loc.starts_with("pt") {
        "pt-PT".to_string()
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

fn default_template_id_value() -> String {
    "feature".to_string()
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
    #[serde(default = "default_template_id_value")]
    pub default_template_id: String,
    #[serde(default)]
    pub custom_presets: Vec<CustomFormatPreset>,
    #[serde(default = "default_true_bool")]
    pub show_navigator: bool,
    #[serde(default = "default_true_bool")]
    pub show_tag_highlights: bool,
    #[serde(default)]
    pub inspector_tab: Option<String>,
    #[serde(default = "default_true_bool")]
    pub default_embed_unicode_pdf: bool,
    #[serde(default)]
    pub default_batch_watermark_template: String,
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
            default_template_id: default_template_id_value(),
            custom_presets: Vec::new(),
            show_navigator: true,
            show_tag_highlights: true,
            inspector_tab: None,
            default_embed_unicode_pdf: true,
            default_batch_watermark_template: String::new(),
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
pub struct SpliceDeltaResult {
    pub layout_delta: LayoutDelta,
    pub smart_type: Option<SmartTypeLists>,
    pub can_undo: bool,
    pub can_redo: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind")]
pub enum UndoRedoPatch {
    SpliceBlocks {
        start_index: usize,
        remove_count: usize,
        insert_blocks: Vec<ContentBlock>,
        layout_delta: LayoutDelta,
        smart_type: Option<Box<SmartTypeLists>>,
    },
    Meta {
        meta: Box<MetaSnapshot>,
    },
    FullBundle {
        bundle: DocumentBundle,
    },
}

#[derive(Debug, Clone, Serialize)]
pub struct UndoRedoDeltaResult {
    pub patch: UndoRedoPatch,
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
            spellcheck::set_dictionaries_dir(app_data_dir().join("dictionaries"));
            return;
        }
    }
    if let Ok(dir) = app.path().app_data_dir() {
        let _ = RESOLVED_APP_DATA_DIR.set(dir);
    }
    spellcheck::set_dictionaries_dir(app_data_dir().join("dictionaries"));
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
fn validate_ipc_path_common(path: &Path, err_msg: &str) -> Result<(), String> {
    let raw = path.to_string_lossy();
    if raw.is_empty()
        || raw.contains('\0')
        || raw.starts_with(r"\\")
        || raw.starts_with("//")
        || path
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err(err_msg.to_string());
    }
    #[cfg(windows)]
    {
        for comp in path.components() {
            match comp {
                std::path::Component::Prefix(p) => {
                    if matches!(
                        p.kind(),
                        std::path::Prefix::UNC(..)
                            | std::path::Prefix::VerbatimUNC(..)
                            | std::path::Prefix::DeviceNS(..)
                    ) {
                        return Err("Network/device paths are not permitted.".to_string());
                    }
                }
                std::path::Component::Normal(seg) => {
                    // Block Windows Alternate Data Streams (e.g. `foo.exe:bar.txt`)
                    if seg.to_string_lossy().contains(':') {
                        return Err(err_msg.to_string());
                    }
                }
                _ => {}
            }
        }
    }
    Ok(())
}

fn validate_ipc_path_ext(path: &Path, allowed_exts: &[&str]) -> Result<(), String> {
    validate_ipc_path_common(path, "Invalid file path.")?;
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

fn validate_ipc_dir_path(raw: &str) -> Result<PathBuf, String> {
    let dir_raw = raw.trim();
    let dir_path = PathBuf::from(dir_raw);
    validate_ipc_path_common(&dir_path, "Invalid output directory path.")?;
    Ok(dir_path)
}

fn validate_generated_filename(filename: &str) -> Result<(), String> {
    if filename.is_empty() || filename.contains('\0') {
        return Err("Invalid generated output filename.".to_string());
    }
    let mut comps = Path::new(filename).components();
    match (comps.next(), comps.next()) {
        (Some(std::path::Component::Normal(seg)), None) => {
            #[cfg(windows)]
            if seg.to_string_lossy().contains(':') {
                return Err("Invalid generated output filename.".to_string());
            }
            let _ = seg;
            Ok(())
        }
        _ => Err("Invalid generated output filename.".to_string()),
    }
}

fn read_bytes_bounded(path: &str, allowed_exts: &[&str]) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let p = Path::new(path);
    validate_ipc_path_ext(p, allowed_exts)?;
    let sym_meta =
        fs::symlink_metadata(p).map_err(|e| format!("Failed to stat {}: {}", path, e))?;
    if sym_meta.file_type().is_symlink() {
        return Err(format!("Symbolic links are not permitted: {}", path));
    }
    let file = fs::File::open(p).map_err(|e| format!("Failed to open {}: {}", path, e))?;
    let meta = file
        .metadata()
        .map_err(|e| format!("Failed to stat {}: {}", path, e))?;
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
    let mut bytes = Vec::with_capacity((meta.len() as usize).min(16 * 1024 * 1024));
    let mut limited = file.take(MAX_INPUT_FILE_BYTES + 1);
    limited
        .read_to_end(&mut bytes)
        .map_err(|e| format!("Failed to read {}: {}", path, e))?;
    if bytes.len() as u64 > MAX_INPUT_FILE_BYTES {
        return Err(format!(
            "File {} exceeds maximum allowed size ({} MB).",
            path,
            MAX_INPUT_FILE_BYTES / (1024 * 1024)
        ));
    }
    Ok(bytes)
}

fn read_text_bounded(path: &str, allowed_exts: &[&str]) -> Result<String, String> {
    let bytes = read_bytes_bounded(path, allowed_exts)?;
    String::from_utf8(bytes).map_err(|e| format!("Invalid UTF-8 in {}: {}", path, e))
}

/// Crash-safe, symlink-safe atomic write: creates a brand-new temporary sibling file with
/// `OpenOptions::create_new(true)` (never following pre-existing symlinks), optionally fsyncs,
/// then atomically replaces the destination via `fs::rename`.
fn write_bytes_atomic_opts(path: &Path, bytes: &[u8], fsync: bool) -> Result<(), String> {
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
    let raw_name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".to_string());
    // Cap temp filename stem to 48 safe ASCII chars so long target names never hit ENAMETOOLONG
    let safe_stem = sanitize_filename(&raw_name);

    let mut tmp_path = PathBuf::new();
    let mut created_file: Option<fs::File> = None;
    for attempt in 0u32..32 {
        let candidate =
            path.with_file_name(format!(".{}.{}.{}.{}.tmp", safe_stem, pid, stamp, attempt));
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
    if fsync {
        let _ = file.sync_all();
    }
    drop(file);

    fs::rename(&tmp_path, path).map_err(|e| {
        let _ = fs::remove_file(&tmp_path);
        format!("Failed to commit atomic save to {}: {}", path.display(), e)
    })
}

fn write_bytes_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    write_bytes_atomic_opts(path, bytes, true)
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
        .tab_store
        .lock()
        .map(|g| g.active_tab_id.clone())
        .unwrap_or_else(|_| "default".to_string())
}

fn set_global_dirty(state: &State<'_, AppRuntimeState>, any_dirty: bool) {
    state.dirty.store(any_dirty, Ordering::SeqCst);
}

fn claim_tab_op_token_in_store(store: &mut TabStore, key: &str, op_token: Option<u64>) {
    if let Some(tok) = op_token {
        let entry = store.tab_op_tokens.entry(key.to_string()).or_insert(0);
        if tok > *entry {
            *entry = tok;
        }
    }
}

fn claim_tab_op_token(state: &State<'_, AppRuntimeState>, key: &str, op_token: Option<u64>) {
    if op_token.is_some() {
        if let Ok(mut store) = state.tab_store.lock() {
            claim_tab_op_token_in_store(&mut store, key, op_token);
        }
    }
}

fn is_tab_op_token_stale(store: &TabStore, key: &str, op_token: Option<u64>) -> bool {
    op_token.is_some_and(|tok| {
        store
            .tab_op_tokens
            .get(key)
            .is_some_and(|&latest| tok < latest)
    })
}

fn bump_tab_write_gen(store: &mut TabStore, key: &str) -> u64 {
    let entry = store.tab_write_gens.entry(key.to_string()).or_insert(0);
    *entry = entry.wrapping_add(1);
    *entry
}

fn claim_tab_pagination_seq(store: &mut TabStore, key: &str, op_seq: Option<u64>) {
    if let Some(seq) = op_seq {
        let entry = store
            .tab_pagination_seqs
            .entry(key.to_string())
            .or_insert(0);
        if seq > *entry {
            *entry = seq;
        }
    }
}

fn is_tab_pagination_seq_stale(store: &TabStore, key: &str, op_seq: Option<u64>) -> bool {
    op_seq.is_some_and(|seq| {
        store
            .tab_pagination_seqs
            .get(key)
            .is_some_and(|&latest| seq < latest)
    })
}

fn cache_doc_and_layout_for_key(
    state: &State<'_, AppRuntimeState>,
    key: String,
    doc: Arc<Document>,
    layout: Arc<LayoutDocument>,
    wrap_cache: PaginationWrapCache,
    dirty: bool,
    op_token: Option<u64>,
) {
    if let Ok(mut store) = state.tab_store.lock() {
        if !store.closed_tabs.contains(&key) && !is_tab_op_token_stale(&store, &key, op_token) {
            claim_tab_op_token_in_store(&mut store, &key, op_token);
            bump_tab_write_gen(&mut store, &key);
            store
                .tabs
                .insert(key, TabCache::new(doc, layout, wrap_cache, dirty));
        }
        let any_dirty = store.tabs.values().any(|t| t.dirty);
        set_global_dirty(state, any_dirty);
    } else {
        set_global_dirty(state, dirty);
    }
}

fn resolve_doc_arc_with_key(
    doc: Option<Document>,
    state: &State<'_, AppRuntimeState>,
) -> Result<(String, Arc<Document>), String> {
    let store = state.tab_store.lock().map_err(|e| e.to_string())?;
    let key = store.active_tab_id.clone();
    if let Some(d) = doc {
        return Ok((key, Arc::new(d)));
    }
    let arc = store
        .tabs
        .get(&key)
        .map(|t| Arc::clone(&t.doc))
        .ok_or_else(|| "No active document cached in Rust state".to_string())?;
    Ok((key, arc))
}

fn resolve_doc_arc(
    doc: Option<Document>,
    state: &State<'_, AppRuntimeState>,
) -> Result<Arc<Document>, String> {
    resolve_doc_arc_with_key(doc, state).map(|(_, d)| d)
}

fn resolve_doc_and_layout_arcs(
    doc: Option<Document>,
    state: &State<'_, AppRuntimeState>,
) -> Result<(Arc<Document>, Option<Arc<LayoutDocument>>), String> {
    if let Some(d) = doc {
        return Ok((Arc::new(d), None));
    }
    let store = state.tab_store.lock().map_err(|e| e.to_string())?;
    let key = &store.active_tab_id;
    store
        .tabs
        .get(key)
        .map(|t| (Arc::clone(&t.doc), Some(Arc::clone(&t.layout))))
        .ok_or_else(|| "No active document cached in Rust state".to_string())
}

fn read_small_text_capped(path: &Path, max_bytes: u64) -> Option<String> {
    use std::io::Read;
    let file = fs::File::open(path).ok()?;
    let mut bytes = Vec::new();
    file.take(max_bytes + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 > max_bytes {
        return None;
    }
    String::from_utf8(bytes).ok()
}

fn read_settings_from_disk() -> UserSettings {
    let path = settings_json_path();
    let Some(raw) = read_small_text_capped(&path, 4 * 1024 * 1024) else {
        return UserSettings::default();
    };
    serde_json::from_str::<UserSettings>(&raw).unwrap_or_default()
}

fn get_cached_settings(state: &State<'_, AppRuntimeState>) -> Arc<UserSettings> {
    if let Ok(mut guard) = state.settings.lock() {
        if let Some(s) = guard.as_ref() {
            return Arc::clone(s);
        }
        let loaded = Arc::new(read_settings_from_disk());
        *guard = Some(Arc::clone(&loaded));
        return loaded;
    }
    Arc::new(read_settings_from_disk())
}

/// Async atomic read-modify-write for `UserSettings`: updates in-memory cache immediately
/// under `state.settings.lock()`, then offloads `write_bytes_atomic` (`fsync`) onto a blocking
/// thread serialized by `SETTINGS_IO_LOCK` so the UI thread never stalls on disk flushes!
async fn mutate_settings_async<F>(
    state: &State<'_, AppRuntimeState>,
    f: F,
) -> Result<Arc<UserSettings>, String>
where
    F: FnOnce(&mut UserSettings) -> Result<(), String>,
{
    static SETTINGS_IO_LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    let (arc, json) = {
        let mut guard = state.settings.lock().map_err(|e| e.to_string())?;
        let mut next = guard
            .as_ref()
            .map(|s| (**s).clone())
            .unwrap_or_else(read_settings_from_disk);
        f(&mut next)?;
        let json = serde_json::to_string_pretty(&next).map_err(|e| e.to_string())?;
        let arc = Arc::new(next);
        *guard = Some(Arc::clone(&arc));
        (arc, json)
    };
    tauri::async_runtime::spawn_blocking(move || {
        let _io_guard = SETTINGS_IO_LOCK
            .get_or_init(|| Mutex::new(()))
            .lock()
            .map_err(|e| e.to_string())?;
        write_bytes_atomic(&settings_json_path(), json.as_bytes())
    })
    .await
    .map_err(|e| format!("Settings save task failed: {}", e))??;
    Ok(arc)
}

fn paginate_fresh_bundle(
    doc: Document,
) -> (Arc<Document>, Arc<LayoutDocument>, PaginationWrapCache) {
    let mut wc = PaginationWrapCache::new();
    let layout = paginate_with_cache(&doc, &mut wc);
    (Arc::new(doc), Arc::new(layout), wc)
}

fn build_doc_for_template_id(template_id: &str, settings: &UserSettings) -> Document {
    if let Some(custom) = settings.custom_presets.iter().find(|p| p.id == template_id) {
        Document::new_from_custom_preset(custom)
    } else {
        Document::new_from_template(template_id)
    }
}

#[tauri::command]
fn new_document(
    tab_id: Option<String>,
    op_token: Option<u64>,
    state: State<'_, AppRuntimeState>,
) -> DocumentBundle {
    let target_key = tab_id.unwrap_or_else(|| active_tab_key(&state));
    claim_tab_op_token(&state, &target_key, op_token);
    let settings = get_cached_settings(&state);
    let mut doc = build_doc_for_template_id(&settings.default_template_id, &settings);
    doc.refresh_smart_type();
    let (doc_arc, layout_arc, wc) = paginate_fresh_bundle(doc);
    cache_doc_and_layout_for_key(
        &state,
        target_key,
        Arc::clone(&doc_arc),
        Arc::clone(&layout_arc),
        wc,
        false,
        op_token,
    );
    DocumentBundle {
        document: doc_arc,
        layout: layout_arc,
    }
}

#[tauri::command]
async fn paginate_document(
    mut doc: Document,
    record_undo: Option<bool>,
    op_seq: Option<u64>,
    state: State<'_, AppRuntimeState>,
) -> Result<DocumentBundle, String> {
    let tab_store = Arc::clone(&state.tab_store);
    let dirty_flag = Arc::clone(&state.dirty);
    let (key, claimed_gen) = {
        let mut store = state.tab_store.lock().map_err(|e| e.to_string())?;
        let key = store.active_tab_id.clone();
        if store.closed_tabs.contains(&key) || is_tab_pagination_seq_stale(&store, &key, op_seq) {
            return Err("Stale pagination request".to_string());
        }
        claim_tab_pagination_seq(&mut store, &key, op_seq);
        let gen = bump_tab_write_gen(&mut store, &key);
        (key, gen)
    };
    let record_undo_flag = record_undo.unwrap_or(true);
    let bundle = tauri::async_runtime::spawn_blocking(move || {
        doc.refresh_smart_type();
        let mut store = tab_store.lock().map_err(|e| e.to_string())?;
        if store.closed_tabs.contains(&key)
            || is_tab_pagination_seq_stale(&store, &key, op_seq)
            || store.tab_write_gens.get(&key).copied() != Some(claimed_gen)
        {
            return Err("Stale pagination request".to_string());
        }
        let (doc_arc, layout_arc) = if let Some(tab) = store.tabs.get_mut(&key) {
            if record_undo_flag {
                let prev_arc = Arc::clone(&tab.doc);
                tab.record_undo(HistoryEntry::Snapshot { doc: prev_arc });
            } else {
                tab.redo_stack.clear();
                tab.last_para_coalesceable = false;
            }
            let layout_arc = Arc::new(paginate_with_cache(&doc, &mut tab.wrap_cache));
            let doc_arc = Arc::new(doc);
            tab.doc = Arc::clone(&doc_arc);
            tab.layout = Arc::clone(&layout_arc);
            tab.bump_edit_revision();
            (doc_arc, layout_arc)
        } else {
            let mut wc = PaginationWrapCache::new();
            let layout_arc = Arc::new(paginate_with_cache(&doc, &mut wc));
            let doc_arc = Arc::new(doc);
            store.tabs.insert(
                key,
                TabCache::new(Arc::clone(&doc_arc), Arc::clone(&layout_arc), wc, true),
            );
            (doc_arc, layout_arc)
        };
        let any_dirty = store.tabs.values().any(|t| t.dirty);
        dirty_flag.store(any_dirty, Ordering::SeqCst);
        Ok::<_, String>(DocumentBundle {
            document: doc_arc,
            layout: layout_arc,
        })
    })
    .await
    .map_err(|e| format!("Pagination task failed: {}", e))??;

    Ok(bundle)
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
    let mut store = state.tab_store.lock().map_err(|e| e.to_string())?;
    let key = store.active_tab_id.clone();
    let tab = store
        .tabs
        .get_mut(&key)
        .ok_or_else(|| "No active document cached in Rust state".to_string())?;
    let is_coalesced = coalesce.unwrap_or(true);
    let element_type_changed = element_type.is_some();
    let (before_para, after_para) = {
        let doc = Arc::make_mut(&mut tab.doc);
        let (before, after, needs_st) = {
            let blk = doc
                .blocks
                .get_mut(block_index)
                .ok_or_else(|| format!("Block index {} out of range", block_index))?;
            match blk {
                ContentBlock::Paragraph(p) => {
                    let before = p.clone();
                    let old_affects_st = matches!(
                        p.element_type,
                        ElementType::Character | ElementType::SceneHeading
                    );
                    p.runs = runs;
                    if let Some(et) = element_type {
                        p.element_type = et;
                    }
                    let new_affects_st = matches!(
                        p.element_type,
                        ElementType::Character | ElementType::SceneHeading
                    );
                    p.revision_id = revision_id;
                    if !p.alternates.is_empty() && p.active_alternate < p.alternates.len() {
                        p.alternates[p.active_alternate] = p.plain_text();
                    }
                    // Skip full-document refresh_smart_type during live coalesced typing so we neither
                    // scan 3,000 blocks per keystroke nor pollute SmartType / thrash spell_whitelist_cache
                    // with partial prefixes ("J", "JO", "JOH").
                    let should_refresh_st = (old_affects_st || new_affects_st)
                        && (!is_coalesced || element_type_changed);
                    (before, p.clone(), should_refresh_st)
                }
                ContentBlock::DualDialogue(_) => {
                    return Err("Delta update targets DualDialogue block".to_string());
                }
            }
        };
        if needs_st {
            doc.refresh_smart_type();
        }
        (before, after)
    };
    tab.record_paragraph_undo(block_index, before_para, after_para, is_coalesced);
    let prev_layout = Arc::clone(&tab.layout);
    let next_layout = Arc::new(paginate_with_cache_dirty(
        &tab.doc,
        &mut tab.wrap_cache,
        Some(block_index),
    ));
    tab.layout = Arc::clone(&next_layout);
    tab.bump_edit_revision();
    bump_tab_write_gen(&mut store, &key);
    drop(store);
    set_global_dirty(&state, true);
    let delta = diff_layout(Some(prev_layout.as_ref()), next_layout.as_ref());
    Ok(delta)
}

fn block_affects_smart_type(blk: &ContentBlock) -> bool {
    match blk {
        ContentBlock::Paragraph(p) => matches!(
            p.element_type,
            ElementType::Character | ElementType::SceneHeading
        ),
        ContentBlock::DualDialogue(_) => true,
    }
}

/// Compact structural delta command for Insert / Split / Merge / Delete / PageBreak /
/// DualDialogue / Notes: sends only the spliced blocks (~200 bytes) instead of a 2 MB full
/// DocumentBundle, records a lightweight `HistoryEntry::SpliceBlocks` (preserving 200 undo levels),
/// and returns only the 1–2 changed pages via `LayoutDelta`.
#[tauri::command]
fn splice_blocks_delta_cmd(
    start_index: usize,
    remove_count: usize,
    insert_blocks: Vec<ContentBlock>,
    coalesce: Option<bool>,
    state: State<'_, AppRuntimeState>,
) -> Result<SpliceDeltaResult, String> {
    let mut store = state.tab_store.lock().map_err(|e| e.to_string())?;
    let key = store.active_tab_id.clone();
    let tab = store
        .tabs
        .get_mut(&key)
        .ok_or_else(|| "No active document cached in Rust state".to_string())?;

    let (removed, smart_type_opt) = {
        let doc = Arc::make_mut(&mut tab.doc);
        let len = doc.blocks.len();
        if start_index > len {
            return Err(format!(
                "Splice start_index {} out of range ({})",
                start_index, len
            ));
        }
        let end = start_index.saturating_add(remove_count).min(len);
        if end == len && start_index == 0 && insert_blocks.is_empty() {
            return Err("Cannot delete every block in the document".to_string());
        }
        let removed: Vec<ContentBlock> = doc
            .blocks
            .splice(start_index..end, insert_blocks.clone())
            .collect();
        let is_coalesced_splice = coalesce.unwrap_or(false);
        let needs_smart_type = !is_coalesced_splice
            && (removed.iter().any(block_affects_smart_type)
                || insert_blocks.iter().any(block_affects_smart_type));
        let st = if needs_smart_type {
            doc.refresh_smart_type();
            Some(doc.smart_type.clone())
        } else {
            None
        };
        (removed, st)
    };

    let single_block_replaced = remove_count == 1 && insert_blocks.len() == 1;
    tab.record_splice_undo(
        start_index,
        removed,
        insert_blocks,
        coalesce.unwrap_or(false),
    );
    let prev_layout = Arc::clone(&tab.layout);
    let next_layout = Arc::new(if single_block_replaced {
        paginate_with_cache_dirty(&tab.doc, &mut tab.wrap_cache, Some(start_index))
    } else {
        paginate_with_cache(&tab.doc, &mut tab.wrap_cache)
    });
    tab.layout = Arc::clone(&next_layout);
    tab.bump_edit_revision();
    let can_undo = !tab.undo_stack.is_empty();
    let can_redo = !tab.redo_stack.is_empty();
    bump_tab_write_gen(&mut store, &key);
    drop(store);
    set_global_dirty(&state, true);

    let layout_delta = diff_layout(Some(prev_layout.as_ref()), next_layout.as_ref());
    Ok(SpliceDeltaResult {
        layout_delta,
        smart_type: smart_type_opt,
        can_undo,
        can_redo,
    })
}

#[tauri::command]
fn new_document_from_template(
    template_id: String,
    tab_id: Option<String>,
    op_token: Option<u64>,
    state: State<'_, AppRuntimeState>,
) -> Result<DocumentBundle, String> {
    let target_key = tab_id.unwrap_or_else(|| active_tab_key(&state));
    let settings = get_cached_settings(&state);
    let mut doc = build_doc_for_template_id(&template_id, &settings);
    doc.refresh_smart_type();
    let (doc_arc, layout_arc, wc) = paginate_fresh_bundle(doc);
    let committed = {
        let mut store = state.tab_store.lock().map_err(|e| e.to_string())?;
        if store.closed_tabs.contains(&target_key)
            || is_tab_op_token_stale(&store, &target_key, op_token)
        {
            false
        } else {
            claim_tab_op_token_in_store(&mut store, &target_key, op_token);
            store.tabs.insert(
                target_key,
                TabCache::new(Arc::clone(&doc_arc), Arc::clone(&layout_arc), wc, false),
            );
            let any_dirty = store.tabs.values().any(|t| t.dirty);
            drop(store);
            set_global_dirty(&state, any_dirty);
            true
        }
    };
    if !committed {
        return Err("Stale or closed tab template operation".to_string());
    }
    Ok(DocumentBundle {
        document: doc_arc,
        layout: layout_arc,
    })
}

/// Applies a formatting template (built-in or user-saved `CustomFormatPreset`) IN-PLACE to the
/// active screenplay without losing any text, notes, or beats, and immediately repaginates.
#[tauri::command]
fn apply_format_template_cmd(
    doc: Option<Document>,
    template_id: String,
    tab_id: Option<String>,
    op_token: Option<u64>,
    state: State<'_, AppRuntimeState>,
) -> Result<DocumentBundle, String> {
    let custom_opt = {
        let settings = get_cached_settings(&state);
        settings
            .custom_presets
            .iter()
            .find(|p| p.id == template_id)
            .cloned()
    };
    let (bundle, _) = mutate_tab_doc_with_token(doc, tab_id, op_token, &state, |d| {
        if let Some(custom) = &custom_opt {
            d.apply_custom_preset(custom);
        } else {
            d.apply_format_template(&template_id);
        }
    })?;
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
    let mut store = state.tab_store.lock().map_err(|e| e.to_string())?;
    let key = store.active_tab_id.clone();
    if let Some(tab) = store.tabs.get_mut(&key) {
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
        tab.bump_edit_revision();
    }
    let any_dirty = store.tabs.values().any(|t| t.dirty);
    drop(store);
    set_global_dirty(&state, any_dirty);
    Ok(())
}

#[tauri::command]
fn set_scene_color_cmd(
    block_index: usize,
    color: Option<String>,
    state: State<'_, AppRuntimeState>,
) -> Result<(), String> {
    let mut store = state.tab_store.lock().map_err(|e| e.to_string())?;
    let key = store.active_tab_id.clone();
    if let Some(tab) = store.tabs.get_mut(&key) {
        let change = {
            let doc = Arc::make_mut(&mut tab.doc);
            if let Some(ContentBlock::Paragraph(p)) = doc.blocks.get_mut(block_index) {
                let before = p.clone();
                let sp = p
                    .scene_properties
                    .get_or_insert_with(screenplay_core::model::SceneProperties::default);
                sp.color = color;
                Some((before, p.clone()))
            } else {
                None
            }
        };
        if let Some((before, after)) = change {
            tab.record_paragraph_undo(block_index, before, after, false);
            tab.bump_edit_revision();
        }
    }
    let any_dirty = store.tabs.values().any(|t| t.dirty);
    drop(store);
    set_global_dirty(&state, any_dirty);
    Ok(())
}

#[tauri::command]
fn set_paragraph_alternates_cmd(
    block_index: usize,
    alternates: Vec<String>,
    active_alternate: usize,
    state: State<'_, AppRuntimeState>,
) -> Result<(), String> {
    let mut store = state.tab_store.lock().map_err(|e| e.to_string())?;
    let key = store.active_tab_id.clone();
    if let Some(tab) = store.tabs.get_mut(&key) {
        let change = {
            let doc = Arc::make_mut(&mut tab.doc);
            if let Some(ContentBlock::Paragraph(p)) = doc.blocks.get_mut(block_index) {
                let before = p.clone();
                p.alternates = alternates;
                p.active_alternate = active_alternate;
                Some((before, p.clone()))
            } else {
                None
            }
        };
        if let Some((before, after)) = change {
            tab.record_paragraph_undo(block_index, before, after, false);
            tab.bump_edit_revision();
        }
    }
    let any_dirty = store.tabs.values().any(|t| t.dirty);
    drop(store);
    set_global_dirty(&state, any_dirty);
    Ok(())
}

/// Associates the active Rust tab slot with the frontend's tab UUID so subsequent
/// `Ctrl+Tab` switches operate in O(1) with zero JSON document payload!
#[tauri::command]
fn register_active_tab_id_cmd(tab_id: String, state: State<'_, AppRuntimeState>) {
    if let Ok(mut store) = state.tab_store.lock() {
        store.closed_tabs.remove(&tab_id);
        if store.active_tab_id == tab_id {
            return;
        }
        if store.active_tab_id == "default" {
            if let Some(entry) = store.tabs.remove("default") {
                store.tabs.entry(tab_id.clone()).or_insert(entry);
            }
        }
        store.active_tab_id = tab_id;
    }
}

fn switch_cached_tab_inner(
    tab_id: String,
    any_dirty: bool,
    state: &State<'_, AppRuntimeState>,
) -> Option<HistoryState> {
    set_global_dirty(state, any_dirty);
    if let Ok(mut store) = state.tab_store.lock() {
        if store.tabs.contains_key(&tab_id) {
            let prev_id = store.active_tab_id.clone();
            if prev_id != tab_id && store.tabs.len() > 2 {
                if let Some(prev_tab) = store.tabs.get_mut(&prev_id) {
                    prev_tab.wrap_cache = PaginationWrapCache::new();
                    // Trim heavy Snapshot entries on inactive background tabs (cap at 10) to keep multi-tab RAM lean
                    const BG_SNAPSHOT_CAP: usize = 10;
                    for stack in [&mut prev_tab.undo_stack, &mut prev_tab.redo_stack] {
                        let snap_count = stack
                            .iter()
                            .filter(|e| matches!(e, HistoryEntry::Snapshot { .. }))
                            .count();
                        if snap_count > BG_SNAPSHOT_CAP {
                            let mut to_drop = snap_count - BG_SNAPSHOT_CAP;
                            let mut first_kept = 0usize;
                            for (idx, e) in stack.iter().enumerate() {
                                if matches!(e, HistoryEntry::Snapshot { .. }) {
                                    if to_drop == 0 {
                                        first_kept = idx;
                                        break;
                                    }
                                    to_drop -= 1;
                                }
                            }
                            if first_kept > 0 {
                                stack.drain(0..first_kept);
                            }
                        }
                    }
                }
            }
            store.active_tab_id = tab_id.clone();
            if let Some(tab) = store.tabs.get(&tab_id) {
                return Some(HistoryState {
                    can_undo: !tab.undo_stack.is_empty(),
                    can_redo: !tab.redo_stack.is_empty(),
                });
            }
        }
    }
    None
}

/// Zero-payload O(1) tab switch in Rust RAM cache returning the target tab's `HistoryState`.
/// Returns `None` if the frontend should hydrate the tab via `restore_cached_doc_cmd`.
#[tauri::command]
fn switch_cached_tab_with_history_cmd(
    tab_id: String,
    any_dirty: bool,
    state: State<'_, AppRuntimeState>,
) -> Option<HistoryState> {
    switch_cached_tab_inner(tab_id, any_dirty, &state)
}

/// Drops a closed tab's cached document, layout, and wrap cache from Rust RAM.
#[tauri::command]
fn close_cached_tab_cmd(tab_id: String, state: State<'_, AppRuntimeState>) {
    if let Ok(mut store) = state.tab_store.lock() {
        store.tabs.remove(&tab_id);
        store.tab_op_tokens.remove(&tab_id);
        store.tab_pagination_seqs.remove(&tab_id);
        store.tab_write_gens.remove(&tab_id);
        if tab_id != "default" {
            store.closed_tabs.insert(tab_id.clone());
        }
        if store.active_tab_id == tab_id {
            store.active_tab_id = store
                .tabs
                .keys()
                .next()
                .cloned()
                .unwrap_or_else(|| "default".to_string());
        }
        let any_dirty = store.tabs.values().any(|t| t.dirty);
        set_global_dirty(&state, any_dirty);
    } else {
        set_global_dirty(&state, false);
    }
}

#[tauri::command]
fn restore_cached_doc_cmd(
    doc: Document,
    layout: LayoutDocument,
    any_dirty: bool,
    tab_id: Option<String>,
    tab_dirty: Option<bool>,
    state: State<'_, AppRuntimeState>,
) {
    let per_tab_dirty = tab_dirty.unwrap_or(any_dirty);
    if let Ok(mut store) = state.tab_store.lock() {
        if let Some(tid) = tab_id {
            store.active_tab_id = tid;
        }
        let key = store.active_tab_id.clone();
        store.closed_tabs.remove(&key);
        bump_tab_write_gen(&mut store, &key);
        store.tabs.insert(
            key,
            TabCache::new(
                Arc::new(doc),
                Arc::new(layout),
                PaginationWrapCache::new(),
                per_tab_dirty,
            ),
        );
    }
    set_global_dirty(&state, any_dirty);
}

#[tauri::command]
fn set_dirty_state(dirty: bool, state: State<'_, AppRuntimeState>) {
    if dirty {
        if let Ok(mut store) = state.tab_store.lock() {
            let key = store.active_tab_id.clone();
            if let Some(tab) = store.tabs.get_mut(&key) {
                tab.dirty = true;
            }
        }
    }
    set_global_dirty(&state, dirty);
}

#[tauri::command]
fn confirm_close_window(app: tauri::AppHandle, state: State<'_, AppRuntimeState>) {
    state.allow_close.store(true, Ordering::SeqCst);
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.close();
    }
}

fn is_supported_startup_script_path(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    (lower.ends_with(".fdx")
        || lower.ends_with(".fdr")
        || lower.ends_with(".fdt")
        || lower.ends_with(".fadein")
        || lower.ends_with(".osf")
        || lower.ends_with(".highland")
        || lower.ends_with(".fountain")
        || lower.ends_with(".pdf")
        || lower.ends_with(".docx")
        || lower.ends_with(".rtf"))
        && PathBuf::from(path).exists()
}

#[tauri::command]
fn get_startup_file(state: State<'_, AppRuntimeState>) -> Option<String> {
    if let Ok(mut pending) = state.pending_open_file.lock() {
        if let Some(p) = pending.take() {
            if is_supported_startup_script_path(&p) {
                return Some(p);
            }
        }
    }
    std::env::args()
        .skip(1)
        .find(|arg| is_supported_startup_script_path(arg))
}

#[tauri::command]
async fn import_docx_file(
    path: String,
    tab_id: Option<String>,
    op_token: Option<u64>,
    state: State<'_, AppRuntimeState>,
) -> Result<DocumentBundle, String> {
    let target_key = tab_id.unwrap_or_else(|| active_tab_key(&state));
    claim_tab_op_token(&state, &target_key, op_token);
    let path_for_recent = path.clone();
    let (doc_arc, layout_arc, wc) = tauri::async_runtime::spawn_blocking(move || {
        let bytes = read_bytes_bounded(&path, &["docx"])?;
        let doc = import_docx(&bytes)?;
        let bundle = paginate_fresh_bundle(doc);
        let _ = remember_recent_file(path_for_recent);
        Ok::<_, String>(bundle)
    })
    .await
    .map_err(|e| format!("DOCX import task failed: {}", e))??;

    cache_doc_and_layout_for_key(
        &state,
        target_key,
        Arc::clone(&doc_arc),
        Arc::clone(&layout_arc),
        wc,
        true,
        op_token,
    );
    Ok(DocumentBundle {
        document: doc_arc,
        layout: layout_arc,
    })
}

#[tauri::command]
async fn import_rtf_file(
    path: String,
    tab_id: Option<String>,
    op_token: Option<u64>,
    state: State<'_, AppRuntimeState>,
) -> Result<DocumentBundle, String> {
    let target_key = tab_id.unwrap_or_else(|| active_tab_key(&state));
    claim_tab_op_token(&state, &target_key, op_token);
    let path_for_recent = path.clone();
    let (doc_arc, layout_arc, wc) = tauri::async_runtime::spawn_blocking(move || {
        let bytes = read_bytes_bounded(&path, &["rtf"])?;
        let doc = import_rtf(&bytes)?;
        let bundle = paginate_fresh_bundle(doc);
        let _ = remember_recent_file(path_for_recent);
        Ok::<_, String>(bundle)
    })
    .await
    .map_err(|e| format!("RTF import task failed: {}", e))??;

    cache_doc_and_layout_for_key(
        &state,
        target_key,
        Arc::clone(&doc_arc),
        Arc::clone(&layout_arc),
        wc,
        true,
        op_token,
    );
    Ok(DocumentBundle {
        document: doc_arc,
        layout: layout_arc,
    })
}

#[tauri::command]
async fn import_fdr_file(
    path: String,
    tab_id: Option<String>,
    op_token: Option<u64>,
    state: State<'_, AppRuntimeState>,
) -> Result<DocumentBundle, String> {
    let target_key = tab_id.unwrap_or_else(|| active_tab_key(&state));
    claim_tab_op_token(&state, &target_key, op_token);
    let path_for_recent = path.clone();
    let (doc_arc, layout_arc, wc) = tauri::async_runtime::spawn_blocking(move || {
        let bytes = read_bytes_bounded(&path, &["fdr", "fdt"])?;
        let doc = import_fdr(&bytes)?;
        let bundle = paginate_fresh_bundle(doc);
        let _ = remember_recent_file(path_for_recent);
        Ok::<_, String>(bundle)
    })
    .await
    .map_err(|e| format!("FDR import task failed: {}", e))??;

    cache_doc_and_layout_for_key(
        &state,
        target_key,
        Arc::clone(&doc_arc),
        Arc::clone(&layout_arc),
        wc,
        true,
        op_token,
    );
    Ok(DocumentBundle {
        document: doc_arc,
        layout: layout_arc,
    })
}

#[tauri::command]
async fn import_fadein_file(
    path: String,
    tab_id: Option<String>,
    op_token: Option<u64>,
    state: State<'_, AppRuntimeState>,
) -> Result<DocumentBundle, String> {
    let target_key = tab_id.unwrap_or_else(|| active_tab_key(&state));
    claim_tab_op_token(&state, &target_key, op_token);
    let path_for_recent = path.clone();
    let (doc_arc, layout_arc, wc) = tauri::async_runtime::spawn_blocking(move || {
        let bytes = read_bytes_bounded(&path, &["fadein", "osf"])?;
        let doc = import_fadein(&bytes)?;
        let bundle = paginate_fresh_bundle(doc);
        let _ = remember_recent_file(path_for_recent);
        Ok::<_, String>(bundle)
    })
    .await
    .map_err(|e| format!("Fade In import task failed: {}", e))??;

    cache_doc_and_layout_for_key(
        &state,
        target_key,
        Arc::clone(&doc_arc),
        Arc::clone(&layout_arc),
        wc,
        true,
        op_token,
    );
    Ok(DocumentBundle {
        document: doc_arc,
        layout: layout_arc,
    })
}

#[tauri::command]
async fn import_highland_file(
    path: String,
    tab_id: Option<String>,
    op_token: Option<u64>,
    state: State<'_, AppRuntimeState>,
) -> Result<DocumentBundle, String> {
    let target_key = tab_id.unwrap_or_else(|| active_tab_key(&state));
    claim_tab_op_token(&state, &target_key, op_token);
    let path_for_recent = path.clone();
    let (doc_arc, layout_arc, wc) = tauri::async_runtime::spawn_blocking(move || {
        let bytes = read_bytes_bounded(&path, &["highland"])?;
        let doc = import_highland(&bytes)?;
        let bundle = paginate_fresh_bundle(doc);
        let _ = remember_recent_file(path_for_recent);
        Ok::<_, String>(bundle)
    })
    .await
    .map_err(|e| format!("Highland import task failed: {}", e))??;

    cache_doc_and_layout_for_key(
        &state,
        target_key,
        Arc::clone(&doc_arc),
        Arc::clone(&layout_arc),
        wc,
        true,
        op_token,
    );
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
    tab_id: Option<String>,
    op_token: Option<u64>,
    state: State<'_, AppRuntimeState>,
) -> Result<DocumentBundle, String> {
    let target_key = tab_id.unwrap_or_else(|| active_tab_key(&state));
    claim_tab_op_token(&state, &target_key, op_token);
    let path_for_recent = path.clone();
    let (doc_arc, layout_arc, wc) = tauri::async_runtime::spawn_blocking(move || {
        let bytes = read_bytes_bounded(&path, &["pdf"])?;
        let doc = import_pdf(&bytes)?;
        let bundle = paginate_fresh_bundle(doc);
        let _ = remember_recent_file(path_for_recent);
        Ok::<_, String>(bundle)
    })
    .await
    .map_err(|e| format!("PDF import task failed: {}", e))??;

    cache_doc_and_layout_for_key(
        &state,
        target_key,
        Arc::clone(&doc_arc),
        Arc::clone(&layout_arc),
        wc,
        true,
        op_token,
    );
    Ok(DocumentBundle {
        document: doc_arc,
        layout: layout_arc,
    })
}

#[tauri::command]
async fn open_fdx(
    path: String,
    tab_id: Option<String>,
    op_token: Option<u64>,
    state: State<'_, AppRuntimeState>,
) -> Result<DocumentBundle, String> {
    let target_key = tab_id.unwrap_or_else(|| active_tab_key(&state));
    claim_tab_op_token(&state, &target_key, op_token);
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

    cache_doc_and_layout_for_key(
        &state,
        target_key,
        Arc::clone(&doc_arc),
        Arc::clone(&layout_arc),
        wc,
        false,
        op_token,
    );
    Ok(DocumentBundle {
        document: doc_arc,
        layout: layout_arc,
    })
}

#[tauri::command]
async fn save_fdx(
    path: String,
    doc: Option<Document>,
    tab_id: Option<String>,
    state: State<'_, AppRuntimeState>,
) -> Result<(), String> {
    validate_ipc_path_ext(Path::new(&path), &["fdx", "xml"])?;
    let explicit = doc.is_some();
    let (target_key, doc_arc, saved_session, saved_rev) = if let Some(d) = doc {
        (tab_id.unwrap_or_default(), Arc::new(d), 0u64, 0u64)
    } else if let Some(tid) = tab_id {
        let store = state.tab_store.lock().map_err(|e| e.to_string())?;
        let t = store
            .tabs
            .get(&tid)
            .ok_or_else(|| "Requested tab not found in Rust state".to_string())?;
        (tid, Arc::clone(&t.doc), t.doc_session_id, t.edit_revision)
    } else {
        let store = state.tab_store.lock().map_err(|e| e.to_string())?;
        let key = store.active_tab_id.clone();
        let t = store
            .tabs
            .get(&key)
            .ok_or_else(|| "No active document cached in Rust state".to_string())?;
        (key, Arc::clone(&t.doc), t.doc_session_id, t.edit_revision)
    };
    let path_for_write = path.clone();
    let should_repaginate = explicit && !target_key.is_empty();
    // Move `doc_arc` into `spawn_blocking` and drop it BEFORE slow `write_bytes_atomic` (`fsync`)
    // so typing right after Ctrl+S doesn't trigger `Arc::make_mut` full-document deep clones!
    let explicit_doc_out = if should_repaginate {
        Some(Arc::clone(&doc_arc))
    } else {
        None
    };

    let repaginated_explicit = tauri::async_runtime::spawn_blocking(move || {
        let xml = serialize_fdx(&doc_arc).map_err(|e| format!("Failed to serialize FDX: {}", e))?;
        let repag = if should_repaginate {
            let mut wc = PaginationWrapCache::new();
            let layout = Arc::new(paginate_with_cache(&doc_arc, &mut wc));
            Some((layout, wc))
        } else {
            None
        };
        drop(doc_arc);
        write_bytes_atomic(Path::new(&path_for_write), xml.as_bytes())?;
        let _ = remember_recent_file(path_for_write);
        Ok::<_, String>(repag)
    })
    .await
    .map_err(|e| format!("Save FDX task failed: {}", e))??;

    // Only clear dirty on the exact tab that was saved — NEVER mutate active_tab_id when saving
    // an explicit payload for an inactive/untargeted tab!
    if let Ok(mut store) = state.tab_store.lock() {
        if !target_key.is_empty() {
            if let Some(tab) = store.tabs.get_mut(&target_key) {
                if let (Some((layout, wc)), Some(new_doc)) =
                    (repaginated_explicit, explicit_doc_out)
                {
                    tab.doc = new_doc;
                    tab.layout = layout;
                    tab.wrap_cache = wc;
                    tab.undo_stack.clear();
                    tab.redo_stack.clear();
                    tab.dirty = false;
                    tab.last_autosaved_revision = tab.edit_revision;
                } else if !explicit
                    && tab.doc_session_id == saved_session
                    && tab.edit_revision == saved_rev
                {
                    tab.dirty = false;
                    tab.last_autosaved_revision = tab.edit_revision;
                }
            }
        }
        let any_dirty = store.tabs.values().any(|t| t.dirty);
        set_global_dirty(&state, any_dirty);
    } else {
        set_global_dirty(&state, false);
    }
    Ok(())
}

#[tauri::command]
async fn import_fountain_file(
    path: String,
    tab_id: Option<String>,
    op_token: Option<u64>,
    state: State<'_, AppRuntimeState>,
) -> Result<DocumentBundle, String> {
    let target_key = tab_id.unwrap_or_else(|| active_tab_key(&state));
    claim_tab_op_token(&state, &target_key, op_token);
    let path_for_recent = path.clone();
    let (doc_arc, layout_arc, wc) = tauri::async_runtime::spawn_blocking(move || {
        let txt = read_text_bounded(&path, &["fountain", "spmd", "txt"])?;
        let doc = import_fountain(&txt);
        let bundle = paginate_fresh_bundle(doc);
        let _ = remember_recent_file(path_for_recent);
        Ok::<_, String>(bundle)
    })
    .await
    .map_err(|e| format!("Fountain import task failed: {}", e))??;

    cache_doc_and_layout_for_key(
        &state,
        target_key,
        Arc::clone(&doc_arc),
        Arc::clone(&layout_arc),
        wc,
        true,
        op_token,
    );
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

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct BatchPdfExportResult {
    exported_count: usize,
    output_dir: String,
    filenames: Vec<String>,
}

#[tauri::command]
async fn export_batch_watermarked_pdfs_cmd(
    output_dir: String,
    recipients: Vec<String>,
    watermark_template: String,
    date_stamp: Option<String>,
    doc: Option<Document>,
    options: PdfExportOptions,
    state: State<'_, AppRuntimeState>,
) -> Result<BatchPdfExportResult, String> {
    let dir_path = validate_ipc_dir_path(&output_dir)?;
    let cleaned_recipients: Vec<String> = recipients
        .into_iter()
        .map(|r| r.trim().to_string())
        .filter(|r| !r.is_empty())
        .take(500)
        .collect();
    if cleaned_recipients.is_empty() {
        return Err("Please enter at least one recipient name.".to_string());
    }

    let (doc_arc, cached_layout) = resolve_doc_and_layout_arcs(doc, &state)?;
    tauri::async_runtime::spawn_blocking(move || {
        if !dir_path.is_dir() {
            return Err("Selected output path is not an existing directory.".to_string());
        }
        let layout_arc = cached_layout.unwrap_or_else(|| {
            let mut wc = PaginationWrapCache::new();
            Arc::new(paginate_with_cache(&doc_arc, &mut wc))
        });
        let mut filenames = Vec::with_capacity(cleaned_recipients.len());
        export_batch_watermarked_pdfs_with(
            &doc_arc,
            &layout_arc,
            &cleaned_recipients,
            &watermark_template,
            date_stamp.as_deref(),
            &options,
            |filename, bytes| {
                validate_generated_filename(&filename)?;
                let target = dir_path.join(&filename);
                // Atomic temp+rename without per-file fsync storm across up to 500 PDFs
                write_bytes_atomic_opts(&target, &bytes, false)?;
                filenames.push(filename);
                Ok::<(), String>(())
            },
        )?;
        Ok(BatchPdfExportResult {
            exported_count: filenames.len(),
            output_dir: dir_path.to_string_lossy().into_owned(),
            filenames,
        })
    })
    .await
    .map_err(|e| format!("Batch PDF export task failed: {}", e))?
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct BatchCastSidesExportResult {
    exported_count: usize,
    output_dir: String,
    sides: Vec<CastSideSummary>,
}

#[allow(clippy::too_many_arguments)]
#[tauri::command]
async fn export_batch_cast_sides_cmd(
    output_dir: String,
    characters: Vec<String>,
    watermark_template: Option<String>,
    date_stamp: Option<String>,
    highlight_actor_dialogue: bool,
    doc: Option<Document>,
    options: PdfExportOptions,
    state: State<'_, AppRuntimeState>,
) -> Result<BatchCastSidesExportResult, String> {
    let dir_path = validate_ipc_dir_path(&output_dir)?;
    let had_explicit_chars = !characters.is_empty();
    let cleaned_chars: Vec<String> = characters
        .into_iter()
        .map(|c| c.trim().to_string())
        .filter(|c| !c.is_empty())
        .take(250)
        .collect();
    if had_explicit_chars && cleaned_chars.is_empty() {
        return Err("Please select at least one speaking character.".to_string());
    }
    let (doc_arc, cached_layout) = resolve_doc_and_layout_arcs(doc, &state)?;
    tauri::async_runtime::spawn_blocking(move || {
        if !dir_path.is_dir() {
            return Err("Selected output path is not an existing directory.".to_string());
        }
        let layout_arc = cached_layout.unwrap_or_else(|| {
            let mut wc = PaginationWrapCache::new();
            Arc::new(paginate_with_cache(&doc_arc, &mut wc))
        });
        let target_chars: Vec<String> = if cleaned_chars.is_empty() {
            screenplay_core::pdf::speaking_characters_in_layout(&layout_arc)
                .into_iter()
                .take(250)
                .collect()
        } else {
            cleaned_chars
        };
        let sides = export_batch_cast_sides_with(
            &doc_arc,
            &layout_arc,
            &target_chars,
            watermark_template.as_deref(),
            date_stamp.as_deref(),
            highlight_actor_dialogue,
            &options,
            |filename, bytes| {
                validate_generated_filename(&filename)?;
                let target = dir_path.join(&filename);
                write_bytes_atomic_opts(&target, &bytes, false)?;
                Ok::<(), String>(())
            },
        )?;
        if sides.is_empty() {
            return Err(
                "No matching pages found for the selected cast and filters (0 Sides PDFs exported)."
                    .to_string(),
            );
        }
        Ok(BatchCastSidesExportResult {
            exported_count: sides.len(),
            output_dir: dir_path.to_string_lossy().into_owned(),
            sides,
        })
    })
    .await
    .map_err(|e| format!("Batch Cast Sides export task failed: {}", e))?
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
    op_token: Option<u64>,
    state: State<'_, AppRuntimeState>,
) -> Result<CompareResult, String> {
    let (target_key, doc_arc) = resolve_doc_arc_with_key(doc, &state)?;
    claim_tab_op_token(&state, &target_key, op_token);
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

    if let Ok(mut store) = state.tab_store.lock() {
        if !store.closed_tabs.contains(&target_key)
            && !is_tab_op_token_stale(&store, &target_key, op_token)
        {
            claim_tab_op_token_in_store(&mut store, &target_key, op_token);
            bump_tab_write_gen(&mut store, &target_key);
            if let Some(tab) = store.tabs.get_mut(&target_key) {
                let prev = Arc::clone(&tab.doc);
                tab.record_undo(HistoryEntry::Snapshot { doc: prev });
                tab.doc = Arc::clone(&next_doc);
                tab.layout = Arc::clone(&next_layout);
                tab.wrap_cache = wc;
                tab.bump_edit_revision();
            } else {
                store.tabs.insert(
                    target_key,
                    TabCache::new(Arc::clone(&next_doc), Arc::clone(&next_layout), wc, true),
                );
            }
        }
        let any_dirty = store.tabs.values().any(|t| t.dirty);
        set_global_dirty(&state, any_dirty);
    } else {
        set_global_dirty(&state, true);
    }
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
    mutate_tab_doc_with_token(doc, None, None, state, f)
}

fn mutate_tab_store_locked<F, R>(
    store: &mut TabStore,
    doc: Option<Document>,
    target_tab: Option<String>,
    op_token: Option<u64>,
    f: F,
) -> Result<(DocumentBundle, R, bool), String>
where
    F: FnOnce(&mut Document) -> R,
{
    let key = target_tab.unwrap_or_else(|| store.active_tab_id.clone());
    if store.closed_tabs.contains(&key) || is_tab_op_token_stale(store, &key, op_token) {
        return Err("Stale or closed tab mutation".to_string());
    }
    claim_tab_op_token_in_store(store, &key, op_token);
    bump_tab_write_gen(store, &key);
    let (doc_arc, layout_arc, res) = if let Some(mut d) = doc {
        let res = f(&mut d);
        if let Some(tab) = store.tabs.get_mut(&key) {
            let prev_arc = Arc::clone(&tab.doc);
            tab.record_undo(HistoryEntry::Snapshot { doc: prev_arc });
            let layout_arc = Arc::new(paginate_with_cache(&d, &mut tab.wrap_cache));
            let doc_arc = Arc::new(d);
            tab.doc = Arc::clone(&doc_arc);
            tab.layout = Arc::clone(&layout_arc);
            tab.bump_edit_revision();
            (doc_arc, layout_arc, res)
        } else {
            let mut wc = PaginationWrapCache::new();
            let layout_arc = Arc::new(paginate_with_cache(&d, &mut wc));
            let doc_arc = Arc::new(d);
            store.tabs.insert(
                key,
                TabCache::new(Arc::clone(&doc_arc), Arc::clone(&layout_arc), wc, true),
            );
            (doc_arc, layout_arc, res)
        }
    } else if let Some(tab) = store.tabs.get_mut(&key) {
        let prev_arc = Arc::clone(&tab.doc);
        tab.record_undo(HistoryEntry::Snapshot { doc: prev_arc });
        let doc_mut = Arc::make_mut(&mut tab.doc);
        let res = f(doc_mut);
        let next_layout = Arc::new(paginate_with_cache(doc_mut, &mut tab.wrap_cache));
        tab.layout = Arc::clone(&next_layout);
        tab.bump_edit_revision();
        (Arc::clone(&tab.doc), next_layout, res)
    } else {
        return Err("No active document cached in Rust state".to_string());
    };
    let any_dirty = store.tabs.values().any(|t| t.dirty);
    Ok((
        DocumentBundle {
            document: doc_arc,
            layout: layout_arc,
        },
        res,
        any_dirty,
    ))
}

fn mutate_tab_doc_with_token<F, R>(
    doc: Option<Document>,
    target_tab: Option<String>,
    op_token: Option<u64>,
    state: &State<'_, AppRuntimeState>,
    f: F,
) -> Result<(DocumentBundle, R), String>
where
    F: FnOnce(&mut Document) -> R,
{
    let mut store = state.tab_store.lock().map_err(|e| e.to_string())?;
    let (bundle, res, any_dirty) =
        mutate_tab_store_locked(&mut store, doc, target_tab, op_token, f)?;
    set_global_dirty(state, any_dirty);
    Ok((bundle, res))
}

async fn mutate_active_doc_async<F, R>(
    doc: Option<Document>,
    state: &State<'_, AppRuntimeState>,
    f: F,
) -> Result<(DocumentBundle, R), String>
where
    F: FnOnce(&mut Document) -> R + Send + 'static,
    R: Send + 'static,
{
    let tab_store = Arc::clone(&state.tab_store);
    let dirty_flag = Arc::clone(&state.dirty);
    let target_key = active_tab_key(state);
    let (bundle, res) = tauri::async_runtime::spawn_blocking(move || {
        let mut store = tab_store.lock().map_err(|e| e.to_string())?;
        let (bundle, res, any_dirty) =
            mutate_tab_store_locked(&mut store, doc, Some(target_key), None, f)?;
        dirty_flag.store(any_dirty, Ordering::SeqCst);
        Ok::<_, String>((bundle, res))
    })
    .await
    .map_err(|e| format!("Document mutation task failed: {}", e))??;
    Ok((bundle, res))
}

fn apply_history_step_delta(
    state: &State<'_, AppRuntimeState>,
    is_undo: bool,
) -> Result<Option<UndoRedoDeltaResult>, String> {
    let mut store = state.tab_store.lock().map_err(|e| e.to_string())?;
    let key = store.active_tab_id.clone();
    let Some(tab) = store.tabs.get_mut(&key) else {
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

    tab.last_para_coalesceable = false;
    let mut selected_block_index = None;

    enum DeferredPatch {
        Splice {
            start_index: usize,
            remove_count: usize,
            insert_blocks: Vec<ContentBlock>,
            prev_layout: Arc<LayoutDocument>,
            next_layout: Arc<LayoutDocument>,
            smart_type: Option<SmartTypeLists>,
        },
        Meta(Box<MetaSnapshot>),
        Full(DocumentBundle),
    }

    let deferred = match entry {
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
            let needs_st = matches!(
                before.element_type,
                ElementType::Character | ElementType::SceneHeading
            ) || matches!(
                after.element_type,
                ElementType::Character | ElementType::SceneHeading
            );
            let mut smart_type = None;
            let applied = {
                let doc_mut = Arc::make_mut(&mut tab.doc);
                if let Some(blk) = doc_mut.blocks.get_mut(block_index) {
                    *blk = ContentBlock::Paragraph(target_para.clone());
                    if needs_st {
                        doc_mut.refresh_smart_type();
                        smart_type = Some(doc_mut.smart_type.clone());
                    }
                    true
                } else {
                    false
                }
            };
            let prev_layout = Arc::clone(&tab.layout);
            let next_layout = Arc::new(paginate_with_cache_dirty(
                &tab.doc,
                &mut tab.wrap_cache,
                if applied { Some(block_index) } else { None },
            ));
            tab.layout = Arc::clone(&next_layout);
            if applied {
                selected_block_index = Some(block_index);
            }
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
            if applied {
                DeferredPatch::Splice {
                    start_index: block_index,
                    remove_count: 1,
                    insert_blocks: vec![ContentBlock::Paragraph(target_para)],
                    prev_layout,
                    next_layout,
                    smart_type,
                }
            } else {
                DeferredPatch::Full(DocumentBundle {
                    document: Arc::clone(&tab.doc),
                    layout: next_layout,
                })
            }
        }
        HistoryEntry::SpliceBlocks {
            start_index,
            removed,
            inserted,
        } => {
            let (remove_count, to_insert) = if is_undo {
                (inserted.len(), removed.clone())
            } else {
                (removed.len(), inserted.clone())
            };
            let needs_st = removed.iter().any(block_affects_smart_type)
                || inserted.iter().any(block_affects_smart_type);
            let mut smart_type = None;
            let applied = {
                let doc_mut = Arc::make_mut(&mut tab.doc);
                let end = start_index.saturating_add(remove_count);
                if start_index <= doc_mut.blocks.len() && end <= doc_mut.blocks.len() {
                    doc_mut.blocks.splice(start_index..end, to_insert.clone());
                    if needs_st {
                        doc_mut.refresh_smart_type();
                        smart_type = Some(doc_mut.smart_type.clone());
                    }
                    true
                } else {
                    false
                }
            };
            let prev_layout = Arc::clone(&tab.layout);
            let next_layout = Arc::new(paginate_with_cache(&tab.doc, &mut tab.wrap_cache));
            tab.layout = Arc::clone(&next_layout);
            if applied {
                let focus_idx = if to_insert.is_empty() {
                    start_index.saturating_sub(1)
                } else {
                    start_index
                };
                selected_block_index = Some(focus_idx.min(tab.doc.blocks.len().saturating_sub(1)));
            }
            let pushed = HistoryEntry::SpliceBlocks {
                start_index,
                removed,
                inserted,
            };
            if is_undo {
                push_bounded_history(&mut tab.redo_stack, pushed);
            } else {
                push_bounded_history(&mut tab.undo_stack, pushed);
            }
            if applied {
                DeferredPatch::Splice {
                    start_index,
                    remove_count,
                    insert_blocks: to_insert,
                    prev_layout,
                    next_layout,
                    smart_type,
                }
            } else {
                DeferredPatch::Full(DocumentBundle {
                    document: Arc::clone(&tab.doc),
                    layout: next_layout,
                })
            }
        }
        HistoryEntry::Meta { before, after } => {
            let target_meta = if is_undo {
                before.clone()
            } else {
                after.clone()
            };
            {
                let doc_mut = Arc::make_mut(&mut tab.doc);
                target_meta.apply_to(doc_mut);
            }
            let pushed = HistoryEntry::Meta { before, after };
            if is_undo {
                push_bounded_history(&mut tab.redo_stack, pushed);
            } else {
                push_bounded_history(&mut tab.undo_stack, pushed);
            }
            DeferredPatch::Meta(target_meta)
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
            tab.layout = Arc::clone(&next_layout);
            DeferredPatch::Full(DocumentBundle {
                document: Arc::clone(&tab.doc),
                layout: next_layout,
            })
        }
    };

    tab.bump_edit_revision();
    let can_undo = !tab.undo_stack.is_empty();
    let can_redo = !tab.redo_stack.is_empty();
    drop(store);
    set_global_dirty(state, true);

    let patch = match deferred {
        DeferredPatch::Splice {
            start_index,
            remove_count,
            insert_blocks,
            prev_layout,
            next_layout,
            smart_type,
        } => {
            let layout_delta = diff_layout(Some(prev_layout.as_ref()), next_layout.as_ref());
            UndoRedoPatch::SpliceBlocks {
                start_index,
                remove_count,
                insert_blocks,
                layout_delta,
                smart_type: smart_type.map(Box::new),
            }
        }
        DeferredPatch::Meta(meta) => UndoRedoPatch::Meta { meta },
        DeferredPatch::Full(bundle) => UndoRedoPatch::FullBundle { bundle },
    };

    Ok(Some(UndoRedoDeltaResult {
        patch,
        selected_block_index,
        can_undo,
        can_redo,
    }))
}

#[tauri::command]
fn undo_delta_cmd(
    state: State<'_, AppRuntimeState>,
) -> Result<Option<UndoRedoDeltaResult>, String> {
    apply_history_step_delta(&state, true)
}

#[tauri::command]
fn redo_delta_cmd(
    state: State<'_, AppRuntimeState>,
) -> Result<Option<UndoRedoDeltaResult>, String> {
    apply_history_step_delta(&state, false)
}

#[tauri::command]
fn clear_revisions_cmd(
    doc: Option<Document>,
    tab_id: Option<String>,
    op_token: Option<u64>,
    state: State<'_, AppRuntimeState>,
) -> Result<DocumentBundle, String> {
    let (bundle, _) =
        mutate_tab_doc_with_token(doc, tab_id, op_token, &state, clear_all_revisions)?;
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
async fn reorder_scene_cmd(
    doc: Option<Document>,
    from_scene_ord: usize,
    to_scene_ord: usize,
    state: State<'_, AppRuntimeState>,
) -> Result<ReorderResult, String> {
    let (bundle, new_block_index) = mutate_active_doc_async(doc, &state, move |d| {
        reorder_scene(d, from_scene_ord, to_scene_ord)
    })
    .await?;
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
async fn replace_all_cmd(
    doc: Option<Document>,
    needle: String,
    replacement: String,
    case_sensitive: bool,
    state: State<'_, AppRuntimeState>,
) -> Result<ReplaceResult, String> {
    let (bundle, replaced_count) = mutate_active_doc_async(doc, &state, move |d| {
        replace_all_text(d, &needle, &replacement, case_sensitive)
    })
    .await?;
    Ok(ReplaceResult {
        bundle,
        replaced_count,
    })
}

#[tauri::command]
async fn search_blocks_cmd(
    query: String,
    case_sensitive: bool,
    state: State<'_, AppRuntimeState>,
) -> Result<Vec<usize>, String> {
    let doc_arc = resolve_doc_arc(None, &state)?;
    tauri::async_runtime::spawn_blocking(move || search_blocks(&doc_arc, &query, case_sensitive))
        .await
        .map_err(|e| format!("Search task failed: {}", e))
}

#[tauri::command]
async fn paste_screenplay_text_cmd(
    doc: Option<Document>,
    block_index: usize,
    raw_text: String,
    state: State<'_, AppRuntimeState>,
) -> Result<PasteResult, String> {
    let (bundle, outcome) = mutate_active_doc_async(doc, &state, move |d| {
        paste_screenplay_text(d, block_index, &raw_text)
    })
    .await?;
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
fn load_user_settings(state: State<'_, AppRuntimeState>) -> Arc<UserSettings> {
    get_cached_settings(&state)
}

#[tauri::command]
async fn save_user_settings(
    mut settings: UserSettings,
    state: State<'_, AppRuntimeState>,
) -> Result<(), String> {
    settings.custom_presets.truncate(50);
    for p in &mut settings.custom_presets {
        p.name = p.name.trim().chars().take(64).collect();
    }
    settings.custom_dictionary.truncate(5000);
    settings
        .custom_dictionary
        .retain(|w| !w.trim().is_empty() && w.chars().count() <= 64);
    mutate_settings_async(&state, |s| {
        *s = settings;
        Ok(())
    })
    .await?;
    Ok(())
}

#[tauri::command]
async fn save_current_as_preset_cmd(
    name: String,
    set_as_default: bool,
    doc: Option<Document>,
    state: State<'_, AppRuntimeState>,
) -> Result<Arc<UserSettings>, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("Please enter a name for the preset.".to_string());
    }
    let capped_name: String = trimmed.chars().take(64).collect();
    let doc_arc = resolve_doc_arc(doc, &state)?;

    let res = mutate_settings_async(&state, |settings| {
        let preset_id = if let Some(existing) = settings
            .custom_presets
            .iter_mut()
            .find(|p| p.name.eq_ignore_ascii_case(&capped_name))
        {
            let id = existing.id.clone();
            *existing = doc_arc.extract_custom_preset(id.clone(), capped_name);
            id
        } else {
            if settings.custom_presets.len() >= 50 {
                return Err(
                    "Maximum of 50 custom presets reached. Delete an unused preset first."
                        .to_string(),
                );
            }
            let id = format!(
                "custom:{}",
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_nanos())
                    .unwrap_or(0)
            );
            let created = doc_arc.extract_custom_preset(id.clone(), capped_name);
            settings.custom_presets.push(created);
            id
        };

        if set_as_default {
            settings.default_template_id = preset_id;
        }
        Ok(())
    })
    .await;
    drop(doc_arc);
    res
}

#[tauri::command]
async fn delete_custom_preset_cmd(
    preset_id: String,
    state: State<'_, AppRuntimeState>,
) -> Result<Arc<UserSettings>, String> {
    mutate_settings_async(&state, |settings| {
        settings.custom_presets.retain(|p| p.id != preset_id);
        if settings.default_template_id == preset_id {
            settings.default_template_id = default_template_id_value();
        }
        Ok(())
    })
    .await
}

#[tauri::command]
async fn set_default_template_cmd(
    template_id: String,
    state: State<'_, AppRuntimeState>,
) -> Result<Arc<UserSettings>, String> {
    mutate_settings_async(&state, |settings| {
        settings.default_template_id = template_id;
        Ok(())
    })
    .await
}

fn backup_script_stem(path: &Path) -> String {
    let raw = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or_default();
    if let Some((prefix, suffix)) = raw.rsplit_once('_') {
        if !prefix.is_empty() && !suffix.is_empty() && suffix.bytes().all(|b| b.is_ascii_digit()) {
            return prefix.to_ascii_lowercase();
        }
    }
    raw.to_ascii_lowercase()
}

fn prune_backups_dir(dir: &Path, max_per_script: usize, max_total: usize) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut by_script: HashMap<String, Vec<(u128, String, PathBuf)>> = HashMap::new();
    for entry in entries.flatten() {
        let p = entry.path();
        if p.extension().and_then(|x| x.to_str()) != Some("fdx") {
            continue;
        }
        let mtime = entry
            .metadata()
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let name = p
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default()
            .to_string();
        let stem = backup_script_stem(&p);
        by_script.entry(stem).or_default().push((mtime, name, p));
    }

    let mut kept: Vec<(u128, String, PathBuf)> = Vec::new();
    for mut group in by_script.into_values() {
        group.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
        for (_, _, old) in group.split_off(max_per_script.min(group.len())) {
            let _ = fs::remove_file(old);
        }
        kept.extend(group);
    }

    if kept.len() > max_total {
        kept.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
        for (_, _, old) in kept.into_iter().skip(max_total) {
            let _ = fs::remove_file(old);
        }
    }
}

#[tauri::command]
async fn autosave_backup(
    doc: Option<Document>,
    current_path: Option<String>,
    state: State<'_, AppRuntimeState>,
) -> Result<String, String> {
    let (target_key, doc_arc, target_rev_session) = if let Some(d) = doc {
        (active_tab_key(&state), Arc::new(d), None)
    } else {
        let store = state.tab_store.lock().map_err(|e| e.to_string())?;
        let key = store.active_tab_id.clone();
        let tab = store
            .tabs
            .get(&key)
            .ok_or_else(|| "No active document cached in Rust state".to_string())?;
        if tab.edit_revision == tab.last_autosaved_revision {
            return Ok("skipped".to_string());
        }
        (
            key,
            Arc::clone(&tab.doc),
            Some((tab.edit_revision, tab.doc_session_id)),
        )
    };

    let saved_path = tauri::async_runtime::spawn_blocking(move || {
        let dir = backups_dir();
        fs::create_dir_all(&dir).map_err(|e| format!("Cannot create backups dir: {}", e))?;

        let xml = serialize_fdx(&doc_arc).map_err(|e| format!("Serialize backup failed: {}", e))?;
        let stem = current_path
            .as_deref()
            .and_then(|p| {
                PathBuf::from(p)
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
            })
            .unwrap_or_else(|| sanitize_filename(&doc_arc.title_page.title));
        // Release our Arc<Document> BEFORE slow disk write & fsync so concurrent typing hits
        // Arc::make_mut in-place instead of deep-cloning the entire screenplay!
        drop(doc_arc);

        let epoch = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);

        let backup_path = dir.join(format!("{}_{}.fdx", sanitize_filename(&stem), epoch));
        write_bytes_atomic(&backup_path, xml.as_bytes())?;

        // Prune per script stem (max 15 per script) and enforce a global cap (100 total)
        // so editing Script B never silently wipes backups belonging to Script A.
        prune_backups_dir(&dir, 15, 100);

        Ok::<String, String>(backup_path.to_string_lossy().into_owned())
    })
    .await
    .map_err(|e| format!("Autosave backup task failed: {}", e))??;

    if let Some((rev, session_id)) = target_rev_session {
        if let Ok(mut store) = state.tab_store.lock() {
            if let Some(tab) = store.tabs.get_mut(&target_key) {
                if tab.doc_session_id == session_id {
                    tab.last_autosaved_revision =
                        tab.last_autosaved_revision.max(rev).min(tab.edit_revision);
                }
            }
        }
    }

    Ok(saved_path)
}

#[tauri::command]
async fn list_backups() -> Vec<BackupEntry> {
    tauri::async_runtime::spawn_blocking(|| {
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
    })
    .await
    .unwrap_or_default()
}

fn read_recent_files_raw() -> Vec<String> {
    let path = recent_json_path();
    let Some(raw) = read_small_text_capped(&path, 512 * 1024) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<String>>(&raw).unwrap_or_default()
}

#[tauri::command]
async fn list_recent_files() -> Vec<String> {
    // Never probe `.exists()` on startup: offline UNC shares or disconnected USB drives on
    // Windows can stall the UI for 2–20 seconds and would silently wipe offline entries!
    tauri::async_runtime::spawn_blocking(read_recent_files_raw)
        .await
        .unwrap_or_default()
}

static RECENT_FILES_LOCK: Mutex<()> = Mutex::new(());

fn remember_recent_file(path: String) -> Result<Vec<String>, String> {
    let _guard = RECENT_FILES_LOCK.lock().map_err(|e| e.to_string())?;
    let dir = app_data_dir();
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut items = read_recent_files_raw();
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
    let target_key = active_tab_key(&state);
    let (doc_arc, layout_arc, wc) = tauri::async_runtime::spawn_blocking(move || {
        let doc = generate_fd13_calibration_script();
        let xml = serialize_fdx(&doc)
            .map_err(|e| format!("Failed to serialize calibration FDX: {}", e))?;
        write_bytes_atomic(Path::new(&path), xml.as_bytes())?;
        Ok::<_, String>(paginate_fresh_bundle(doc))
    })
    .await
    .map_err(|e| format!("Calibration FDX task failed: {}", e))??;

    cache_doc_and_layout_for_key(
        &state,
        target_key,
        Arc::clone(&doc_arc),
        Arc::clone(&layout_arc),
        wc,
        false,
        None,
    );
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
async fn spellcheck_catalog_cmd() -> Vec<SpellLanguageInfo> {
    tauri::async_runtime::spawn_blocking(spellcheck::language_catalog)
        .await
        .unwrap_or_default()
}

#[tauri::command]
async fn install_spellcheck_dictionary_cmd(language: String) -> Result<SpellLanguageInfo, String> {
    spellcheck::install_dictionary(&language).await
}

fn get_or_build_spell_whitelist(
    state: &State<'_, AppRuntimeState>,
    custom_words: &[String],
    extra_ignore: &[String],
    active_doc: Option<&Document>,
) -> Arc<HashSet<String>> {
    let mut h = DefaultHasher::new();
    custom_words.hash(&mut h);
    extra_ignore.hash(&mut h);
    if let Some(d) = active_doc {
        true.hash(&mut h);
        d.smart_type.characters.hash(&mut h);
        d.smart_type.locations.hash(&mut h);
    } else {
        false.hash(&mut h);
    }
    let fp = h.finish();

    if let Ok(guard) = state.spell_whitelist_cache.lock() {
        if let Some((cached_fp, cached_set)) = guard.as_ref() {
            if *cached_fp == fp {
                return Arc::clone(cached_set);
            }
        }
    }

    let built = Arc::new(spellcheck::build_extra_whitelist(
        custom_words,
        extra_ignore,
        active_doc,
    ));
    if let Ok(mut guard) = state.spell_whitelist_cache.lock() {
        *guard = Some((fp, Arc::clone(&built)));
    }
    built
}

#[tauri::command]
async fn spellcheck_text_cmd(
    text: String,
    language: String,
    extra_ignore: Option<Vec<String>>,
    state: State<'_, AppRuntimeState>,
) -> Result<Vec<SpellIssue>, String> {
    if text.len() > 65_536 {
        return Ok(Vec::new());
    }
    let settings = get_cached_settings(&state);
    let extra = extra_ignore.unwrap_or_default();
    // Always merge active document SmartType (characters + locations) on the Rust side so the
    // frontend doesn't need to serialize hundreds of character/location names every 180 ms!
    let extra_wl = {
        let active_doc = if extra.is_empty() {
            state.tab_store.lock().ok().and_then(|store| {
                store
                    .tabs
                    .get(&store.active_tab_id)
                    .map(|t| Arc::clone(&t.doc))
            })
        } else {
            None
        };
        get_or_build_spell_whitelist(
            &state,
            &settings.custom_dictionary,
            &extra,
            active_doc.as_deref(),
        )
        // `active_doc` MUST drop right here BEFORE `.await` so `Arc::make_mut(&mut tab.doc)`
        // during live typing never sees refcount >= 2 and never deep-clones the entire Document!
    };
    tauri::async_runtime::spawn_blocking(move || {
        spellcheck::check_text(&text, &language, extra_wl, 6)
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
    let custom_dict = get_cached_settings(&state).custom_dictionary.clone();
    tauri::async_runtime::spawn_blocking(move || {
        spellcheck::check_document(doc_arc, &language, &custom_dict)
    })
    .await
    .map_err(|e| format!("Spellcheck document task failed: {}", e))
}

#[tauri::command]
async fn add_custom_dictionary_word_cmd(
    word: String,
    state: State<'_, AppRuntimeState>,
) -> Result<Vec<String>, String> {
    let clean: String = word.trim().chars().take(64).collect();
    if clean.is_empty() {
        return Ok(get_cached_settings(&state).custom_dictionary.clone());
    }
    let updated = mutate_settings_async(&state, |settings| {
        if settings.custom_dictionary.len() < 5000
            && !settings
                .custom_dictionary
                .iter()
                .any(|w| w.eq_ignore_ascii_case(&clean))
        {
            settings.custom_dictionary.push(clean);
            settings.custom_dictionary.sort_by_key(|w| w.to_lowercase());
        }
        Ok(())
    })
    .await?;
    Ok(updated.custom_dictionary.clone())
}

#[tauri::command]
async fn remove_custom_dictionary_word_cmd(
    word: String,
    state: State<'_, AppRuntimeState>,
) -> Result<Vec<String>, String> {
    let clean = word.trim().to_string();
    let updated = mutate_settings_async(&state, |settings| {
        settings
            .custom_dictionary
            .retain(|w| !w.eq_ignore_ascii_case(&clean));
        Ok(())
    })
    .await?;
    Ok(updated.custom_dictionary.clone())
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
        compare_with_reference_pdf(&doc_arc, &pdf_bytes)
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

#[derive(Default)]
struct PendingUpdateState {
    pending: tauri::async_runtime::Mutex<Option<tauri_plugin_updater::Update>>,
    installing: Mutex<bool>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct UpdateCheckResponse {
    available: bool,
    current_version: String,
    version: Option<String>,
    date: Option<String>,
    body: Option<String>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct UpdateProgressPayload {
    phase: String,
    downloaded: u64,
    total: Option<u64>,
}

#[tauri::command]
async fn check_for_update_cmd(
    app: tauri::AppHandle,
    pending: State<'_, PendingUpdateState>,
) -> Result<UpdateCheckResponse, String> {
    let current_version = app.package_info().version.to_string();
    let updater = app
        .updater()
        .map_err(|e| format!("Updater initialization failed: {e}"))?;
    let update_opt = updater
        .check()
        .await
        .map_err(|e| format!("Update check failed: {e}"))?;

    let mut guard = pending.pending.lock().await;
    if let Some(update) = update_opt {
        let version = update.version.clone();
        let date = update.date.map(|d| d.to_string());
        let body = update.body.clone();
        *guard = Some(update);
        Ok(UpdateCheckResponse {
            available: true,
            current_version,
            version: Some(version),
            date,
            body,
        })
    } else {
        *guard = None;
        Ok(UpdateCheckResponse {
            available: false,
            current_version,
            version: None,
            date: None,
            body: None,
        })
    }
}

#[tauri::command]
async fn install_update_cmd(
    app: tauri::AppHandle,
    window: tauri::Window,
    state: State<'_, AppRuntimeState>,
    pending: State<'_, PendingUpdateState>,
) -> Result<(), String> {
    struct InstallingGuard<'a>(&'a Mutex<bool>);
    impl Drop for InstallingGuard<'_> {
        fn drop(&mut self) {
            if let Ok(mut busy) = self.0.lock() {
                *busy = false;
            }
        }
    }

    {
        let mut busy = pending.installing.lock().map_err(|e| e.to_string())?;
        if *busy {
            return Err("An update installation is already in progress.".to_string());
        }
        *busy = true;
    }
    let _installing_guard = InstallingGuard(&pending.installing);

    let cached = {
        let mut guard = pending.pending.lock().await;
        guard.take()
    };

    let update = match cached {
        Some(u) => u,
        None => {
            let updater = app
                .updater()
                .map_err(|e| format!("Updater initialization failed: {e}"))?;
            match updater.check().await {
                Ok(Some(u)) => u,
                Ok(None) => return Err("No update available.".to_string()),
                Err(e) => return Err(format!("Update check failed: {e}")),
            }
        }
    };

    // Flush emergency backups for all dirty tabs BEFORE `download_and_install` because
    // on Windows (`installMode: "passive"`) the NSIS/MSI installer terminates the process
    // immediately inside `download_and_install` right after `on_before_exit`!
    let dirty_docs: Vec<Arc<Document>> = state
        .tab_store
        .lock()
        .map(|store| {
            store
                .tabs
                .values()
                .filter(|t| t.dirty)
                .map(|t| Arc::clone(&t.doc))
                .collect()
        })
        .unwrap_or_default();
    if !dirty_docs.is_empty() {
        let _ = tauri::async_runtime::spawn_blocking(move || {
            let dir = backups_dir();
            if fs::create_dir_all(&dir).is_ok() {
                let epoch = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                for (i, d) in dirty_docs.into_iter().enumerate() {
                    if let Ok(xml) = serialize_fdx(&d) {
                        let stem = sanitize_filename(&d.title_page.title);
                        let p = dir.join(format!("{}_preupdate_{}_{}.fdx", stem, epoch, i));
                        let _ = write_bytes_atomic(&p, xml.as_bytes());
                    }
                }
            }
        })
        .await;
    }

    let mut downloaded: u64 = 0;
    let win_dl = window.clone();
    let win_done = window.clone();
    let app_done = app.clone();

    let res = update
        .download_and_install(
            move |chunk_len, content_len| {
                downloaded = downloaded.saturating_add(chunk_len as u64);
                let _ = win_dl.emit(
                    "updater-progress",
                    UpdateProgressPayload {
                        phase: "downloading".to_string(),
                        downloaded,
                        total: content_len,
                    },
                );
            },
            move || {
                // Only lift the unsaved-changes close guard right as the installer takes over!
                let st = app_done.state::<AppRuntimeState>();
                st.allow_close.store(true, Ordering::SeqCst);
                let _ = win_done.emit(
                    "updater-progress",
                    UpdateProgressPayload {
                        phase: "installing".to_string(),
                        downloaded: 0,
                        total: None,
                    },
                );
            },
        )
        .await;

    if let Err(e) = res {
        state.allow_close.store(false, Ordering::SeqCst);
        return Err(format!("Update installation failed: {e}"));
    }

    state.allow_close.store(true, Ordering::SeqCst);
    app.restart();
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app = tauri::Builder::default()
        .manage(AppRuntimeState::default())
        .manage(PendingUpdateState::default())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            init_app_data_dir(app);
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let state = window.state::<AppRuntimeState>();
                let allow = state.allow_close.load(Ordering::SeqCst);
                let dirty = state.dirty.load(Ordering::SeqCst);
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
            splice_blocks_delta_cmd,
            update_doc_meta,
            undo_delta_cmd,
            redo_delta_cmd,
            set_scene_color_cmd,
            set_paragraph_alternates_cmd,
            register_active_tab_id_cmd,
            switch_cached_tab_with_history_cmd,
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
            import_fadein_file,
            import_highland_file,
            export_fountain_file,
            export_beat_board_svg_cmd,
            export_docx_cmd,
            export_pdf_with_options_file,
            export_batch_watermarked_pdfs_cmd,
            export_batch_cast_sides_cmd,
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
            spellcheck_catalog_cmd,
            install_spellcheck_dictionary_cmd,
            spellcheck_text_cmd,
            spellcheck_document_cmd,
            add_custom_dictionary_word_cmd,
            remove_custom_dictionary_word_cmd,
            toggle_omit_scene_cmd,
            replace_all_cmd,
            search_blocks_cmd,
            paste_screenplay_text_cmd,
            load_user_settings,
            save_user_settings,
            save_current_as_preset_cmd,
            delete_custom_preset_cmd,
            set_default_template_cmd,
            autosave_backup,
            list_backups,
            list_recent_files,
            generate_calibration_fdx,
            compare_with_fd_pdf,
            check_for_update_cmd,
            install_update_cmd,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Screenplay");

    app.run(|_app_handle, _event| {
        #[cfg(target_os = "macos")]
        if let tauri::RunEvent::Opened { urls } = _event {
            let paths: Vec<String> = urls
                .into_iter()
                .filter_map(|u| u.to_file_path().ok())
                .map(|p| p.to_string_lossy().into_owned())
                .filter(|p| is_supported_startup_script_path(p))
                .collect();
            if let Some(first) = paths.first() {
                let st = _app_handle.state::<AppRuntimeState>();
                if let Ok(mut pending) = st.pending_open_file.lock() {
                    if pending.is_none() {
                        *pending = Some(first.clone());
                    }
                }
                let _ = _app_handle.emit("os-open-files", paths);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use screenplay_core::model::{ElementType, Paragraph};

    #[test]
    fn push_bounded_history_truncates_deltas_below_evicted_snapshot() {
        let mut stack: Vec<HistoryEntry> = Vec::new();
        let before = Paragraph::new(ElementType::Action, "Old");
        let after = Paragraph::new(ElementType::Action, "New");
        push_bounded_history(
            &mut stack,
            HistoryEntry::Paragraph {
                block_index: 99,
                before: Box::new(before),
                after: Box::new(after),
            },
        );
        let doc = Arc::new(Document::new_us_letter_screenplay());
        for _ in 0..=MAX_SNAPSHOT_ENTRIES {
            push_bounded_history(
                &mut stack,
                HistoryEntry::Snapshot {
                    doc: Arc::clone(&doc),
                },
            );
        }
        assert_eq!(stack.len(), MAX_SNAPSHOT_ENTRIES);
        assert!(
            stack
                .iter()
                .all(|e| matches!(e, HistoryEntry::Snapshot { .. })),
            "Paragraph deltas underneath an evicted structural Snapshot must be truncated"
        );
    }

    #[test]
    fn splice_blocks_history_preserves_200_levels_and_coalesces_single_block_edits() {
        let doc = Document::new_us_letter_screenplay();
        let (doc_arc, layout_arc, wc) = paginate_fresh_bundle(doc);
        let mut tab = TabCache::new(doc_arc, layout_arc, wc, false);

        // Coalescing two rapid single-block splices (e.g. Dual Dialogue typing) keeps 1 entry
        let p1 = ContentBlock::Paragraph(Paragraph::new(ElementType::Action, "v1"));
        let p2 = ContentBlock::Paragraph(Paragraph::new(ElementType::Action, "v2"));
        let p3 = ContentBlock::Paragraph(Paragraph::new(ElementType::Action, "v3"));
        tab.record_splice_undo(0, vec![p1.clone()], vec![p2], true);
        tab.record_splice_undo(0, vec![p1], vec![p3], true);
        assert_eq!(tab.undo_stack.len(), 1);

        // Non-coalesced structural splices (Enter / Backspace) support up to MAX_UNDO_ENTRIES (200)
        for idx in 0..80 {
            let ins = ContentBlock::Paragraph(Paragraph::new(
                ElementType::Action,
                format!("Line {}", idx),
            ));
            tab.record_splice_undo(idx + 1, Vec::new(), vec![ins], false);
        }
        assert_eq!(tab.undo_stack.len(), 81);
    }

    #[test]
    fn tab_op_tokens_reject_stale_replacements() {
        let mut store = TabStore::default();
        claim_tab_op_token_in_store(&mut store, "tab-1", Some(1));
        assert!(!is_tab_op_token_stale(&store, "tab-1", Some(1)));
        claim_tab_op_token_in_store(&mut store, "tab-1", Some(2));
        assert!(is_tab_op_token_stale(&store, "tab-1", Some(1)));
        assert!(!is_tab_op_token_stale(&store, "tab-1", Some(2)));
        // Claiming an older token after a newer one must not regress the high-water mark
        claim_tab_op_token_in_store(&mut store, "tab-1", Some(1));
        assert!(is_tab_op_token_stale(&store, "tab-1", Some(1)));
        assert!(!is_tab_op_token_stale(&store, "tab-1", None));

        // Pagination sequence & write-generation guards prevent out-of-order paginate_document commits
        claim_tab_pagination_seq(&mut store, "tab-1", Some(1));
        let gen1 = bump_tab_write_gen(&mut store, "tab-1");
        claim_tab_pagination_seq(&mut store, "tab-1", Some(2));
        let gen2 = bump_tab_write_gen(&mut store, "tab-1");
        assert_ne!(gen1, gen2);
        assert!(is_tab_pagination_seq_stale(&store, "tab-1", Some(1)));
        assert!(!is_tab_pagination_seq_stale(&store, "tab-1", Some(2)));
        assert_eq!(store.tab_write_gens.get("tab-1").copied(), Some(gen2));
    }

    #[test]
    fn prune_backups_dir_preserves_other_scripts_and_enforces_caps() {
        let tmp = std::env::temp_dir().join(format!(
            "screenplay_backup_prune_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).expect("create temp backup dir");

        // 2 backups for Script A, 20 backups for Script B
        for i in 1..=2 {
            fs::write(tmp.join(format!("ScriptA_{:04}.fdx", i)), b"a").unwrap();
        }
        for i in 1..=20 {
            fs::write(tmp.join(format!("ScriptB_{:04}.fdx", i)), b"b").unwrap();
        }

        prune_backups_dir(&tmp, 15, 100);

        let remaining: Vec<String> = fs::read_dir(&tmp)
            .unwrap()
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .collect();
        let a_count = remaining
            .iter()
            .filter(|n| n.starts_with("ScriptA_"))
            .count();
        let b_count = remaining
            .iter()
            .filter(|n| n.starts_with("ScriptB_"))
            .count();
        assert_eq!(
            a_count, 2,
            "Script A backups must not be wiped by Script B edits"
        );
        assert_eq!(b_count, 15, "Script B must be capped at max_per_script");

        // Enforce global cap across scripts
        prune_backups_dir(&tmp, 15, 5);
        let after_global = fs::read_dir(&tmp).unwrap().flatten().count();
        assert_eq!(after_global, 5, "global cap must limit total backup count");

        let _ = fs::remove_dir_all(&tmp);
    }
}
