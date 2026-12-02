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

## v0.3.0 & Future Ideas

- [ ] **CLI Companion (`screenplay-cli`)**: headless `.fdx` → `.pdf` / `.docx` / `.fountain` / breakdown export and pagination verification for production pipelines
- [ ] **Optional Code Signing**: signed macOS notarization and Windows Authenticode builds if sponsored by the community
