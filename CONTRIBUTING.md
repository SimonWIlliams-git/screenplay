# Contributing to Screenplay

Thank you for helping make Screenplay better for screenwriters everywhere!

## How to Contribute
- **Report Bugs**: Open an issue using the Bug Report template with steps to reproduce and (if possible) a minimal anonymized `.fdx` or `.fountain` snippet.
- **Suggest Features**: Open a Feature Request describing the screenwriting workflow problem you want to solve.
- **Submit Pull Requests**: Fork the repo, create a feature branch, and keep PRs focused and well-tested.

## Local Verification Checklist
Before opening a Pull Request, please make sure all checks pass cleanly:

```bash
cargo clippy --workspace -- -D warnings
cargo test -p screenplay-core
npm test
npm run build
```

## Coding Guidelines
- **Pagination Parity**: Never regress page breaks, `(MORE)` / `(CONT'D)`, or Locked A-Page behavior. Run `cargo test -p screenplay-core` to verify all layout invariants.
- **Zero Copyrighted Scripts**: Never commit third-party commercial screenplays or PDFs to the repository. Use synthetic or original scripts under `samples/` or inline unit tests.
- **Cross-Platform**: Guard any Windows-only crates/code behind `#[cfg(target_os = "windows")]` so macOS and Linux CI builds stay green.
- **Dark & Light Themes**: Use CSS variables (`--bg-panel`, `--text-main`, `--accent`, etc.) from `src/styles.css` so every new UI component looks great in both themes.
