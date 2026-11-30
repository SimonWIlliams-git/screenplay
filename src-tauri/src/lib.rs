mod spellcheck;

use screenplay_core::calibration::{
    compare_with_reference_pdf, generate_fd13_calibration_script, CalibrationReport,
};
use screenplay_core::diff::{compute_script_diff, export_diff_pdf, ScriptDiffReport};
use screenplay_core::doc_import::{import_docx, import_rtf};
use screenplay_core::docx_export::export_docx_bytes;
use screenplay_core::fdx::{parse_fdx, serialize_fdx};
use screenplay_core::fountain::{export_fountain, import_fountain};
use screenplay_core::model::{
    BeatCard, BeatConnection, Bookmark, ContentBlock, Document, ElementType, OutlineGroup,
    ScriptTag, TextRun,
};
use screenplay_core::ops::{
    clear_all_revisions, compare_with_previous_draft, delete_text_range, merge_into_dual_dialogue,
    rename_character, rename_location, reorder_scene, replace_all_text, split_dual_dialogue,
    toggle_omit_scene,
};
use spellcheck::{ScriptSpellIssue, SpellIssue};
use screenplay_core::paginator::{
    diff_layout, lock_pages, number_and_lock_scenes, paginate, unlock_pages, LayoutDelta,
    LayoutDocument,
};
use screenplay_core::pdf::{export_pdf, export_pdf_with_options, PdfExportOptions};
use screenplay_core::pdf_import::import_pdf;
use screenplay_core::reports::{
    breakdown_to_csv, breakdown_to_movie_magic_sex, generate_reports, reports_to_csv,
    ProductionReports,
};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{Emitter, Manager, State, WindowEvent};

pub struct AppRuntimeState {
    pub doc: Mutex<Option<Document>>,
    pub last_layout: Mutex<Option<LayoutDocument>>,
    pub dirty: Mutex<bool>,
    pub allow_close: Mutex<bool>,
}

impl Default for AppRuntimeState {
    fn default() -> Self {
        Self {
            doc: Mutex::new(None),
            last_layout: Mutex::new(None),
            dirty: Mutex::new(false),
            allow_close: Mutex::new(false),
        }
    }
}

fn default_true_bool() -> bool {
    true
}

fn default_spell_lang() -> String {
    "it-IT".to_string()
}

