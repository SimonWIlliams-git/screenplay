# Changelog

All notable changes to **Screenplay** will be documented in this file.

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
