# Screenplay Roadmap

This roadmap tracks completed foundations and upcoming priorities for **Screenplay**. Community suggestions and Pull Requests are always welcome — see [CONTRIBUTING.md](CONTRIBUTING.md).

---

## v0.1.0 — Initial Open-Source Release (Completed)

- [x] Deterministic Rust cinema pagination engine (US Letter 54 lines/page & A4, `(MORE)` / `(CONT'D)`, orphan protection, Locked Pages `42A`, Locked A-Scenes)
- [x] Lossless `.fdx` XML round-trip preserving unknown third-party sections verbatim
- [x] Pure-Rust PDF exporter with bundled **Courier Prime (SIL OFL 1.1)** Unicode glyph subsetter (`Identity-H` + `/ToUnicode` CMap), watermarks, Production Sides, single-revision export, and WGA colored pages
- [x] Multi-format importers (`.fdx`, `.fountain`, `.docx`, `.rtf`, `.pdf` including compact PDF 1.5+/1.6+ Object Streams & top-down CTM) and exporters (`.fdx`, `.pdf`, `.docx`, `.fountain`, StudioBinder `.csv`, Movie Magic `.sex`, Beat Board `.svg`)
- [x] Visual Script Diff (Track Changes) with Diff PDF export and 1-click Apply as Revisions
- [x] Studio Dark & Light UI, Multi-Document Tabs, Pro Beat Board, Index Cards, Split View, Hierarchical Outline, Bookmarks, Alternate Dialogues, and native Windows Spellcheck (persistent STA COM worker)
- [x] Performance & security hardening: async Tauri commands (`spawn_blocking` + `Arc`), `PaginationWrapCache`, O(1) zero-payload Rust tab cache, bidirectional Delta IPC, atomic saves, parser DoS caps, CSV injection protection, and strict CSP
- [x] Automated cross-platform CI & release installers for Windows (`.exe` / `.msi`), macOS (Apple Silicon & Intel `.dmg`), and Linux (`.deb` / `.rpm` / `.AppImage`)

---

## v0.2.0 — Production Workflows, Importers, Localization & Engine Optimization (Completed)

- [x] **Move Undo/Redo Stack into Rust (`TabCache`)**: delta, splice-block, metadata & `Arc<Document>` structural history live inside `src-tauri` `TabCache` with 650ms typing coalescing and 200-level delta undo/redo (`undo_delta_cmd` / `redo_delta_cmd`)
- [x] **41-Language Cross-Platform Spellcheck (Native + Pure-Rust Hunspell)**: integrated native Windows STA COM, macOS AppKit `NSSpellChecker`, and Linux `hunspell`/`aspell` alongside a built-in pure-Rust `spellbook` Hunspell engine with a 41-language auto-downloading offline catalog and cached Rust whitelists
- [x] **Keyboard-First Editing & Navigator UX**: full 7-element `Tab`/`Shift+Tab` cycling, keyboard SmartType navigation on empty/non-empty lines, Final Draft–style Element Picker on empty `Enter`, Navigator scene color dropdown popover, and sanitized Parenthetical/SmartType handling
- [x] **Move Beat Board SVG Exporter into `screenplay-core`**: pure-Rust `beat_svg.rs` with full XML escaping, template lanes, Bézier arrows, and unit tests
- [x] **Rust Full-Text Search & Multi-Line Paste Engine**: `search_blocks`, `parse_multiline_paste`, `paste_screenplay_text`, and UTF-16-safe `toggle_run_style_utf16` implemented in `screenplay-core::ops`
- [x] **Modularize `PageEditor.tsx`**: decomposed into focused hooks (`useCrossSelection.ts`, `useSmartType.ts`) and `EditorFormatStrip.tsx`
- [x] **Incremental Checkpoint & Tail-Convergence Pagination**: `Arc<LayoutPage>` + scene-boundary checkpoints (including `scenes_locked`) + suffix/tail convergence achieve ~1.0 ms keystroke latency across 115+ page screenplays with guaranteed bit-for-bit parity
- [x] **Direct `.fadein` / `.osf` & `.highland` Importers**: pure-Rust Fade In Pro and Highland 2/Pro import with upgraded Fountain parsing
- [x] **Additional UI Translations**: Spanish (`es`), French (`fr`), German (`de`), and Portuguese (`pt`) localization in `src/i18n.ts` alongside English & Italian with automatic OS locale detection
- [x] **Custom Format Presets & Persistence**: user-saved format presets (A4, BBC TV, Stageplay, Graphic Novel, Multi-Cam Sitcom) with 1-click startup default & full preference persistence
- [x] **Production Shooting-Script Upgrades**: shared-stream Batch Anti-Leak Watermarked PDFs for Cast/Crew (~23 ms for 100 TTF copies), Colored Revision Text (screen + PDF + `.fdx`), Encrypted PDF import (R2/R3/R4 AES-128), and built-in signed Tauri v2 Auto-Updater

