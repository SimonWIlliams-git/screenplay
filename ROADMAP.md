# Screenplay Roadmap

This roadmap tracks completed foundations and upcoming priorities for **Screenplay**. Community suggestions and Pull Requests are always welcome — see [CONTRIBUTING.md](CONTRIBUTING.md) and the open [Milestones](https://github.com/SimonWIlliams-git/screenplay/milestones).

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

## v0.2.0 — Deeper Rust Core & Cross-Platform Parity (Completed)

- [x] **Move Undo/Redo Stack into Rust (`TabCache`)**: delta, metadata & `Arc<Document>` structural history live inside `src-tauri` `TabCache` with 650ms typing coalescing and zero full-document JS snapshots
- [x] **Native Spellcheck for macOS & Linux**: integrated native AppKit `NSSpellChecker` on macOS and persistent pipe-mode `hunspell` / `aspell` worker on Linux alongside the Windows STA COM backend in `spellcheck.rs`
- [x] **Move Beat Board SVG Exporter into `screenplay-core`**: pure-Rust `beat_svg.rs` with full XML escaping, template lanes, Bézier arrows, and unit tests
- [x] **Rust Full-Text Search & Multi-Line Paste Engine**: `search_blocks`, `parse_multiline_paste`, `paste_screenplay_text`, and UTF-16-safe `toggle_run_style_utf16` implemented in `screenplay-core::ops`
- [x] **Modularize `PageEditor.tsx`**: decomposed into focused hooks (`useCrossSelection.ts`, `useSmartType.ts`) and `EditorFormatStrip.tsx`
- [x] **Incremental Checkpoint Pagination**: scene-boundary `PaginationCheckpoint` snapshots inside `PaginationWrapCache` skip untouched leading pages with guaranteed bit-for-bit parity

---

## v0.3.0 & Future Ideas

- [ ] **CLI Companion (`screenplay-cli`)**: headless `.fdx` → `.pdf` / `.docx` / `.fountain` / breakdown export and pagination verification for production pipelines
- [ ] **Additional UI Translations**: French, Spanish, German, and Portuguese localization in `src/i18n.ts`
- [ ] **Optional Code Signing**: signed macOS notarization and Windows Authenticode builds if sponsored by the community
- [ ] **Export Presets & Custom Templates**: user-saved format presets (BBC TV, Stageplay, Graphic Novel, Multi-Cam Sitcom)
