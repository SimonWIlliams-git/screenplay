# Changelog

All notable changes to **Screenplay** will be documented in this file.

## [0.3.0] - Welcome Hub, Per-Character Table Read, `screenplay-cli`, Batch Cast Sides & Full-Stack Optimization

### Added
- **Welcome Hub & Global OS Drag & Drop (`WelcomeHub.tsx`, `App.tsx`)**:
  - Commercial-grade studio startup hub with recent screenplays (extension badges + paths), 1-click access to built-in templates and user-saved Custom Format Presets, auto-backups, and Escape/click-outside dismissal.
  - Full-window OS Drag & Drop via Tauri WebView (`onDragDropEvent`) opening or importing `.fdx`, `.fdr`, `.fdt`, `.fadein`, `.osf`, `.highland`, `.fountain`, `.pdf`, `.docx`, and `.rtf` directly from Explorer/Finder with visual drop feedback and unsaved-change protection.
- **Per-Character Table Read (`TableReadBar.tsx`, `useTableRead.ts`, `tableReadUtils.ts`)**:
  - Built-in Web Speech API script read-through assigning distinct OS voices & pitch profiles to each speaking character plus a dedicated Narrator voice for Action/Scene Headings.
  - Interactive Voice Casting drawer with per-character voice/pitch selection and instant voice preview, playback speed (`0.85×`–`1.5×`), Action and Parenthetical toggles, Dual Dialogue sequencing, omitted-scene skipping, and automatic page/block highlight scrolling.
- **Headless CLI Companion (`crates/screenplay-cli`)**:
  - Standalone pure-Rust binary (`screenplay-cli`) supporting `info [--json]`, `export` (`.pdf`, `.docx`, `.fdx`, `.fountain`, `.csv`, `.sex`, `.svg`), `batch-sides`, `batch-pdf`, and `diff [--pdf]`, built and published for Windows, macOS (Apple Silicon & Intel), and Linux alongside desktop installers.
- **Batch Cast Sides (UI & CLI — `screenplay-core::pdf::export_batch_cast_sides_with`)**:
  - One-click generation of per-actor Production Sides PDFs inside the PDF Export modal and via `screenplay-cli batch-sides`, intersecting optional shooting-day scene filters with each actor's speaking pages, preserving original page numbers, automatically highlighting each actor's own dialogue in yellow, and stamping optional per-actor watermarks.
- **6-Language Localization Coverage**:
  - Localized Welcome Hub, Table Read, Batch Cast Sides, and Drag & Drop overlay across all 6 UI languages (**EN, IT, ES, FR, DE, PT**).

### Performance
- **Rust Core & Compression (`screenplay-core`)**:
  - Switched `flate2` to pure-Rust `zlib-rs` (2×–4× faster deflate/inflate across PDF, `.docx`, `.fadein`, `.highland`, `.fdr`).
  - Added `Copy`/`Eq` on `TextStyle` and `StyledChar`, `Arc<PaginationCheckpoint>`, `paginate_with_cache_dirty` single-block dirty fast-path, `one_shot` mode in `paginate()`, reused pre-wrapped dialogue probes, flattened 1D DP tables in `diff.rs`, and zero-allocation ASCII fast-paths in `ops.rs`.
- **PDF Engine & TrueType Subsetter (`pdf.rs`, `pdf_ttf.rs`, `screenplay-cli`)**:
  - Replaced bundled Courier Prime heap copies with `FontBytes::Static(&'static [u8])`, added O(1) `ascii_gids: [u16; 128]` LUT, replaced `BTreeSet` with bitmap `Vec<bool>` in glyph subsetting, added zero-`core::fmt` hex encoding, and rewrote `export_batch_cast_sides_with` to share pre-compressed page streams and once-subsetted fonts across the entire cast (zero `doc.clone()`, 5×–15× faster).
  - Removed duplicate `refresh_smart_type()` and made pagination lazy in `screenplay-cli`.
