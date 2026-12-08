## Summary

Describe the changes in this Pull Request and why they are needed.

## Related Issue

Closes #(issue)

## Verification Checklist

- [ ] `cargo fmt --all -- --check` passes cleanly
- [ ] `cargo clippy --workspace --all-targets -- -D warnings` passes with 0 warnings
- [ ] `cargo test --workspace` passes all tests
- [ ] `npm test` passes all frontend unit tests
- [ ] `npm run build` (`tsc` + `vite build`) succeeds without errors