fn default_ui_theme() -> String {
    "dark".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserSettings {
    pub paper_theme: String,
    pub zoom: f64,
    pub typewriter_mode: bool,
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
            language: "it".to_string(),
            default_watermark: String::new(),
            spellcheck_enabled: true,
            spellcheck_language: "it-IT".to_string(),
            custom_dictionary: Vec::new(),
            ui_theme: "dark".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct DocumentBundle {
    pub document: Document,
    pub layout: LayoutDocument,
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

fn app_data_dir() -> PathBuf {
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        PathBuf::from(local).join("Screenplay")
    } else if let Ok(home) = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")) {
        PathBuf::from(home).join(".screenplay")
    } else {
        PathBuf::from(".").join(".screenplay")
    }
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
/// then atomically replaces the destination via `fs::rename`. Prevents truncated `.fdx` files
/// on crash or power loss.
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
        let candidate = path.with_file_name(format!(".{}.{}.{}.{}.tmp", file_name, pid, stamp, attempt));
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
        return Err(format!("Failed to write temp file {}: {}", tmp_path.display(), e));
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

fn cache_doc_and_layout(
    state: &State<'_, AppRuntimeState>,
    doc: &Document,
    layout: &LayoutDocument,
) {
    if let Ok(mut guard) = state.doc.lock() {
        *guard = Some(doc.clone());
    }
    if let Ok(mut lguard) = state.last_layout.lock() {
        *lguard = Some(layout.clone());
    }
}

fn cache_doc(state: &State<'_, AppRuntimeState>, doc: &Document) {
    if let Ok(mut guard) = state.doc.lock() {
        *guard = Some(doc.clone());
    }
}

fn resolve_doc(doc: Option<Document>, state: &State<'_, AppRuntimeState>) -> Result<Document, String> {
    if let Some(d) = doc {
        return Ok(d);
    }
    state
        .doc
        .lock()
        .map_err(|e| e.to_string())?
        .clone()
        .ok_or_else(|| "No active document cached in Rust state".to_string())
}

#[tauri::command]
fn new_document(state: State<'_, AppRuntimeState>) -> DocumentBundle {
    let mut doc = Document::new_us_letter_screenplay();
    doc.refresh_smart_type();
    let layout = paginate(&doc);
    cache_doc_and_layout(&state, &doc, &layout);
    if let Ok(mut d) = state.dirty.lock() {
        *d = false;
    }
    DocumentBundle {
        document: doc,
        layout,
    }
}

#[tauri::command]
fn paginate_document(mut doc: Document, state: State<'_, AppRuntimeState>) -> DocumentBundle {
    doc.refresh_smart_type();
    let layout = paginate(&doc);
    cache_doc_and_layout(&state, &doc, &layout);
    DocumentBundle {
        document: doc,
        layout,
    }
}

/// Ultra-fast bidirectional delta pagination for live typing on 150+ page scripts:
/// - Request: JS sends ONLY the modified paragraph's runs/type (~100 bytes instead of 850 KB).
/// - Response: Rust computes `diff_layout(prev, next)` and sends ONLY the 1-2 changed pages
///   (~3 KB instead of 600 KB JSON — 99% IPC traffic reduction!).
#[tauri::command]
fn update_paragraph_delta(
    block_index: usize,
    runs: Vec<TextRun>,
    element_type: Option<ElementType>,
    revision_id: Option<u32>,
    state: State<'_, AppRuntimeState>,
) -> Result<LayoutDelta, String> {
    let mut guard = state.doc.lock().map_err(|e| e.to_string())?;
    let doc = guard
        .as_mut()
        .ok_or_else(|| "No active document cached in Rust state".to_string())?;
    let blk = doc
        .blocks
        .get_mut(block_index)
        .ok_or_else(|| format!("Block index {} out of range", block_index))?;
    match blk {
        ContentBlock::Paragraph(p) => {
            p.runs = runs;
            if let Some(et) = element_type {
                p.element_type = et;
            }
            p.revision_id = revision_id;
            if !p.alternates.is_empty() && p.active_alternate < p.alternates.len() {
                p.alternates[p.active_alternate] = p.plain_text();
            }
        }
        ContentBlock::DualDialogue(_) => {
            return Err("Delta update targets DualDialogue block".to_string());
        }
    }
    let next_layout = paginate(doc);
    let mut lguard = state.last_layout.lock().map_err(|e| e.to_string())?;
    let delta = diff_layout(lguard.as_ref(), &next_layout);
    *lguard = Some(next_layout);
    Ok(delta)
}

#[tauri::command]
fn new_document_from_template(
    template_id: String,
    state: State<'_, AppRuntimeState>,
) -> DocumentBundle {
    let mut doc = Document::new_from_template(&template_id);
    doc.refresh_smart_type();
    let layout = paginate(&doc);
    cache_doc_and_layout(&state, &doc, &layout);
    if let Ok(mut d) = state.dirty.lock() {
        *d = false;
    }
    DocumentBundle {
        document: doc,
        layout,
    }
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
    let mut guard = state.doc.lock().map_err(|e| e.to_string())?;
    if let Some(doc) = guard.as_mut() {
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
    Ok(())
}

#[tauri::command]
fn set_scene_color_cmd(
    block_index: usize,
    color: Option<String>,
    state: State<'_, AppRuntimeState>,
) -> Result<(), String> {
    let mut guard = state.doc.lock().map_err(|e| e.to_string())?;
    if let Some(doc) = guard.as_mut() {
        if let Some(ContentBlock::Paragraph(p)) = doc.blocks.get_mut(block_index) {
            let sp = p
                .scene_properties
                .get_or_insert_with(screenplay_core::model::SceneProperties::default);
            sp.color = color;
        }
    }
    Ok(())
}

#[tauri::command]
fn set_paragraph_alternates_cmd(
    block_index: usize,
    alternates: Vec<String>,
    active_alternate: usize,
    state: State<'_, AppRuntimeState>,
) -> Result<(), String> {
    let mut guard = state.doc.lock().map_err(|e| e.to_string())?;
    if let Some(doc) = guard.as_mut() {
        if let Some(ContentBlock::Paragraph(p)) = doc.blocks.get_mut(block_index) {
            p.alternates = alternates;
            p.active_alternate = active_alternate;
        }
    }
    Ok(())
}

#[tauri::command]
fn restore_cached_doc_cmd(
    doc: Document,
    layout: LayoutDocument,
    any_dirty: bool,
    state: State<'_, AppRuntimeState>,
) {
    cache_doc_and_layout(&state, &doc, &layout);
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
            || lower.ends_with(".fountain")
            || lower.ends_with(".pdf")
            || lower.ends_with(".docx")
            || lower.ends_with(".rtf"))
            && PathBuf::from(arg).exists()
    })
}

