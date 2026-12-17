# Screenplay Studio

> **Fast, lightweight, open-source cinema screenwriting desktop app & headless CLI built with Rust, Tauri v2, and React.**

[![Release](https://img.shields.io/github/v/release/SimonWIlliams-git/screenplay?label=Release)](https://github.com/SimonWIlliams-git/screenplay/releases)
[![License: GPL v3](https://img.shields.io/badge/License-GPLv3-blue.svg)](https://www.gnu.org/licenses/gpl-3.0)
[![CI](https://img.shields.io/github/actions/workflow/status/SimonWIlliams-git/screenplay/ci.yml?label=CI)](https://github.com/SimonWIlliams-git/screenplay/actions/workflows/ci.yml)
[![Rust](https://img.shields.io/badge/Core-Rust-orange.svg)](https://www.rust-lang.org/)
[![Tauri v2](https://img.shields.io/badge/Desktop-Tauri%20v2-24C8DB.svg)](https://v2.tauri.app/)

Screenplay is a local-first, zero-account, **~3.4–4.7 MB** desktop screenwriting studio — paired with the **~0.8 MB `screenplay-cli`** pure-Rust headless pipeline tool — designed for feature films, TV, stageplays, and production workflows. It delivers **~1 ms** deterministic Rust cinema pagination, lossless `.fdx` compatibility, bundled Courier Prime (SIL OFL) Unicode PDF export, **Batch Cast Sides**, a **Welcome Hub with OS Drag & Drop**, a **41-language** spellchecker, and a pure monochrome Dark/Light Studio UI in **6 languages**.

---

## Screenshots

![Screenplay Studio — Monochrome Dark Editor](docs/screenshots/editor-dark.png)

![Screenplay Studio — Story & Pacing Timeline (NLE-Style)](docs/screenshots/timeline-dark.png)

| Visual 2D Beat Board (3-Act Structure) | Monochrome Light Mode |
| :---: | :---: |
| ![Visual 2D Beat Board](docs/screenshots/beat-board.png) | ![Screenplay Studio Light Mode](docs/screenshots/editor-light.png) |

---

## Key Features

### Studio Experience
- **Welcome Hub & Global OS Drag & Drop**: Studio startup hub with recent screenplays (extension badges + folders), 1-click access to built-in templates and your saved Custom Format Presets, auto-backups, and full-window OS Drag & Drop for `.fdx`, `.fdr`, `.fadein`, `.osf`, `.highland`, `.fountain`, `.pdf`, `.docx`, and `.rtf`.
- **Monochrome Studio Dark & Light Themes & Full Preference Persistence**: Distraction-free monochrome studio chrome with an editorial serif wordmark (reserving vivid color exclusively for functional script color-coding via a unified high-contrast **12-color dropdown**), Focus Mode (`F11`), Typewriter scrolling, paper tints (White / Warm / Night), persistent startup preferences (UI language, spellcheck language, default template/A4 preset, theme, panels, PDF defaults), and **6 UI languages** (**English, Italiano, Español, Français, Deutsch, Português**) with OS locale auto-detection.

### Writing & Cinema Pagination
- **Deterministic Rust Pagination Engine (~1 ms live typing on 115-page scripts)**: Exact US Letter (54 lines/page) & European A4 pagination with `(MORE)` / `(CONT'D)`, orphan/widow scene protection, element line spacing (`1.0` / `1.5` / `2.0` for Multi-Cam Sitcoms), sentence-boundary dialogue splitting, **`Arc<LayoutPage>` incremental scene-boundary checkpoints + dirty-block fast-path + suffix/tail convergence**, and **Locked Pages (`42A` / `42B`)** & **Locked A-Scenes**.
- **Keyboard-First Screenwriting Flow**: Direct on-page typing with live inline **Bold / Italic / Underline**, `Tab` / `Shift+Tab` cycling across all 7 screenplay elements without trapping, `↑` / `↓` + `Enter` SmartType autocomplete on both empty and non-empty lines, Final Draft–style **Element Picker** on `Enter` in an empty line (`S/A/C/P/D/T/H/G`), custom act-break elements (`New Act` / `End of Act`), continuous **mouse & keyboard (`Shift + Arrows`)** cross-paragraph selection, Rust multi-line smart screenplay paste, and Rust full-text search (`Ctrl+F`).
- **In-Place Format Template Switching & Custom Presets**: Switch an open screenplay instantly between **Feature Film (US / A4)**, **1-Hour TV Drama**, **Multi-Cam Sitcom**, **Stageplay**, **Comic**, and **2-Col A/V** without losing text, notes, or beats (fully undoable with `Ctrl+Z`). Save any custom layout as a named **Custom Format Preset** and set it as your 1-click startup default.
- **Multi-Document Tabs & 200-Level Rust Undo/Redo**: Work on multiple screenplays simultaneously (`Ctrl+T`, `Ctrl+W`, `Ctrl+Tab`) with per-tab delta Undo/Redo history stored directly inside Rust `TabCache`, O(1) tab switching, and per-tab unsaved-change protection.
- **Dual Dialogue & Alternate Dialogues**: Direct on-page 2-column Dual Dialogue editing (with 1-click Merge & Split) and multiple saved line takes right on any block.
- **41-Language Cross-Platform Spellcheck**: Combines native OS backends (**Windows** `ISpellChecker` COM, **macOS** `NSSpellChecker` AppKit, **Linux** `hunspell`/`aspell`) with a built-in pure-Rust **Hunspell (`spellbook`)** engine covering **41 languages** with concurrent 1-click dictionary download for permanent offline use, per-document caching, screenplay terminology & character/location whitelisting, ALL-CAPS / Romance elision handling, live squiggles, right-click suggestions, and a custom dictionary.

### Visual Planning & Revision Tools
- **Story & Pacing Timeline (NLE-Style)**: Interactive multi-track timeline with proportional scene clips measured in exact cinema eighths (`1/8`–`8/8`), adaptive Pages / Runtime ruler with toggleable 3-Act structural guides (25% / 50% Midpoint / 75%) and live playhead, Acts & Sequences span bands, scene-linked Beats lane, per-scene Dialogue/Action pacing micro-bars, expandable Character Presence tracks with cast-focus filtering & longest-gap pacing diagnostics, zoom (`Fit` + `Ctrl+Wheel`), INT/EXT & Day/Night filters, drag-and-drop scene reordering, and an inline Scene Inspector with `ColorPickerDropdown`.
- **Pro Beat Board**: Freeform canvas + structural lane presets (**3-Act**, **Save the Cat**, **8 Sequences**), curved SVG arrows connecting beats, canvas zoom, scene sync, and pure-Rust vector `.svg` export.
- **Index Cards & Split View**: Side-by-side `Script + Script`, `Script + Beat Board`, or `Script + Index Cards`.
- **Hierarchical Outline, Cast Highlighting & Bookmarks**: Acts, Sequences, color-coded Scenes, Cast Dialogue Highlighting, Notes, Beat Board cards, and Revision colors — all powered by a unified high-contrast color dropdown — plus immutable UUID-anchored Bookmarks.
- **Visual Script Diff (Track Changes)**: Word-level diff comparing `.fdx`, `.fountain`, or `.docx` drafts with red strikethrough deletions, blue underlined insertions, jump-to-block, **Diff PDF export**, and 1-click **Apply as Revisions (`*`)**.
- **Revision Sets, Colored Revision Text & WGA Page Colors**: Manage custom colored revision drafts, render revised text & `*` marks in each revision set's ink color (on screen, in `.fdx`, and in PDF), and export revised-pages-only PDFs or Production Sides.

### Production, Batch Cast Sides & `screenplay-cli`
- **Lossless `.fdx` Round-Trip**: Reads and writes standard `.fdx` XML while preserving unknown third-party XML sections verbatim.
- **Batch Cast Sides & Ultra-Fast Batch Anti-Leak PDFs**:
  - **Batch Cast Sides (UI & CLI)**: Generate one ready-to-print Production Sides PDF per speaking cast member in a single pass — sharing pre-compressed base page streams and subsetted TrueType fonts (`zlib-rs`), preserving original page numbers, filtering by shooting-day scenes, automatically highlighting each actor's own dialogue in yellow, and stamping per-actor watermarks.
  - **Batch Watermarked PDFs**: Up to 500 individually watermarked cast/crew copies with shared-stream PDF composition (~23 ms for 100 TTF-embedded 115-page PDFs).
  - **Embedded TrueType Unicode PDF Engine**: Pure-Rust TrueType glyph subsetter (`-85%` file size) with O(1) ASCII glyph lookup and `/ToUnicode` CMap support for Italian, Polish, Greek, Cyrillic, and `€`.
- **Headless `screenplay-cli` Companion**: Scriptable pure-Rust CLI for production pipelines, CI checks, and batch exports:
  ```bash
  screenplay-cli info script.fdx --json
  screenplay-cli export script.fdx -o script.pdf --unicode-font --color-revisions
  screenplay-cli batch-sides script.fdx --out-dir ./sides --scenes "1,4,12-15" --watermark-template "SIDES — {NAME}"
  screenplay-cli batch-pdf script.fdx --out-dir ./watermarked --recipients cast.txt --date 2026-12-03
  screenplay-cli diff draft_v1.fdx draft_v2.fdx -o diff.pdf
  screenplay-cli check script.fdx --json
  ```
- **Multi-Format Import & Export**:
  - **Import**: `.fdx`, `.fdr` / `.fdt` (legacy Final Draft 5–7), **`.fadein` / `.osf` (Fade In Pro)**, **`.highland` (Highland 2 / Pro)**, `.fountain`, `.docx`, `.rtf`, `.pdf` (including encrypted permission-locked R2/R3/R4 AES-128 PDFs & PDF 1.5+/1.6+ Object Streams)
  - **Export**: `.fdx`, `.pdf` (full / revised-only / Production Sides / Batch Cast Sides / Batch Anti-Leak watermarked), `.docx` (Microsoft Word), `.fountain`, **Production Breakdown CSV** (StudioBinder), **`.sex`** (Movie Magic Scheduling), and Beat Board `.svg`.

---

## Download

Pre-built native desktop installers and standalone **`screenplay-cli`** binaries are published on the **[Releases](https://github.com/SimonWIlliams-git/screenplay/releases)** page:

| Operating System | Recommended Installer | Typical Size | Alternative / CLI |
| :--- | :--- | :---: | :--- |
| **Windows (64-bit)** | `Screenplay_*_x64-setup.exe` *(NSIS)* | **~3.4 MB** | `.msi` (~4.7 MB) · `screenplay-cli-windows-x64.zip` (~0.8 MB) |
| **macOS (Apple Silicon)** | `Screenplay_*_aarch64.dmg` | **~4.2 MB** | `screenplay-cli-macos-aarch64.tar.gz` (~0.8 MB) |
| **macOS (Intel)** | `Screenplay_*_x64.dmg` | **~4.6 MB** | `screenplay-cli-macos-x64.tar.gz` (~0.8 MB) |
| **Linux (Ubuntu / Debian)** | `Screenplay_*_amd64.deb` | **~4.7 MB** | `.AppImage` · `screenplay-cli-linux-x64.tar.gz` (~0.8 MB) |
| **Linux (Fedora / RHEL / openSUSE)** | `Screenplay-*-1.x86_64.rpm` | **~4.7 MB** | `.AppImage` · `screenplay-cli-linux-x64.tar.gz` (~0.8 MB) |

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

### Build or Run `screenplay-cli`
```bash
cargo run -p screenplay-cli -- info samples/demo_screenplay.fdx
cargo build --release -p screenplay-cli
```

### Run Tests & Checks
```bash
# Rust workspace unit tests (screenplay-core + screenplay-cli + src-tauri)
cargo test --workspace

# Rust static analysis (zero warnings across all targets)
cargo clippy --workspace --all-targets -- -D warnings

# Frontend unit tests (richRuns, screenplay parser, LayoutDelta, Shift+Arrow, Tab cycling, i18n: 10 tests)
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
├── crates/screenplay-core/   # Pure-Rust engine (FDX/FDR/FadeIn/Highland/PDF/DOCX/RTF/Fountain, checkpoint paginator, PDF/TTF subsetter, Batch Cast Sides, Beat SVG, diff, reports)
├── crates/screenplay-cli/    # Standalone headless CLI companion (info, export, batch-sides, batch-pdf, diff, check)
├── src-tauri/                # Tauri v2 desktop bridge, Rust TabCache & 200-level delta Undo/Redo, 41-language native + pure-Rust Hunspell spellcheck, signed auto-updater
├── src/                      # React + TypeScript Studio UI (Welcome Hub, modular editor, Beat Board, Index Cards, Split View, 6 UI languages)
├── tests/                    # Zero-dependency Node unit test suite for frontend logic
└── samples/                  # Original public-domain demo screenplay
```

---

## Roadmap

See [ROADMAP.md](ROADMAP.md) for completed `v0.1.0` / `v0.2.0` / `v0.3.0` / `v0.4.0` milestones and upcoming `v0.5.0` ideas.

---

## Contributing

Contributions, bug reports, translations, and feedback from real screenwriters are very welcome! Please read [CONTRIBUTING.md](CONTRIBUTING.md) before opening a Pull Request.

---

## License & Disclaimer

Screenplay is licensed under the **GNU General Public License v3.0 (GPL-3.0-or-later)**. See [LICENSE](LICENSE) for details.

The bundled **Courier Prime** typeface (Copyright 2015 The Courier Prime Project Authors / Quote-Unquote Apps) is licensed under the **SIL Open Font License 1.1** — see [OFL.txt](crates/screenplay-core/assets/fonts/OFL.txt).

*Screenplay is an independent open-source project and is not affiliated with, endorsed by, or sponsored by Final Draft, Cast & Crew, Movie Magic, or StudioBinder. All trademarks belong to their respective owners.*
