# Security

## Reporting a problem

Please report it privately with [GitHub's form](https://github.com/fabwaseem/roomier/security/advisories/new), not in a public issue. Say what an attacker could do, how to repeat it, and which version and system you used.

Roomier is looked after by one person in spare time, so there is no promised response time. You will be named in the fix if you wish.

Especially interesting:

- a way to make Roomier remove something other than what the review showed
- a way around the blocked folders
- a file name, folder or NTFS table that crashes it or runs code

## Supported versions

Only the newest release gets fixes.

## Threats that were considered

Nobody outside the project has audited Roomier.

| Threat                                                    | What stops it                                                                                                                                      |
| --------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------- |
| A folder is swapped for a link between review and removal | Each file is looked at without following links and compared by identity, size, date and number of names                                            |
| A file is replaced in the last instant                    | Moved items are compared again in the bin and put back if they differ. For deleting for good, it is deleted through the open file that was checked |
| A link or a mounted drive leads the removal elsewhere     | Links and mounted drives are not followed                                                                                                          |
| System, program or account folders are removed            | Blocked in the Rust part, whatever the window asks for                                                                                             |
| A damaged or hostile NTFS table                           | Every length is checked before use                                                                                                                 |
| Hostile entries in the list of programs (Windows)         | They become only a name to show or a path to look up. They never allow a removal                                                                   |
| A file name with markup or a spreadsheet formula          | The window inserts text only. Exports start each row with a full path                                                                              |
| The window asks for more than it should                   | It has no general access to files, programs or the network                                                                                         |

Not covered: someone who already controls your account can do anything Roomier can. The database is not encrypted. The installers are not signed.
