# Architecture

Roomier is a [Tauri 2](https://v2.tauri.app/) app: a Rust program that does the work, and a React page that shows it. The page has no access to files. It can only call the commands listed in `src-tauri/src/lib.rs`.

```text
src/                     the page: React, TypeScript, Tailwind CSS
  features/              one folder per part of the window
  components/            shared parts
  lib/bindings.ts        generated from the Rust commands
  lib/system.ts          words and keys of each system
src-tauri/src/
  commands/              what the page may call
  core/                  survey, checks and layouts, without Tauri
  core/platform/         everything that differs between systems
  db/                    the SQLite database
  elevated.rs            the helper that reads the file table (Windows)
  watch.rs               the daily look at free space (Windows)
src-tauri/rules/         explanations of known folders
e2e/                     tests that drive the real window (Windows)
scripts/                 licence headers, notices, start check
```

## A survey

`scan.rs` lets several threads take folders from one list. Each `Platform::list` call returns the entries of a folder in place, without following links. `tree.rs` puts them into flat arrays: a node holds numbers, and all names sit in one block of bytes. Two million files stay compact that way.

`layout.rs` turns a folder into rectangles or rings and sends them to the page as raw bytes, where a canvas draws them.

## A removal

All of it is in `core/removal.rs`, the only code that takes things off the disk.

1. `policy.rs` refuses protected places.
2. `actual_location` refuses an item if a folder above it now leads elsewhere.
3. `compare` walks the item and compares every entry with the survey.
4. The platform moves it to the bin and says where it went.
5. `compare` runs again on the moved copy. If it differs, the item is put back.

The log entry is written before step 4 and completed after step 5.

## Systems

`core/platform/mod.rs` defines the `Platform` trait. Only Windows is supported. The Linux and macOS versions compile, but their tests have never run.

| | Windows | Linux | macOS |
|---|---|---|---|
| File | `win.rs` | `unix.rs`, `linux.rs` | `unix.rs`, `macos.rs` |
| Bin | `IFileOperation`, stopped if it would delete | [Trash specification](https://specifications.freedesktop.org/trash-spec/), by renaming only | `trashItemAtURL` |
| Put back | Move without replacing | Rename without replacing | Rename without replacing |
| Delete for good | Through the open file, after checking it | Set aside under a private name, check again, delete | As on Linux |
| Other drives inside a folder | Reparse points | Device number and mount attribute | Device number |

Neither Linux nor macOS can delete "this open file". Between a check and a delete by name, a program could save a new file under that name. So the entry is first renamed to a name nobody else knows, then checked again. If it is not the expected file, it gets its name back.

On Linux the bin must be on the same drive as the item. If it is not, Roomier uses `.Trash-<user>` at the top of that drive. It never copies.

macOS often does not let a program look into the Trash, even at an item it just put there. Step 5 is then left out. The item is still in the Trash.

## Decisions

- **Release candidates of `specta`:** the stable versions support only Tauri 1. They are pinned to exact versions.
- **Updates are switched off.** `updates.rs` does nothing while its address and key are empty.
- **One notices file for all systems,** made by `scripts/notices.ts`, so that every build carries the same complete list.
