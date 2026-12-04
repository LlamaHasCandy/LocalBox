# LocalBox DEVLOG

## 2026-12-03 — Integration prototype (Patch)

**Branch:** `integration/localbox-next`  
**Base:** `main`  
**Scope:** Library, playlist QOL, navigation, and data compatibility. No EQ/audio-engine changes.

### Implemented

- Library is the Home screen; All Songs opens the existing track-list view.
- Added a separate All Songs route and retained the existing player and Home styling.
- Reworked the sidebar collapse control into a compact SVG panel-collapse button beside the Local Box branding.
- Converted primary navigation icons to inline SVG, retained icons when collapsed, added accessible names/tooltips, and kept Add Local Media available in collapsed mode.
- Narrowed the right-side player panel slightly.
- Added single-track and bulk Add to Playlist through an in-app playlist picker.
- Added playlist artwork upload, replacement, and removal. Images are normalized to 640×640 JPEG Blobs and stored in a dedicated IndexedDB `playlistArtwork` object store.
- Display playlist artwork in Library cards and sidebar playlist rows; empty playlists can have covers.
- Preserve playlist artwork during rename and delete cleanup.
- Extend ZIP v2 with optional playlist-artwork records and `artwork/playlists/` binary entries. The format identifier and manifest version remain unchanged; older v2 backups without artwork entries remain supported.
- Fixed Add to Queue to append, while Play Next inserts immediately after the active track.
- Prevent saving a queue over an existing playlist.
- Preserve Recently Played order for its default recent sort.
- Restrict search filtering to the Search view and clear the search query on navigation away.
- Synchronize favorite state between track rows and the player.
- Extend the M mute shortcut to local audio, local video, and the YouTube player where supported.
- Remove the premature Your Mix development copy. Personalized recommendations remain deferred.
- Keep Christmas Mode as a disabled Settings placeholder pending Newsy's design.
- Guard reserved playlist object keys and ensure All Songs highlights the Library navigation item.

### Compatibility notes

- Existing LocalBox IndexedDB data is upgraded from database version 1 to 2 by adding the `playlistArtwork` store; existing `songs` and `meta` stores are retained.
- ZIP backups remain `localbox-zip-backup` manifest version 2. Playlist artwork metadata is optional and additive.
- Google Drive cloud save payload was not changed; playlist artwork is stored locally and is included in ZIP backups, but is not currently synchronized through Google Drive cloud metadata saves.
- EQ and audio-engine code was not modified. PR #6 remains Pixel's separate assignment.
- No changes were made to `main`; all changes are isolated to `integration/localbox-next`.

### Verification

- JavaScript inline-script syntax check passed using `new Function` against the fetched HTML script blocks.
- Static source checks confirmed the Library routing, artwork IndexedDB store, ZIP v2 artwork metadata and restore path, playlist picker, queue/history/search/favorite fixes, SVG navigation, and no separate Library nav button.
- Browser interaction tests, real Chromebook performance tests, and an actual ZIP export/restore round-trip have **not** yet been run.

### Pending

- Newsy review and visual feedback for the prototype.
- Browser regression tests, especially playlist artwork lifecycle, ZIP v2 round-trip with and without artwork, and cross-browser IndexedDB upgrade.
- Newsy's Christmas Mode design.
- Pixel's EQ/audio work remains gated on Newsy's EQ design and explicit authorization.
