<p align="center">
  <img src="assets/logo.png" alt="" width="112">
</p>

<h1 align="center">Roomier</h1>

<p align="center">A map of your disk that shows what grew, and a cleanup that removes only what you have reviewed.</p>

<p align="center">
  <a href="https://github.com/fabwaseem/roomier/actions/workflows/ci.yml"><img src="https://github.com/fabwaseem/roomier/actions/workflows/ci.yml/badge.svg?branch=main" alt="CI"></a>
  <a href="https://github.com/fabwaseem/roomier/releases"><img src="https://img.shields.io/github/v/release/fabwaseem/roomier?include_prereleases&label=release" alt="Release"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/licence-AGPL--3.0--only-845830" alt="Licence: AGPL-3.0-only"></a>
</p>

![The map of the sample drive: folders drawn as areas, coloured by file type, with a list and details beside it](docs/screenshots/map.png)

## Why it exists

A drive fills up, and the question is always the same: what is it this time, and may it go? Disk maps answer the first half. Cleaners answer the second half for you, without saying what they delete.

Roomier answers both and leaves the choice to you. It remembers folder sizes from one survey to the next and says what grew. It explains well-known folders and names its source for each explanation. Nothing is removed until you have seen the full list.

There is no registry cleaning, no health score and no "junk found" alarm.

## What it does

**What changed.** The next survey of a drive says how much was added, in which folders, and which files are new.

![What changed since the last survey](docs/screenshots/changes.png)

**Programs** (Windows). What each program really holds in all its folders, beside the size Windows shows. Every match gives its reason.

![Programs and the space they really use](docs/screenshots/programs.png)

**Developer caches.** `node_modules`, Rust `target` folders, Gradle, npm, pnpm, pip, Docker and others, with the time since the project was last touched.

![Developer caches with their last use](docs/screenshots/caches.png)

**Review before removal.** Files go to a basket first. The review shows every item, its real size on disk and anything worth knowing, such as unpushed Git history.

![Items marked for the basket on the map](docs/screenshots/basket.png)

It also finds exact duplicates, large and old files, and installers left in Downloads. It exports to CSV and JSON.

## Download

This is version 0.1.0, the first release. Nobody outside the project has tried it yet. Every file is on the [releases page](https://github.com/fabwaseem/roomier/releases).

| System  | File                          | Needs                    |
| ------- | ----------------------------- | ------------------------ |
| Windows | `Roomier_0.1.0_x64-setup.exe` | Windows 10 or 11, 64-bit |

Linux and macOS are not supported yet; contributions are welcome.

The installer is **not signed**, so Windows shows a warning. [docs/INSTALL.md](docs/INSTALL.md) explains what to press and how to check that your download is genuine.

## First steps

1. Open Roomier and press **Open the sample survey** to look around. It is an invented drive, so nothing can go wrong.
2. Go back with **Close this survey**, then press **Survey** beside a drive, or choose a folder.
3. Click areas of the map to see what they are. Double-click to go inside.
4. Put things you no longer need in the basket and press **Review**.
5. Survey again in a week and open **What changed**.

The [user guide](docs/USER_GUIDE.md) covers everything else.

## How removal is kept safe

1. Nothing leaves the basket until you have seen the full list and its total.
2. System, program and account folders are blocked, along with folders that contain them.
3. Links are never followed. Only the link itself can go.
4. Just before removal, every file is compared with the survey: identity, size, date and number of names. If anything differs, the item stays.
5. Files stored online only are never downloaded.
6. At least one copy in each group of duplicates that Roomier found always stays.
7. Things go to the Recycle Bin. If the system cannot keep an item there, Roomier stops. The space comes free when you empty it.
8. Each removal is written to a log first. Undo never overwrites a newer file.

Deleting for good exists, but it is hidden until you switch it on in Settings.

## Supported systems

Windows 10 and 11, 64-bit. Linux and macOS are not supported yet; contributions are welcome.

The code for Linux and macOS is in the repository and compiles, but its tests have never run, so there are no downloads for them. See the [roadmap](ROADMAP.md).

Reading the NTFS file table directly works on test images and has not been tried on a real drive yet.

## Privacy

Roomier makes no network requests and has no telemetry. Names and sizes of your files stay on your computer. A web page opens only when you press a link. [docs/PRIVACY.md](docs/PRIVACY.md) lists what is stored and where.

## Build it yourself

You need Node.js 24, pnpm, Rust 1.95 or newer and the [system libraries for Tauri](https://v2.tauri.app/start/prerequisites/).

```sh
git clone https://github.com/fabwaseem/roomier.git
cd roomier
pnpm install
pnpm tauri build
```

More in [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md) and [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

## Help and contributing

Questions: [docs/FAQ.md](docs/FAQ.md) and [SUPPORT.md](SUPPORT.md). Security problems: [SECURITY.md](SECURITY.md). Changes are welcome, and [CONTRIBUTING.md](CONTRIBUTING.md) says how. Corrections to the folder explanations are the easiest place to start.

## Licence and author

Copyright (C) 2026 [Waseem Anjum](https://fabwaseem.com/).

Roomier is free software under the GNU Affero General Public License, version 3 only ([AGPL-3.0-only](LICENSE)). It comes without any warranty. The parts it is built from keep their own licences, listed in [THIRD-PARTY-NOTICES.txt](src-tauri/THIRD-PARTY-NOTICES.txt) and shown in the app under Settings, About.