#[tauri::command]
fn import_docx_file(
    path: String,
    state: State<'_, AppRuntimeState>,
) -> Result<DocumentBundle, String> {
    let bytes = read_bytes_bounded(&path, &["docx"])?;
    let doc = import_docx(&bytes)?;
    let layout = paginate(&doc);
    cache_doc_and_layout(&state, &doc, &layout);
    Ok(DocumentBundle {
        document: doc,
        layout,
    })
}

#[tauri::command]
fn import_rtf_file(
    path: String,
    state: State<'_, AppRuntimeState>,
) -> Result<DocumentBundle, String> {
    let bytes = read_bytes_bounded(&path, &["rtf"])?;
    let doc = import_rtf(&bytes)?;
    let layout = paginate(&doc);
    cache_doc_and_layout(&state, &doc, &layout);
    Ok(DocumentBundle {
        document: doc,
        layout,
    })
}

#[tauri::command]
fn export_breakdown_file(
    path: String,
    doc: Option<Document>,
    format: String,
    state: State<'_, AppRuntimeState>,
) -> Result<usize, String> {
    validate_ipc_path_ext(Path::new(&path), &["csv", "sex", "xml"])?;
    let doc = resolve_doc(doc, &state)?;
    let layout = paginate(&doc);
    let content = if format.eq_ignore_ascii_case("sex") || format.eq_ignore_ascii_case("xml") {
        breakdown_to_movie_magic_sex(&doc, &layout)
    } else {
        breakdown_to_csv(&doc, &layout)
    };
    write_bytes_atomic(Path::new(&path), content.as_bytes())?;
    Ok(content.len())
}

#[tauri::command]
fn import_pdf_file(
    path: String,
    state: State<'_, AppRuntimeState>,
) -> Result<DocumentBundle, String> {
    let bytes = read_bytes_bounded(&path, &["pdf"])?;
    let doc = import_pdf(&bytes)?;
    let layout = paginate(&doc);
    cache_doc_and_layout(&state, &doc, &layout);
    if let Ok(mut d) = state.dirty.lock() {
        *d = true;
    }
    Ok(DocumentBundle {
        document: doc,
        layout,
    })
}

#[tauri::command]
fn open_fdx(path: String, state: State<'_, AppRuntimeState>) -> Result<DocumentBundle, String> {
    let xml = read_text_bounded(&path, &["fdx", "xml"])?;
    let doc = parse_fdx(&xml).map_err(|e| format!("Failed to parse FDX: {}", e))?;
    let layout = paginate(&doc);
    cache_doc_and_layout(&state, &doc, &layout);
    if let Ok(mut d) = state.dirty.lock() {
        *d = false;
    }
    let _ = remember_recent_file(path);
    Ok(DocumentBundle {
        document: doc,
        layout,
    })
}

