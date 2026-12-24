## What changes, and why

## How it was checked

<!-- Name the Windows version you tried it on. -->

- [ ] `pnpm headers`, `pnpm lint`, `pnpm typecheck` and `pnpm test` pass
- [ ] `cargo clippy --all-targets -- -D warnings` and `cargo test` pass in `src-tauri`
- [ ] Anything that removes files has a test that tries to make it go wrong
- [ ] `CHANGELOG.md` says what a user will notice, if anything
- [ ] After a dependency change: `pnpm notices`
