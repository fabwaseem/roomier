# Privacy

Roomier makes no network requests. It has no telemetry, no accounts and no update check. The Windows installer may download the WebView2 runtime from Microsoft if your PC lacks it.

A web page opens only when you press a link: the source of an explanation, the author's site or the source code.

## What it reads

Names, sizes and dates of the files in the place you survey. It reads the content of files only when you start the duplicate finder, and only of files that could be equal. Files stored online only are never opened.

On Windows it also reads the list of installed programs.

## What it stores

One database, `roomier.db`:

- your settings and the last places you surveyed
- the sizes of the largest folders of earlier surveys, with their names
- the free space of your drives over time
- the log of removals, with the path of each item

It does not store file contents or the names of single files, except those you removed.

| System | Folder |
|---|---|
| Windows | `%LOCALAPPDATA%\app.roomier.desktop` |

The place and size of the window are kept by the same name in the system's settings folder. The database is not encrypted: anyone who can read your user folder can read it.

## Your control

- Settings has a button to export everything as JSON, and one to forget recent places.
- **Save a snapshot after each survey** can be switched off.
- Delete the folder above to remove all of it. Uninstalling leaves it in place.

Pictures, summaries and exports you share can contain folder names.