#[tauri::command]
fn save_fdx(
    path: String,
    doc: Option<Document>,
    state: State<'_, AppRuntimeState>,
) -> Result<(), String> {
    validate_ipc_path_ext(Path::new(&path), &["fdx", "xml"])?;
    let explicit = doc.is_some();
    let doc = resolve_doc(doc, &state)?;
    let xml = serialize_fdx(&doc).map_err(|e| format!("Failed to serialize FDX: {}", e))?;
    write_bytes_atomic(Path::new(&path), xml.as_bytes())?;
    if explicit {
        cache_doc(&state, &doc);
    }
    if let Ok(mut d) = state.dirty.lock() {
        *d = false;
    }
    let _ = remember_recent_file(path);
    Ok(())
}

#[tauri::command]
fn import_fountain_file(
    path: String,
    state: State<'_, AppRuntimeState>,
) -> Result<DocumentBundle, String> {
    let txt = read_text_bounded(&path, &["fountain", "spmd", "txt"])?;
    let doc = import_fountain(&txt);
    let layout = paginate(&doc);
    cache_doc_and_layout(&state, &doc, &layout);
    Ok(DocumentBundle {
        document: doc,
        layout,
    })
}

#[tauri::command]
fn export_fountain_file(
    path: String,
    doc: Option<Document>,
    state: State<'_, AppRuntimeState>,
) -> Result<(), String> {
    validate_ipc_path_ext(Path::new(&path), &["fountain", "spmd", "txt"])?;
    let doc = resolve_doc(doc, &state)?;
    let txt = export_fountain(&doc);
    write_bytes_atomic(Path::new(&path), txt.as_bytes())
}

#[tauri::command]
fn export_pdf_file(
    path: String,
    doc: Option<Document>,
    state: State<'_, AppRuntimeState>,
) -> Result<usize, String> {
    validate_ipc_path_ext(Path::new(&path), &["pdf"])?;
    let doc = resolve_doc(doc, &state)?;
    let bytes = export_pdf(&doc);
    let len = bytes.len();
    write_bytes_atomic(Path::new(&path), &bytes)?;
    Ok(len)
}

#[tauri::command]
fn export_pdf_with_options_file(
    path: String,
    doc: Option<Document>,
    options: PdfExportOptions,
    state: State<'_, AppRuntimeState>,
) -> Result<usize, String> {
    validate_ipc_path_ext(Path::new(&path), &["pdf"])?;
    let used_cache = doc.is_none();
    let doc = resolve_doc(doc, &state)?;
    let layout = if used_cache {
        state
            .last_layout
            .lock()
            .ok()
            .and_then(|g| g.clone())
            .unwrap_or_else(|| paginate(&doc))
    } else {
        paginate(&doc)
    };
    let bytes = export_pdf_with_options(&doc, &layout, &options);
    let len = bytes.len();
    write_bytes_atomic(Path::new(&path), &bytes)?;
    Ok(len)
}

#[tauri::command]
fn get_reports(
    doc: Option<Document>,
    state: State<'_, AppRuntimeState>,
) -> Result<ProductionReports, String> {
    let doc = resolve_doc(doc, &state)?;
    Ok(generate_reports(&doc))
}

#[tauri::command]
fn export_report_csv(
    path: String,
    doc: Option<Document>,
    section: String,
    state: State<'_, AppRuntimeState>,
) -> Result<usize, String> {
    validate_ipc_path_ext(Path::new(&path), &["csv"])?;
    let doc = resolve_doc(doc, &state)?;
    let reports = generate_reports(&doc);
    let csv = reports_to_csv(&reports, &section);
    let len = csv.len();
    write_bytes_atomic(Path::new(&path), csv.as_bytes())?;
    Ok(len)
}

