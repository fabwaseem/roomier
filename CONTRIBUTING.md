# Contributing

Thank you for looking. Small, focused changes are the easiest to accept.

## Before you start

- For a bug, open an issue with the steps, or send a fix with a test that failed before it.
- For a new feature, open an issue first. Roomier says no to many good ideas so that it stays small.
- For a security problem, follow [SECURITY.md](SECURITY.md) instead.

## Set up

[docs/DEVELOPMENT.md](docs/DEVELOPMENT.md) has the tools and commands. [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) shows where things are.

## Rules that do not bend

Roomier removes people's files, so these hold for every change:

1. Nothing is removed without a review of the full list.
2. When in doubt, the item stays. Any difference from the survey is a doubt.
3. Links and other mounted drives are never followed.
4. Moving to the Recycle Bin is a move. It is never a copy followed by a delete.
5. Tests touch only folders they made themselves, through `Fixture` in Rust or `e2e/fixture.ts`.
6. No network requests, no telemetry.

A change to `removal.rs`, `policy.rs` or a file in `core/platform` needs a test that tries to make it remove the wrong thing.

## Folder explanations

They live in one file, `src-tauri/rules/`, with a [note on the format](src-tauri/rules/README.md). Every entry needs a source that supports what it says. The maker's own documentation is best.

## Pull requests

- Run the checks listed in the pull request template.
- Say which systems you tried it on, and which you did not.
- New source files need the licence header. `node scripts/headers.ts --fix` adds it.
- After changing a dependency, run `pnpm notices`. New parts must be compatible with AGPL-3.0.
- Write texts for the window in plain words: say what happened and what to do next.

Your contribution is licensed under [AGPL-3.0-only](LICENSE), like the rest of the project. You keep your copyright.

Please follow the [code of conduct](CODE_OF_CONDUCT.md).
