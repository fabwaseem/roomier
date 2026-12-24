# Roomier rules

`rules.json` holds every explanation Roomier shows about a known folder or file. It is plain data so anyone can check it, correct it or add to it.

Each rule has:

- `match`: path endings, such as `AppData/Local/npm-cache`. `*` stands for one path part, and a part may end in `*` to match any ending. A leading `/` means the top of a drive. `beside` lists names of which at least one must sit next to the item, `inside` names of which at least one must be in it. Case is ignored.
- `safety`:
  - `rebuilds`: the owning tool makes it again when needed
  - `check`: may hold something you want, so look first
  - `tool`: shrink it with the named tool, not by removing files
  - `keep`: do not remove
- `what`: what it is. `cost`: what happens after removing it. `how`: the proper command, if there is one.
- `source`: a public page that backs up the claim. A rule without a source is not accepted.
- `dev`: the tool it belongs to, if it should appear under Developer caches.

`cargo test rules` checks the file.