#[tauri::command]
fn compare_with_fdx(
    mut doc: Document,
    baseline_path: String,
    state: State<'_, AppRuntimeState>,
) -> Result<CompareResult, String> {
    let xml = read_text_bounded(&baseline_path, &["fdx", "xml"])?;
    let baseline =
        parse_fdx(&xml).map_err(|e| format!("Failed to parse baseline FDX: {}", e))?;
    let changed_paragraphs = compare_with_previous_draft(&mut doc, &baseline);
    let layout = paginate(&doc);
    let revised_pages = layout.pages.iter().filter(|p| p.has_revisions).count();
    cache_doc_and_layout(&state, &doc, &layout);
    Ok(CompareResult {
        bundle: DocumentBundle {
            document: doc,
            layout,
        },
        changed_paragraphs,
        revised_pages,
    })
}

#[tauri::command]
fn clear_revisions_cmd(
    mut doc: Document,
    state: State<'_, AppRuntimeState>,
) -> DocumentBundle {
    clear_all_revisions(&mut doc);
    let layout = paginate(&doc);
    cache_doc_and_layout(&state, &doc, &layout);
    DocumentBundle {
        document: doc,
        layout,
    }
}

#[tauri::command]
fn toggle_lock_pages(
    mut doc: Document,
    lock: bool,
    state: State<'_, AppRuntimeState>,
) -> DocumentBundle {
    if lock {
        lock_pages(&mut doc);
    } else {
        unlock_pages(&mut doc);
    }
    let layout = paginate(&doc);
    cache_doc_and_layout(&state, &doc, &layout);
    DocumentBundle {
        document: doc,
        layout,
    }
}

#[tauri::command]
fn lock_scene_numbers(
    mut doc: Document,
    state: State<'_, AppRuntimeState>,
) -> DocumentBundle {
    number_and_lock_scenes(&mut doc);
    let layout = paginate(&doc);
    cache_doc_and_layout(&state, &doc, &layout);
    DocumentBundle {
        document: doc,
        layout,
    }
}

#[tauri::command]
fn reorder_scene_cmd(
    mut doc: Document,
    from_scene_ord: usize,
    to_scene_ord: usize,
    state: State<'_, AppRuntimeState>,
) -> ReorderResult {
    let new_block_index = reorder_scene(&mut doc, from_scene_ord, to_scene_ord);
    let layout = paginate(&doc);
    cache_doc_and_layout(&state, &doc, &layout);
    ReorderResult {
        bundle: DocumentBundle {
            document: doc,
            layout,
        },
        new_block_index,
    }
}

#[tauri::command]
fn merge_dual_dialogue_cmd(
    mut doc: Document,
    block_index: usize,
    state: State<'_, AppRuntimeState>,
) -> ReorderResult {
    let new_block_index = merge_into_dual_dialogue(&mut doc, block_index);
    let layout = paginate(&doc);
    cache_doc_and_layout(&state, &doc, &layout);
    ReorderResult {
        bundle: DocumentBundle {
            document: doc,
            layout,
        },
        new_block_index,
    }
}

#[tauri::command]
fn split_dual_dialogue_cmd(
    mut doc: Document,
    block_index: usize,
    state: State<'_, AppRuntimeState>,
) -> ReorderResult {
    let new_block_index = split_dual_dialogue(&mut doc, block_index);
    let layout = paginate(&doc);
    cache_doc_and_layout(&state, &doc, &layout);
    ReorderResult {
        bundle: DocumentBundle {
            document: doc,
            layout,
        },
        new_block_index,
    }
}

#[tauri::command]
fn rename_character_cmd(
    mut doc: Document,
    old_name: String,
    new_name: String,
    also_in_body: bool,
    state: State<'_, AppRuntimeState>,
) -> ReplaceResult {
    let replaced_count = rename_character(&mut doc, &old_name, &new_name, also_in_body);
    let layout = paginate(&doc);
    cache_doc_and_layout(&state, &doc, &layout);
    ReplaceResult {
        bundle: DocumentBundle {
            document: doc,
            layout,
        },
        replaced_count,
    }
}