- **Tauri Backend & Spellcheck (`src-tauri`)**:
  - Released `Arc<Document>` prior to `spawn_blocking` disk/spellcheck work in `spellcheck_text_cmd` and `save_fdx` (eliminating `Arc::make_mut` full-document clones while typing), skipped redundant `refresh_smart_type()` on coalesced typing, converted settings persistence commands to async off-UI-thread I/O under `SETTINGS_IO_LOCK`, and trimmed background-tab snapshot stacks when more than 2 tabs are open.
  - Added zero-alloc `Cow<'_, str>` normalization, per-document spellcheck & suggestion caches (both `spellbook` and Windows STA COM with batched `PWSTR` draining & `OnceLock` language cache), removed redundant filesystem `stat` checks in `language_catalog`, and parallelized `.aff`/`.dic` dictionary downloads.
- **React Rendering, Paint & Bundle (`src/`)**:
  - Stabilized props and ref-bridged callbacks across `StatusBar`, `StudioHeader`, `Navigator`, `InspectorPanel`, and `PageEditor` so typing bypasses untouched subtrees; gated `useTableRead` and live spellcheck when inactive; scoped `window` mouse/pointer listeners strictly to active drags; created `ResizeObserver` once; lowered virtualization threshold to `> 6` pages; and added an O(1) fast-path in `applyTextEditPreservingStyles`.
  - Code-split `InspectorPanel`, `TableReadBar`, `SplitViewPane`, and `ScriptContextMenu` via `React.lazy` (shrinking eager `index.js` from 395.5 kB to 373.9 kB), removed GPU `backdrop-filter: blur(...)` readbacks and offscreen placeholder `box-shadow`s, and added `font-display: block` + `<link rel="preload">` for Courier Prime.

### Fixed
- **Full-Stack Pre-Release Audit & Cleanup**:
  - Hardened pagination, Unicode abbreviation & sentence-boundary dialogue splits, Production Sides speaker resolution, spellcheck canonicalization & security checks, OS drag-and-drop cleanup, Table Read voice/scroll edge cases, and removed dead legacy Tauri commands (`undo_cmd`, `redo_cmd`, `get_history_state_cmd`, `switch_cached_tab_cmd`) and orphan files.

## [0.2.0] - Production Upgrades, Importers, Localization & Engine Optimization

### Added
- **Direct `.fadein` / `.osf` & `.highland` Importers (`screenplay-core::osf_highland_import`)**:
  - Imports **Fade In Pro** (`.fadein` ZIP containers and plain `.osf` XML) preserving title page metadata, scene numbers, notes, revisions, synopses, inline formatting, and two-column/single-flag Dual Dialogue.
  - Imports **Highland 2 / Pro** (`.highland` ZIP containers) via an upgraded Fountain parser supporting inline boneyards, notes, lyric/centered lines, dual dialogue, and multi-line title page metadata.
- **Batch Anti-Leak Watermarked PDFs & Colored Revision Text (`screenplay-core::pdf`)**:
  - Export up to 500 individually watermarked PDFs for cast, producers, and crew in a single batch (`CONFIDENTIAL — {NAME}` + optional date stamp) with sanitized, deduplicated filenames and shared pagination.
  - Optional colored ink for revised lines and right-margin revision marks (`*`) both on-screen (with contrast-safe Night paper lifting) and in exported PDFs / `.fdx`.
- **Reusable Custom Format Presets & Extended Preference Persistence**:
  - Save any document's page layout, paper size (e.g. European A4), margins, element settings, and header/footer as a named **Custom Format Preset**, set any built-in or custom preset as the 1-click startup default, and persist UI theme, language, navigator/inspector/tag preferences, and PDF export defaults across restarts.
- **6 UI Languages with OS Locale Auto-Detection (`src/i18n.ts`)**:
  - Added full **Spanish (`es`)**, **French (`fr`)**, **German (`de`)**, and **Portuguese (`pt`)** translations alongside English and Italian.
- **Built-In Signed Auto-Updater (Tauri v2 Updater)**:
  - Offline-safe background update check against GitHub Releases with Ed25519 signature verification, download progress UI, and 1-click install & restart.
- **41-Language Pure-Rust Hunspell Spellchecker (`spellbook`)**:
  - Added a built-in pure-Rust Hunspell engine alongside native OS spellchecking with a 41-language catalog (grouped by *Ready / installed* vs *Auto-download* with human-readable names), automatic one-time download to local offline storage, and screenplay-aware ALL-CAPS, Romance elision, hyphenated compound, and UTF-16 offset handling.