---

## v0.3.0 — Welcome Hub, `screenplay-cli`, Batch Cast Sides & Full-Stack Optimization (Completed)

- [x] **Welcome Hub & Global OS Drag & Drop**: Studio start hub with recent scripts, templates, saved custom presets, auto-backups, and full-window OS Drag & Drop for all 9 supported script formats
- [x] **Headless CLI Companion (`screenplay-cli`)**: Standalone pure-Rust binary (`info`, `export`, `batch-sides`, `batch-pdf`, `diff`, `check`) for production pipelines, CI checks, and automated batch exports, published alongside desktop installers
- [x] **Batch Cast Sides (UI & CLI)**: Shared-stream 1-click generation of per-actor Production Sides PDFs with automatic yellow actor dialogue highlighting, scene filtering, preserved page numbering, and per-actor watermarks
- [x] **Monochrome Studio UI & Unified Color Picker**: Pure monochrome Dark/Light studio aesthetic with an editorial serif wordmark and a unified high-contrast 12-color dropdown (`ColorPickerDropdown`) across Cast Highlighting, Notes, Scenes, Outline, Beat Board, and Revisions
- [x] **Full-Stack Performance & Security Hardening Pass**: `zlib-rs` compression, dirty-block pagination fast-path (including single-paragraph undo/redo), O(1) TrueType ASCII glyph LUT & zero-copy bundled fonts, shared-stream Batch Cast Sides, non-blocking async settings I/O with 300ms debounce, per-document spellcheck caching + concurrent no-redirect atomic dictionary downloads, parser DoS & decompression-bomb budgets (PDF/FDR/FDX), UNC/ADS/symlink path guards, CSP3 hardening, drag-scoped React listeners, stabilized memoized subtrees, and lazy-loaded UI panels (`InspectorPanel`, `SplitViewPane`, `ScriptContextMenu`)

---

## v0.4.0 — Story & Pacing Timeline, Courier Prime Export Fix & Full-Stack Audit Hardening (Completed)

- [x] **Story & Pacing Timeline (NLE-Style)**: Interactive multi-track timeline (`TimelineView.tsx` + pure `timelineUtils.ts`) with cinema eighths clip sizing, Pages/Minutes ruler + 3-Act guides + live playhead, Acts/Sequences/Beats lanes, Dialogue/Action pacing bars, expandable Character Presence tracks with gap detection & cast focus, INT/EXT & Day/Night filters, zoom (`Fit` + `Ctrl+Wheel`), drag-and-drop scene reordering, and inline Scene Inspector + `ColorPickerDropdown` in all 6 languages
- [x] **Courier Prime Preservation in `.docx` & `.fdx` (Issue #6)**: Word exports now emit `Courier Prime` (when selected) across `styles.xml`, `header1.xml`, and `fontTable.xml` (with `Courier New` monospace fallback), and `.fdx` round-trips `FontProfile` cleanly
- [x] **P0/P1/P2/P3 Security, Concurrency & Dependency Hardening**: Full cross-layer hardening across PDF/FDX/Fountain/DOCX/paginator/crypto parsers, DualDialogue spellcheck & UTF-16 `richRuns`, Tauri tab/token concurrency guards, `quick-xml 0.42` + `serde_json` RUSTSEC advisory updates, and stabilized memoized React rendering

---

## v0.5.0 & Future Ideas

- [ ] **Optional Code Signing**: signed macOS notarization and Windows Authenticode builds if sponsored by the community
- [ ] **Real-Time Collaborative Sessions (Local / P2P)**: opt-in encrypted peer-to-peer co-writing sessions without central cloud accounts
- [ ] **Production Stripboard & Shooting Schedule View**: drag-and-drop scene scheduling board linked directly to Breakdown tags and Batch Cast Sides
- [ ] **Complete 6-Language UI Coverage**: move remaining secondary modal labels (`DocumentModals`, `ProductionModals`, `SpellcheckModal`, `UpdateModal`) into `src/i18n.ts` across all 6 languages
