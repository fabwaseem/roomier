# User guide

This guide says "bin" for the Recycle Bin.

## Survey a place

The start page lists your drives. Press **Survey**, or **Choose a folder…** for a part of one. A survey reads names, sizes and dates. It does not open your files and changes nothing. You can stop it at any time with Esc.

Folders your account may not open are listed at the end. Their size is not known, so Roomier will not remove a folder that contains one.

**Read the file table directly** (Windows, NTFS drives) can be faster on very full drives. Windows asks for administrator permission each time. Only the reading runs with those rights.

## Read the map

The larger an area, the more space it takes. Colours show the type of file, explained in the margin.

- Click an area to see what it is. Double-click a folder to open it.
- Backspace goes up. Alt+Left goes back.
- **Rings** shows the same data as circles around the open folder.
- The list beside the map sorts by name, size, number of files or last change.
- **On disk** counts the space a file really takes. **File size** counts its content. They differ for small, compressed and cloud files.

If Roomier knows a folder, it says what it is, what happens if you remove it, and where that information comes from.

## See what changed

Roomier keeps the folder sizes of each survey. The next survey of the same place compares them. **What changed** then lists the folders that grew or shrank, each cause once, and the largest files written since.

**Copy summary** puts the answer into the clipboard as text. It includes folder names.

## Find things to remove

- **Developer caches:** folders that a tool can make again, with the time since the project was last touched. Some have a better way to clean them than removal, and Roomier says so.
- **Duplicates:** files with exactly the same content. At least one copy always stays.
- **Large and old files:** sorted by size, with a choice of age. Age counts from the last change.
- **Installers:** setup files and disk images in your Downloads folder.
- **Programs** (Windows): what each program holds in all its folders. Matches by name only are marked "likely". Roomier does not uninstall programs; it opens the Windows page that does.

## Remove safely

1. Press Space, or use the button, to put an item in the basket. Nothing happens to it yet.
2. Press **Review** (Ctrl+Enter). Every item is compared with the survey. Read the notes.
3. Confirm. Roomier checks each item again and moves it to the bin.

Items that changed since the survey stay, and the result says why. The space comes free when you empty the bin.

System folders, program folders, whole accounts, and folders that contain them cannot be added.

Close a program before you remove its data. Windows refuses to move a file that is in use.

**Undo** is in the result, in the removal log and on Ctrl+Z. It works while the item is in the bin. If something with the same name is at the old place, Roomier leaves both alone and tells you.

**Delete for good** can be switched on in Settings. It then appears in the review. It cannot be undone.

## The daily look (Windows)

Off until you switch it on. Once a day Windows starts Roomier for a moment. It reads the free space of your drives and shows a message if one is nearly full or lost a lot within a week. It does not read your files.

## Shortcuts

| Keys | What they do |
|---|---|
| Ctrl+K | Find a file or run a command |
| Ctrl+O | Choose a folder |
| F5 | Survey again |
| Ctrl+Enter | Review the basket |
| Ctrl+Z | Undo the last removal |
| Ctrl+R | Switch between map and rings |
| Ctrl+W | Close the survey |
| Space | Add to or take from the basket |
| ? | All shortcuts |