- **Keyboard-First Screenwriting Flow & Navigator Color Popover**:
  - `Tab` / `Shift+Tab` now cleanly cycles all 7 screenplay elements without trapping between Parenthetical and Dialogue; `↑`/`↓` + `Enter` selects SmartType suggestions on empty and non-empty lines; pressing `Enter` on an empty line opens a Final Draft–style keyboard **Element Picker** (`↑↓`, `Tab`, single-letter shortcuts `S/A/C/P/D/T/H/G`, `Esc`).
  - Scene color selector in the Navigator now opens a positioned color popover menu (8 named colors + *No color*) instead of click-cycling.

### Performance
- **Rust Pagination Engine (`screenplay-core::paginator`)**:
  - Switched `LayoutDocument.pages`, `LayoutDelta.changed_pages`, and `PaginationWrapCache` to `Arc<LayoutPage>` with `Arc::ptr_eq` diff short-circuiting and `Arc<Vec<WrappedLine>>` wrap hits.
  - Added **suffix/tail convergence** and O(1) unchanged fast-path, unlocked incremental checkpoints (up to 256) when `scenes_locked == true`, eliminated per-keystroke `format!("{:?}")` heap allocations, and optimized `refresh_smart_type` & `resolve_block_index`.
  - Live typing on a 115-page feature screenplay now repaginates + diffs in **~1.0 ms** regardless of position (Page 1, Page 60, or Page 115).
- **Shared-Stream Batch Watermarked PDFs (`screenplay-core::pdf`)**:
  - Pre-compresses page bodies, WGA page-color rects, and embedded TrueType font subsets **once** per batch and composes per-recipient PDFs via `/Contents [bg? wm_id body_id]` streaming directly to disk (~83× faster: 100 TTF-embedded 115-page copies in **~23 ms** at constant memory).
- **Structural & Undo/Redo Delta IPC (`src-tauri`)**:
  - Added `splice_blocks_delta_cmd`, `undo_delta_cmd`, `redo_delta_cmd`, and `switch_cached_tab_with_history_cmd` so Enter, Split, Backspace, Delete, Page Break, Notes, Dual Dialogue, and `Ctrl+Z`/`Ctrl+Y` transmit ~200 B–3 KB deltas instead of full 2–4 MB bundles and preserve 200 undo levels.
  - Added `edit_revision` autosave skip + early `Arc<Document>` drop before disk fsync, cached Rust spellcheck whitelist (`Arc<HashSet<String>>`) + zero-copy UTF-16 buffer reuse on Windows, async `list_recent_files` / `list_backups` / `spellcheck_available_cmd`, and leaner release build profile (`crate-type = ["rlib"]`, `panic = "abort"`).
- **React Frontend Rendering (`src/`)**:
  - Made `flatVisualLines` lazy with O(log N) binary search, O(log P) `activeAnchor` lookup, rAF-gated viewport scroll & drag selection, `contain: layout style` on `.page-sheet`, simplified unstyled line spans, memoized `InspectorPanel`/`SplitViewPane`/`PageLinesLayer` props with `useDeferredValue`, progressive rendering in `SplitViewPane` and `DiffViewerModal`, and debounced `BeatBoardView` metadata sync.

### Fixed
- Removed automatic `"()"` text injection when switching to `Parenthetical` (now shown as a clean visual placeholder only) and sanitized `refresh_smart_type` so stray parentheses never pollute SmartType character/location lists.
- Hardened edge cases discovered in a full-stack audit across pagination (A-page alpha suffixes, `LockedPages` unlock serialization, sentence-split lookahead, `scenes_locked` A-scene numbering), `.fdx`/`.fountain`/`.docx`/`.pdf` importers & exporters, `rename_character` word boundaries, UTF-16 inline run styling, undo snapshot eviction integrity, cross-tab dirty guards, and React modal/editor synchronization.

## [0.1.1] - Encrypted PDF Import Fix

### Fixed
- **Encrypted Screenplay PDF Import (`screenplay-core`)**:
  - Added pure-Rust PDF Standard Security Handler decryption (`V=1/R=2` 40-bit RC4, `V=2/R=3` 40–128-bit RC4, and `V=4/R=4` 128-bit RC4 & **AES-128-CBC**) with zero new external dependencies, automatically decrypting distributed screenplay PDFs protected with an empty user password (owner-password permission restrictions).
  - Resolved indirect `/Length N 0 R` stream references before decryption and decrypted PDF 1.5+ `/ObjStm` object streams prior to unpacking.
  - Added clear diagnostic error messaging (`"This PDF is password-protected and requires a password to open."`) for PDFs requiring a non-empty user password.
  - Normalized legacy single-bold-font PDFs (e.g., `CourierNew,Bold` across 100% of fragments) so body text imports at normal weight instead of bolding every paragraph.

