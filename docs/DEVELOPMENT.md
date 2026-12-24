# Development

## Tools

- Node.js 24 and pnpm 12
- Rust 1.95 or newer. CI uses the newest stable version.
- The [system libraries for Tauri](https://v2.tauri.app/start/prerequisites/)

## Commands

```sh
pnpm install
pnpm tauri dev                  # run it
pnpm tauri build                # build installers for this system

pnpm headers                    # licence headers
pnpm lint                       # format and lint; pnpm lint --write fixes
pnpm typecheck
pnpm test                       # unit tests of the page

cd src-tauri
cargo fmt
cargo clippy --all-targets -- -D warnings
cargo test
```

`cargo test` writes `src/lib/bindings.ts`. Commit it together with changes to the commands.

## Tests in the real window (Windows)

```sh
pnpm e2e
```

This starts a debug build with its own data folder in `.fixtures/` and remote debugging on port 9340. The tests connect to that port. `node e2e/dev.ts` starts the same app for trying things by hand.

## Test folders

Tests remove files only in folders they made: `.fixtures/` and `src-tauri/target/fixtures/`. Items that tests move to the bin are put back or deleted. On Windows the project must be on an NTFS drive. If it is not, point `ROOMIER_FIXTURES` to a folder on one.

`src-tauri/tests/data/ntfs.raw` is a small disk image from another project. [Its note](../src-tauri/tests/data/README.md) names the source and licence.

## Variables

| Name | Effect | Builds |
|---|---|---|
| `ROOMIER_DATA_DIR` | Another data folder | all |
| `ROOMIER_FIXTURES` | Another place for test folders | tests |
| `ROOMIER_DEMO_DRIVES` | Invented drives on the start page | debug |
| `ROOMIER_TEST_FOLDER` | Answers the folder dialog | debug |
| `ROOMIER_TEST_EXPORT_DIR` | Answers the save dialog | debug |
| `ROOMIER_TEST_TASKS` | Checks the daily task without adding it | debug |

## Dependencies

After any change, run `pnpm notices`. It rewrites `src-tauri/THIRD-PARTY-NOTICES.txt` for all three systems and stops if a part has no licence text. In that case, put the text from its source into `src-tauri/licenses/` and name the origin there. Run it with the Rust version that CI uses, because the notices of the standard library come from the compiler.

## A release

1. Set the version in `package.json`, `src-tauri/Cargo.toml` and `src-tauri/tauri.conf.json`, and run `cargo check` so that `Cargo.lock` follows.
2. Move the entries in `CHANGELOG.md` under the new version.
3. Tag the commit `v<version>` and push the tag.
4. `release.yml` builds the installer, starts the app and **publishes** the release with checksums at once. It does not run the tests, so wait for CI to pass before you tag.

Update dependencies of the workflows by commit hash. Dependabot proposes them.