#[tauri::command]
fn rename_location_cmd(
    mut doc: Document,
    old_loc: String,
    new_loc: String,
    state: State<'_, AppRuntimeState>,
) -> ReplaceResult {
    let replaced_count = rename_location(&mut doc, &old_loc, &new_loc);
    let layout = paginate(&doc);
    cache_doc_and_layout(&state, &doc, &layout);
    ReplaceResult {
        bundle: DocumentBundle {
            document: doc,
            layout,
        },
        replaced_count,
    }
}

#[tauri::command]
fn toggle_omit_scene_cmd(
    mut doc: Document,
    block_index: usize,
    state: State<'_, AppRuntimeState>,
) -> DocumentBundle {
    toggle_omit_scene(&mut doc, block_index);
    let layout = paginate(&doc);
    cache_doc_and_layout(&state, &doc, &layout);
    DocumentBundle {
        document: doc,
        layout,
    }
}

#[tauri::command]
fn replace_all_cmd(
    mut doc: Document,
    needle: String,
    replacement: String,
    case_sensitive: bool,
    state: State<'_, AppRuntimeState>,
) -> ReplaceResult {
    let replaced_count = replace_all_text(&mut doc, &needle, &replacement, case_sensitive);
    let layout = paginate(&doc);
    cache_doc_and_layout(&state, &doc, &layout);
    ReplaceResult {
        bundle: DocumentBundle {
            document: doc,
            layout,
        },
        replaced_count,
    }
}

#[tauri::command]
fn load_user_settings() -> UserSettings {
    let path = settings_json_path();
    let Ok(raw) = fs::read_to_string(path) else {
        return UserSettings::default();
    };
    serde_json::from_str::<UserSettings>(&raw).unwrap_or_default()
}

#[tauri::command]
fn save_user_settings(settings: UserSettings) -> Result<(), String> {
    let json = serde_json::to_string_pretty(&settings).map_err(|e| e.to_string())?;
    write_bytes_atomic(&settings_json_path(), json.as_bytes())
}

