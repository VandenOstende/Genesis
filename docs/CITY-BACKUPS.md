# City backups and recovery

- Every 5 minutes (`GENESIS_AUTOSAVE_SECONDS`, minimum 5) and right after a new city starts, the manager sends `hold` to the simulation. It stops between two turns (about 0.3 s), the city is read, and `resume` lets it continue. At that point the files equal a cleanly closed city. Only the current save version supports this; older versions ignore `hold` and get a copy each time they are opened.
- A copy is one gzipped, checksummed file in `<saves>/.backups/<city id>/` that leaves out empty space (288 MB becomes about 7 MB). The newest 2 automatic copies and the newest 2 copies made on opening are kept. Nothing is written when less than 1 GB would stay free.
- A city that was not closed properly shows Restore under Savegames, with a choice of copies. The crashed city is first kept as a verified `crash-*` copy. Genesis never removes those by itself.
- Without any copy the button is Try to open: the crashed city is copied first and then opened as it is.
- The desktop window owns its manager through standard input. When the window disappears or Windows shuts down, the manager saves the city and closes.

Tests: `node --test repo_scripts/city-backups.test.js` and `node repo_scripts/crash-restore-e2e.js <packaged runtime>`.
