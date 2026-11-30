# Changelog

All notable changes to **Screenplay** will be documented in this file.

## [0.1.0] - Initial Open-Source Release

### Added
- **Rust Screenplay Core (`screenplay-core`)**:
  - Deterministic cinema pagination engine (US Letter 54 lines/page & European A4) with `(MORE)` / `(CONT'D)`, orphan protection, sentence-boundary dialogue splitting, Locked Pages (`42A`), and Locked A-Scenes.
  - Lossless `.fdx` XML reader & writer preserving unknown sections verbatim.
  - Pure-Rust PDF exporter with bundled **Courier Prime (SIL OFL)** TrueType Unicode glyph subsetter (`Identity-H` + `/ToUnicode` CMap), watermarks, Production Sides, single-revision export, and WGA colored pages.
  - Pure-Rust Word `.docx` exporter and `.fdr` / `.fdt` (legacy Final Draft 5–7 binary/zlib/UTF-16LE), `.docx`, `.rtf`, `.pdf` (including compact PDF 1.5+/1.6+ Object Streams, top-down CTM transforms, multi-line Title Pages, and repeated running footer stripping), and `.fountain` importers.
  - Industry-standard writing templates (Feature US/A4, **1-Hour TV Drama**, Multi-Cam Sitcom, Stageplay, Comic, 2-Col A/V) with 1-click **in-place format switching** (reformats open scripts instantly without losing text, undoable with `Ctrl+Z`).
  - Word-level Visual Script Diff (Track Changes) engine and Unicode Diff PDF exporter.
  - Production Reports & Script Breakdown exports (StudioBinder `.csv` and Movie Magic `.sex`).
- **Studio Desktop UI (Tauri v2 + React)**:
  - Dark & Light Studio themes, bilingual UI (English / Italian with OS locale auto-detection), bundled Courier Prime typography, Focus Mode (`F11`), Typewriter scrolling, and Paper tints.
  - Direct on-page typing with live inline Bold/Italic/Underline, continuous mouse & keyboard (`Shift + Arrows`) cross-paragraph selection, and right-click context menu.
  - Multi-document tabs (`Ctrl+T`, `Ctrl+W`, `Ctrl+Tab`) with per-tab Undo/Redo and O(1) zero-payload Rust tab switching.
  - Pro Beat Board with structural lanes (3-Act, Save the Cat, 8 Sequences), curved SVG arrows, zoom, and `.svg` export.
  - Split View, Index Cards, Hierarchical Outline (Acts/Sequences), Bookmarks, Alternate Dialogues, SmartType Manager, Dynamic Header/Footer Editor, Element Settings Editor, and native Windows Spellcheck (with persistent STA COM worker).
- **Performance & Hardening**:
  - Async Tauri commands with `spawn_blocking` and shared `Arc<Document>` / `Arc<LayoutDocument>` state, persistent per-block `PaginationWrapCache`, bidirectional Delta IPC, zero-payload Rust mutations/save/autosave/export, `OnceLock` TrueType font cache, crash-safe atomic saves, parser DoS caps, CSV formula neutralization, viewport virtualization, `React.memo` page rendering, `React.lazy` code-splitting, and strict Tauri v2 CSP.