#[tauri::command]
fn autosave_backup(
    doc: Option<Document>,
    current_path: Option<String>,
    state: State<'_, AppRuntimeState>,
) -> Result<String, String> {
    let doc = resolve_doc(doc, &state)?;
    let dir = backups_dir();
    fs::create_dir_all(&dir).map_err(|e| format!("Cannot create backups dir: {}", e))?;

    let xml = serialize_fdx(&doc).map_err(|e| format!("Serialize backup failed: {}", e))?;
    let epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    let stem = current_path
        .as_deref()
        .and_then(|p| PathBuf::from(p).file_stem().map(|s| s.to_string_lossy().into_owned()))
        .unwrap_or_else(|| sanitize_filename(&doc.title_page.title));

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
fn generate_calibration_fdx(
    path: String,
    state: State<'_, AppRuntimeState>,
) -> Result<DocumentBundle, String> {
    validate_ipc_path_ext(Path::new(&path), &["fdx", "xml"])?;
    let doc = generate_fd13_calibration_script();
    let xml =
        serialize_fdx(&doc).map_err(|e| format!("Failed to serialize calibration FDX: {}", e))?;
    write_bytes_atomic(Path::new(&path), xml.as_bytes())?;
    let layout = paginate(&doc);
    cache_doc_and_layout(&state, &doc, &layout);
    Ok(DocumentBundle {
        document: doc,
        layout,
    })
}

#[tauri::command]
fn delete_text_range_cmd(
    mut doc: Document,
    start_block: usize,
    start_offset: usize,
    end_block: usize,
    end_offset: usize,
    state: State<'_, AppRuntimeState>,
) -> ReorderResult {
    let focused = delete_text_range(&mut doc, start_block, start_offset, end_block, end_offset);
    let layout = paginate(&doc);
    cache_doc_and_layout(&state, &doc, &layout);
    ReorderResult {
        bundle: DocumentBundle {
            document: doc,
            layout,
        },
        new_block_index: Some(focused),
    }
}

#[tauri::command]
fn spellcheck_languages_cmd() -> Vec<String> {
    spellcheck::supported_languages()
}

#[tauri::command]
fn spellcheck_text_cmd(
    text: String,
    language: String,
    extra_ignore: Vec<String>,
) -> Vec<SpellIssue> {
    let settings = load_user_settings();
    spellcheck::check_text(&text, &language, &settings.custom_dictionary, &extra_ignore, 6)
}

#[tauri::command]
fn spellcheck_document_cmd(doc: Document, language: String) -> Vec<ScriptSpellIssue> {
    let settings = load_user_settings();
    spellcheck::check_document(&doc, &language, &settings.custom_dictionary)
}

#[tauri::command]
fn add_custom_dictionary_word_cmd(word: String) -> Result<Vec<String>, String> {
    let clean = word.trim().to_string();
    if clean.is_empty() {
        return Ok(load_user_settings().custom_dictionary);
    }
    let mut settings = load_user_settings();
    if !settings
        .custom_dictionary
        .iter()
        .any(|w| w.eq_ignore_ascii_case(&clean))
    {
        settings.custom_dictionary.push(clean);
        settings.custom_dictionary.sort_by_key(|w| w.to_lowercase());
        save_user_settings(settings.clone())?;
    }
    Ok(settings.custom_dictionary)
}

#[tauri::command]
fn remove_custom_dictionary_word_cmd(word: String) -> Result<Vec<String>, String> {
    let clean = word.trim();
    let mut settings = load_user_settings();
    settings
        .custom_dictionary
        .retain(|w| !w.eq_ignore_ascii_case(clean));
    save_user_settings(settings.clone())?;
    Ok(settings.custom_dictionary)
}

#[tauri::command]
fn compare_with_fd_pdf(doc: Document, pdf_path: String) -> Result<CalibrationReport, String> {
    let pdf_bytes = read_bytes_bounded(&pdf_path, &["pdf"])?;
    Ok(compare_with_reference_pdf(&doc, &pdf_bytes))
}

#[tauri::command]
fn compute_script_diff_cmd(
    doc: Document,
    baseline_path: String,
) -> Result<ScriptDiffReport, String> {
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
    Ok(compute_script_diff(&doc, &baseline, label))
}

#[tauri::command]
fn export_diff_pdf_cmd(
    doc: Document,
    report: ScriptDiffReport,
    path: String,
    changes_only: bool,
) -> Result<(), String> {
    validate_ipc_path_ext(Path::new(&path), &["pdf"])?;
    let bytes = export_diff_pdf(&doc, &report, changes_only)
        .map_err(|e| format!("Diff PDF export failed: {}", e))?;
    write_bytes_atomic(Path::new(&path), &bytes)
}

#[tauri::command]
fn export_docx_cmd(
    doc: Option<Document>,
    path: String,
    state: State<'_, AppRuntimeState>,
) -> Result<(), String> {
    validate_ipc_path_ext(Path::new(&path), &["docx"])?;
    let doc = resolve_doc(doc, &state)?;
    let bytes = export_docx_bytes(&doc)?;
    write_bytes_atomic(Path::new(&path), &bytes)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(AppRuntimeState::default())
        .plugin(tauri_plugin_dialog::init())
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
            get_startup_file,
            paginate_document,
            update_paragraph_delta,
            update_doc_meta,
            set_scene_color_cmd,
            set_paragraph_alternates_cmd,
            restore_cached_doc_cmd,
            set_dirty_state,
            confirm_close_window,
            open_fdx,
            save_fdx,
            import_fountain_file,
            import_pdf_file,
            import_docx_file,
            import_rtf_file,
            export_fountain_file,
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
            spellcheck_languages_cmd,
            spellcheck_text_cmd,
            spellcheck_document_cmd,
            add_custom_dictionary_word_cmd,
            remove_custom_dictionary_word_cmd,
            toggle_omit_scene_cmd,
            replace_all_cmd,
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
