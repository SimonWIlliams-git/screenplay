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

## v0.2.0 — Deeper Rust Core & Cross-Platform Parity (Planned)

- [ ] **Move Undo/Redo Stack into Rust (`TabCache`)**: store delta & structural history inside `screenplay-core` / `src-tauri` to cut WebView RAM usage and eliminate full-document round-trips on `Ctrl+Z` / `Ctrl+Y`
- [ ] **Native Spellcheck for macOS & Linux**: integrate `NSSpellChecker` on macOS and `hunspell` / `enchant` on Linux behind the existing cross-platform `spellcheck.rs` trait
- [ ] **Move Beat Board SVG Exporter into `screenplay-core`**: enable pure-Rust unit testing and CLI/batch SVG export while keeping the frontend thin
- [ ] **Rust Full-Text Search & Multi-Line Paste Engine**: move `Ctrl+F` block matching and smart multi-line screenplay paste / `TextRun` operations into `screenplay-core` for a single source of truth
- [ ] **Modularize `PageEditor.tsx`**: decompose the editor component into focused hooks and sub-components to make UI contributions easier to review
- [ ] **Incremental Checkpoint Pagination**: resume pagination from the page preceding the edited block so 200+ page screenplays paginate in `< 0.5 ms`

---

## v0.3.0 & Future Ideas

- [ ] **CLI Companion (`screenplay-cli`)**: headless `.fdx` → `.pdf` / `.docx` / `.fountain` / breakdown export and pagination verification for production pipelines
- [ ] **Additional UI Translations**: French, Spanish, German, and Portuguese localization in `src/i18n.ts`
- [ ] **Optional Code Signing**: signed macOS notarization and Windows Authenticode builds if sponsored by the community
- [ ] **Export Presets & Custom Templates**: user-saved format presets (BBC TV, Stageplay, Graphic Novel, Multi-Cam Sitcom)
