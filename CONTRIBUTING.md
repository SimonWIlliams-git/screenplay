# Contributing to Screenplay

Thank you for helping make Screenplay better for screenwriters everywhere!

## How to Contribute
- **Report Bugs**: Open an issue using the Bug Report template with steps to reproduce and (if possible) a minimal anonymized `.fdx` or `.fountain` snippet.
- **Suggest Features**: Open a Feature Request describing the screenwriting workflow problem you want to solve.
- **Submit Pull Requests**: Fork the repo, create a feature branch, and keep PRs focused and well-tested.

## Local Verification Checklist
Before opening a Pull Request, please make sure all checks pass cleanly:

```bash
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
npm test
npm run build
```

## Coding Guidelines
- **Pagination Parity**: Never regress page breaks, `(MORE)` / `(CONT'D)`, or Locked A-Page behavior. Run `cargo test --workspace` to verify all layout and backend invariants.
- **Zero Copyrighted Scripts**: Never commit third-party commercial screenplays or PDFs to the repository. Use synthetic or original scripts under `samples/` or inline unit tests.
- **Cross-Platform**: Guard any platform-specific crates/code behind `#[cfg(windows)]` / `#[cfg(target_os = "macos")]` / `#[cfg(all(unix, not(target_os = "macos")))]` so Windows, macOS, and Linux CI builds stay green.
- **Dark & Light Themes**: Use CSS variables (`--bg-panel`, `--text-main`, `--accent`, etc.) from `src/styles.css` so every new UI component looks great in both themes.
