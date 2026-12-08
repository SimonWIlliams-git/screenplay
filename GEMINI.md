# Screenplay — Project Guide

## Architecture
- `crates/screenplay-core/`: Pure-Rust screenplay model, FDX/FDR/FadeIn/Highland/PDF/DOCX/RTF/Fountain I/O, incremental checkpoint paginator, TrueType PDF subsetter, diff & production reports.
- `crates/screenplay-cli/`: Standalone headless CLI (`info`, `export`, `batch-sides`, `batch-pdf`, `diff`, `check`).
- `src-tauri/`: Tauri v2 desktop bridge, per-tab cache & delta undo/redo (`TabCache`), cross-platform native + `spellbook` Hunspell spellcheck, atomic saves, signed updater.
- `src/` & `tests/`: React 18 + TypeScript Studio UI (`src/`) and zero-dependency Node test suite (`tests/`).

## Build, Lint & Test Commands
- **Format**: `cargo fmt --all -- --check`
- **Rust lint**: `cargo clippy --workspace --all-targets -- -D warnings`
- **Rust tests**: `cargo test --workspace` (on Windows MSVC sandbox, initialize VS Build Tools first: `cmd /c '"C:\Program Files (x86)\Microsoft Visual Studio\2019\BuildTools\VC\Auxiliary\Build\vcvars64.bat" >nul && cargo test --workspace'`)
- **Frontend tests & build**: `npm test` and `npm run build` (strict `tsc` with `noUnusedLocals` / `noUnusedParameters` + Vite)

## Non-Negotiable Invariants
1. **Parser & Import Budgets**: Enforce decompression, stream, CMap, and file-size budgets (`PdfParseBudget`, `MAX_INPUT_FILE_BYTES`) and finite-float clamping across all importers.
2. **Path & Input Safety**: Keep UNC/VerbatimUNC, NTFS Alternate Data Stream, and symlink guards intact on file I/O; sanitize all user/document colors with `sanitizeHexColor` and preserve strict Tauri CSP3.
3. **Per-Tab Concurrency Guards**: Keep `op_token`, `tab_write_gens`, and `opSeq` checks synchronized with `TabStore` locks so out-of-order async workers never clobber newer edits.
4. **Pagination Parity**: Single-block dirty pagination and checkpoint resume must stay bit-for-bit identical to full `paginate(&doc)`.
5. **Localization & Accessibility**: Add keys across all 6 locales (`en`, `it`, `es`, `fr`, `de`, `pt`) in `src/i18n.ts`; wrap modals in `ModalDialog` (`role="dialog"`, `aria-modal="true"`, focus trap).