## [0.1.0] - Initial Open-Source Release

### Added
- **Rust Screenplay Core (`screenplay-core`)**:
  - Deterministic cinema pagination engine (US Letter 54 lines/page & European A4) with `(MORE)` / `(CONT'D)`, orphan protection, element line spacing (`1.0` / `1.5` / `2.0`), sentence-boundary dialogue splitting, **incremental scene-boundary checkpoints**, Locked Pages (`42A`), and Locked A-Scenes.
  - Lossless `.fdx` XML reader & writer preserving unknown sections verbatim.
  - Pure-Rust PDF exporter with bundled **Courier Prime (SIL OFL)** TrueType Unicode glyph subsetter (`Identity-H` + `/ToUnicode` CMap), watermarks, Production Sides, single-revision export, and WGA colored pages.
  - Pure-Rust Word `.docx` exporter, Beat Board `.svg` exporter, and `.fdr` / `.fdt` (legacy Final Draft 5–7 binary/zlib/UTF-16LE), `.docx`, `.rtf`, `.pdf` (including compact PDF 1.5+/1.6+ Object Streams, top-down CTM transforms, multi-line Title Pages, and repeated running footer stripping), and `.fountain` importers.
  - Industry-standard writing templates (Feature US/A4, **1-Hour TV Drama**, Multi-Cam Sitcom, Stageplay, Comic, 2-Col A/V) with 1-click **in-place format switching** (reformats open scripts instantly without losing text, notes, or beats, undoable with `Ctrl+Z`) and full UI support for custom elements (`New Act` / `End of Act`).
  - Rust full-text block search (`Ctrl+F`), smart multi-line screenplay clipboard parser/paste, word-level Visual Script Diff (Track Changes) engine, and Unicode Diff PDF exporter.
  - Production Reports & Script Breakdown exports (StudioBinder `.csv` and Movie Magic `.sex`).
- **Studio Desktop UI & Native OS Integration (Tauri v2 + React)**:
  - Dark & Light Studio themes, bilingual UI (English / Italian with OS locale auto-detection), bundled Courier Prime typography, Focus Mode (`F11`), Typewriter scrolling, and Paper tints.
  - Direct on-page typing with live inline Bold/Italic/Underline matching element styles & spacing, continuous mouse & keyboard (`Shift + Arrows`) cross-paragraph selection, and right-click context menu.
  - Multi-document tabs (`Ctrl+T`, `Ctrl+W`, `Ctrl+Tab`) with **Rust-backed per-tab Undo/Redo history** (`TabCache`), per-tab dirty tracking, and O(1) zero-payload Rust tab switching.
  - **Native Cross-Platform Spellcheck**: Windows (`ISpellChecker` COM STA worker), macOS (`NSSpellChecker` AppKit FFI), and Linux (`hunspell` / `aspell` persistent pipe worker) with cinema whitelist and custom dictionary.
  - Pro Beat Board with structural lanes (3-Act, Save the Cat, 8 Sequences), curved SVG arrows, zoom, and pure-Rust `.svg` export.
  - Split View, Index Cards, Hierarchical Outline (Acts/Sequences), Bookmarks, Alternate Dialogues, SmartType Manager, Dynamic Header/Footer Editor, and Element Settings Editor.
- **Performance & Security Hardening**:
  - Async Tauri commands with `spawn_blocking` and shared `Arc<Document>` / `Arc<LayoutDocument>` state, persistent per-block `PaginationWrapCache` + incremental scene checkpoints, bidirectional Delta IPC, zero-payload Rust mutations/save/autosave/export, `OnceLock` TrueType font cache, crash-safe atomic saves, parser DoS & decompression-bomb caps, dictionary flag validation, CSV formula neutralization, viewport virtualization, `React.memo` page rendering, `React.lazy` code-splitting, minimal Tauri v2 capabilities, and strict CSP.
