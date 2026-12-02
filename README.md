# Screenplay Studio

> **Fast, lightweight, open-source cinema screenwriting desktop app built with Rust, Tauri v2, and React.**

[![License: GPL v3](https://img.shields.io/badge/License-GPLv3-blue.svg)](https://www.gnu.org/licenses/gpl-3.0)
[![CI](https://github.com/SimonWIlliams-git/screenplay/actions/workflows/ci.yml/badge.svg)](https://github.com/SimonWIlliams-git/screenplay/actions/workflows/ci.yml)
[![Rust](https://img.shields.io/badge/Core-Rust-orange.svg)](https://www.rust-lang.org/)
[![Tauri v2](https://img.shields.io/badge/Desktop-Tauri%20v2-24C8DB.svg)](https://v2.tauri.app/)

Screenplay is a 100% local, zero-account, **~12 MB** desktop screenwriting studio designed for feature films, TV, stageplays, and production workflows — with deterministic cinema pagination, lossless `.fdx` compatibility, bundled Courier Prime (SIL OFL) Unicode PDF export, and modern Dark/Light Studio UI.

---

## Screenshots

![Screenplay Studio — Cinema Script Editor](docs/screenshots/editor-dark.png)

| Index Cards & Story Outline | Visual 2D Beat Board |
| :---: | :---: |
| ![Index Cards View](docs/screenshots/index-cards.png) | ![Visual 2D Beat Board](docs/screenshots/beat-board.jpg) |

---

## Key Features

### Writing & Cinema Pagination
- **Deterministic Rust Pagination Engine**: Exact US Letter (54 lines/page) & European A4 pagination with `(MORE)` / `(CONT'D)`, orphan/widow scene protection, element line spacing (`1.0` / `1.5` / `2.0` for Multi-Cam Sitcoms), sentence-boundary dialogue splitting, **incremental scene-boundary checkpoints**, and **Locked Pages (`42A` / `42B`)** & **Locked A-Scenes**.
- **In-Place Format Template Switching**: Switch an open screenplay instantly between **Feature Film (US / A4)**, **1-Hour TV Drama**, **Multi-Cam Sitcom**, **Stageplay**, **Comic**, and **2-Col A/V** without losing a single line of text, notes, or beats (fully undoable with `Ctrl+Z`).
- **Fluid Word-Processor Editing**: Direct on-page typing, live inline **Bold / Italic / Underline**, custom act-break elements (`New Act` / `End of Act`), continuous **mouse & keyboard (`Shift + Arrows`)** cross-paragraph selection, Rust multi-line smart screenplay paste, Rust full-text search (`Ctrl+F`), and SmartType autocomplete.
- **Multi-Document Tabs & Rust Undo/Redo**: Open and work on multiple screenplays simultaneously (`Ctrl+T`, `Ctrl+W`, `Ctrl+Tab`) with per-tab Undo/Redo history stored directly inside Rust `TabCache` and per-tab unsaved-change protection.
- **Dual Dialogue**: Direct on-page 2-column editing plus 1-click Merge & Split.
- **Alternate Dialogues**: Save and switch multiple line takes right on any block.
- **Native Cross-Platform Spellcheck**: Built-in **Windows** (`ISpellChecker` COM), **macOS** (`NSSpellChecker` AppKit), and **Linux** (`hunspell` / `aspell`) backends with cinema terminology whitelist, live squiggles, right-click suggestions, and custom dictionary.

### Visual Planning & Revision Tools
- **Pro Beat Board**: Freeform canvas + structural lane presets (**3-Act**, **Save the Cat**, **8 Sequences**), curved SVG arrows connecting beats, canvas zoom, scene sync, and vector `.svg` export.
- **Index Cards & Split View**: Side-by-side `Script + Script`, `Script + Beat Board`, or `Script + Index Cards`.
- **Hierarchical Outline & Bookmarks**: Acts, Sequences, color-coded Scenes, and immutable UUID-anchored Bookmarks.
- **Visual Script Diff (Track Changes)**: Word-level diff comparing `.fdx`, `.fountain`, or `.docx` drafts with red strikethrough deletions, blue underlined insertions, jump-to-block, **Diff PDF export**, and 1-click **Apply as Revisions (`*`)**.
- **Revision Sets, Colored Revision Text & WGA Page Colors**: Manage custom colored revision drafts, render revised text & `*` marks in each revision set's ink color (on screen, in `.fdx`, and in PDF), and export revised-pages-only PDFs or Production Sides (filtered by scene/character).

### Production & Formats
- **Lossless `.fdx` Round-Trip**: Reads and writes standard `.fdx` XML while preserving unknown third-party XML sections verbatim.
- **Embedded TrueType Unicode & Batch Anti-Leak PDF Export**: Pure-Rust TrueType glyph subsetter (`-85%` file size) with full `/ToUnicode` CMap support for Italian, Polish, Greek, Cyrillic, and `€`, plus ultra-fast **Batch Watermarked PDFs** for cast & crew distribution.
- **Multi-Format Import & Export**:
  - Import: `.fdx`, `.fdr` / `.fdt` (legacy Final Draft 5–7), **`.fadein` / `.osf` (Fade In Pro)**, **`.highland` (Highland 2 / Pro)**, `.fountain`, `.docx`, `.rtf`, `.pdf` (including encrypted permission-locked PDFs & PDF 1.5+/1.6+ Object Streams)
  - Export: `.fdx`, `.pdf` (full / revised-only / Production Sides / single & batch anti-leak watermarked), `.docx` (Microsoft Word), `.fountain`, **Production Breakdown CSV** (StudioBinder), **`.sex`** (Movie Magic Scheduling), and Beat Board `.svg`.
- **Studio Dark & Light Themes**: Distraction-free Focus Mode (`F11`), Typewriter scrolling, paper tints (White / Warm / Night), reusable **Custom Format Presets** (including 1-click European A4 startup default), and **6 UI languages** (**English, Italiano, Español, Français, Deutsch, Português**) with OS locale auto-detection.

---

## Download

Pre-built installers for **Windows (`.exe` / `.msi`), macOS (`.dmg`), and Linux (`.AppImage` / `.deb` / `.rpm`)** are published automatically on the **[Releases](https://github.com/SimonWIlliams-git/screenplay/releases)** page.

- **Built-in 1-Click Auto-Updater**: Screenplay checks GitHub Releases silently in the background (offline-safe, zero telemetry) and lets you download, cryptographically verify (Ed25519), install, and restart in 1 click directly from inside the app (`File → Check for Updates...` or `Ctrl+K`).

> **Note on Windows SmartScreen / macOS Gatekeeper**: Because this is a community-maintained open-source project without a paid code-signing certificate, Windows or macOS may display an "unrecognized app" warning on first launch. All release binaries are built transparently from this source code via GitHub Actions.

---

## Development Setup

### Prerequisites
- [Rust](https://rustup.rs/) (stable toolchain)
- [Node.js](https://nodejs.org/) (v20 or v22+)
- Tauri v2 OS prerequisites ([see Tauri docs](https://v2.tauri.app/start/prerequisites/))

### Run in Development Mode
```bash
npm install
npm run tauri dev
```

### Run Tests & Checks
```bash
# Rust workspace unit tests (screenplay-core + src-tauri)
cargo test --workspace

# Rust static analysis (zero warnings)
cargo clippy --workspace --all-targets -- -D warnings

# Frontend unit tests (richRuns, screenplay parser, LayoutDelta, Shift+Arrow, i18n)
npm test

# Frontend TypeScript & Vite production build
npm run build
```

### Build Release Installer
```bash
npm run tauri build
```

---

## Project Architecture

```text
Screenplay/
├── crates/screenplay-core/   # Pure-Rust engine (FDX/FDR/PDF/DOCX/RTF/Fountain, checkpoint paginator, PDF/TTF subsetter, Beat SVG, diff, reports)
├── src-tauri/                # Tauri v2 desktop bridge, Rust TabCache & Undo/Redo, native Windows/macOS/Linux spellcheck
├── src/                      # React + TypeScript Studio UI (modular editor, Beat Board, Index Cards, Split View)
├── tests/                    # Zero-dependency Node unit test suite for frontend logic
└── samples/                  # Original public-domain demo screenplay
```

---

## Roadmap

See [ROADMAP.md](ROADMAP.md) for completed `v0.1.0` / `v0.2.0` milestones and upcoming `v0.3.0` ideas (`screenplay-cli` headless companion and optional code signing).

---

## Contributing

Contributions, bug reports, translations, and feedback from real screenwriters are very welcome! Please read [CONTRIBUTING.md](CONTRIBUTING.md) before opening a Pull Request.

---

## License & Disclaimer

Screenplay is licensed under the **GNU General Public License v3.0 (GPL-3.0-or-later)**. See [LICENSE](LICENSE) for details.

The bundled **Courier Prime** typeface (Copyright 2015 The Courier Prime Project Authors / Quote-Unquote Apps) is licensed under the **SIL Open Font License 1.1** — see [OFL.txt](crates/screenplay-core/assets/fonts/OFL.txt).

*Screenplay is an independent open-source project and is not affiliated with, endorsed by, or sponsored by Final Draft, Cast & Crew, Movie Magic, or StudioBinder. All trademarks belong to their respective owners.*
