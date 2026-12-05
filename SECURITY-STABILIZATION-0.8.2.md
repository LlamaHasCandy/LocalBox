# LocalBox Music 0.8.2 — Security & Data Integrity Stabilization

**Branch:** `security/v0.8.2-stabilization`  
**Target:** `fix/v0.8.2-polish`  
**Scope:** Shared `winter-beta.html` frontend and Tauri Desktop host  
**Status:** Implementation committed; static checks run; runtime and Rust build verification still required.

## Summary

This pass consolidates the shared HTML and Desktop findings around common validation boundaries and storage transactions. It preserves the ZIP v2 structure, Google Drive integration, local-first playback, existing IndexedDB database name/version, Desktop identifier, existing window-control permissions, and the Winter Beta UI.

No new dependencies or native permissions were added. The only app command explicitly allowed by the generated Tauri command manifest is `discord_presence`.

## Audit findings addressed

### P0 — Security

- **LB-002 / DT-001 — Track ID injection:** Removed imported track IDs from inline event-handler JavaScript and HTML attributes. Track-row controls now use delegated events and static context-menu actions. IDs are validated against `^[A-Za-z0-9_-]{1,64}$`; unsafe stored/imported IDs are remapped and references are updated.
- **DT-004 — Shared validation:** Added common track, settings, artwork and playlist sanitizers. They are applied during IndexedDB loading, legacy migration, ZIP restore, Google Drive restore and settings import. Settings use type checks, allow-lists and numeric bounds; playlists reject prototype-related keys and dangling IDs.
- **DT-005 — YouTube and artwork:** YouTube video IDs are checked against the 11-character ID format on direct import, playlist import and restore. Imported custom artwork is restricted to bounded base64 PNG/JPEG/WebP/GIF data URLs; remote artwork URLs are not fetched. Background-image settings are sanitized before being applied to CSS.
- **DT-002 — Desktop CSP:** Added a Tauri CSP allow-list for the app's local assets, Google Identity/Drive, YouTube, and LRCLIB. It blocks objects, external base URLs and framing. `unsafe-inline` remains temporarily required by the existing single-file frontend and legacy inline handlers; this is not a strict XSS-prevention CSP.
- **DT-003 — Tauri command permissions:** The build manifest generates command permissions only for `discord_presence`, and the Desktop capability explicitly grants `allow-discord-presence`. Existing core window-control permissions and `withGlobalTauri` are retained for the custom shell. No additional native permissions were added.

### P1 — Backup and data integrity

- **LB-003 — ZIP restore integrity:** Restore verifies CRC32 for manifest, library, media and playlist-artwork entries; checks local and central headers, entry names, paths and sizes; rejects duplicate/unreferenced entries; and bounds decompression output.
- **LB-010 — ZIP v2 export:** Sets the UTF-8 filename flag, calculates media CRC in chunks, checks final archive bounds and entry counts, and re-reads the generated central directory. ZIP64 is still unsupported.
- **LB-011 — Google Drive restore/sync:** Cloud restore validates and remaps IDs, filters dangling references, persists songs and metadata in one IndexedDB transaction, preserves local media and playlist artwork, and adds valid cloud-only YouTube tracks. Cloud payloads omit local artwork and background-image data. A last-known `modifiedTime` check blocks the usual stale-device overwrite; a narrow race remains between preflight and the Drive update because this patch does not use an atomic ETag conditional write.
- **LB-013 — Legacy migration:** Handles open/read/transaction error and abort paths, avoids creating a missing empty legacy database where supported, sanitizes migrated tracks, writes embedded custom metadata into the shared metadata store, and only requests legacy database deletion after the new-store transaction completes.
- **LB-014 — Storage errors:** `persistState` snapshots prior localStorage values, rolls back partial writes on failure, reports quota/storage errors and no longer silently drops the background image. The background image remains in settings/localStorage rather than being migrated to IndexedDB in this pass.
- **LB-037 — Track deletion:** Deletes the song and metadata in one transaction, then prunes queue, history, playback history, favorites, selected IDs and playlist references. A failed transaction leaves in-memory library state unchanged.
- **DT-006 — Upgrade continuity:** The existing Desktop identifier, frontend origin, IndexedDB database name and version remain unchanged. Existing data is retained; a ZIP v2 safety-backup prompt is offered when an existing installation first opens 0.8.2. Storage failures no longer silently discard settings.
- **DT-007 — Destructive restore safety:** ZIP restore offers a safety backup first. If the restored preferences cannot be persisted, the previous IndexedDB songs, metadata and playlist artwork are restored transactionally and the previous in-memory state is reinstated.

## Additional findings reviewed

- **LB-012:** Google Identity Services is now loaded only after an explicit sign-in action; file:// mode does not load it.
- **LB-018:** The dialog input's `[hidden]` state now overrides the display rule.
- **LB-031:** Hard reset offers a backup, awaits IndexedDB deletion, and removes only `lb_*` localStorage keys instead of clearing the entire origin.
- **LB-034:** Settings import passes through the shared sanitizer and reports when persistence fails. Export object URLs are retained longer to avoid premature revocation.
- **LB-006 (partial):** Queue/history/playlist references are remapped or pruned on load, restore and deletion. The separate playback skip-recursion cap remains unimplemented.

## Explicitly deferred

- **Pixel-owned playback work:** LB-001, LB-005, LB-007, LB-008, LB-009, LB-015, LB-017, LB-021 and LB-035. No playback clock, player lifecycle, EQ, visualizer, gapless or audio-processing rewrite was made. The narrow `deleteSong` cancellation and cleanup is documented for Pixel.
- **Other non-security/performance findings:** Artwork-cache eviction/concurrency (the remote-artwork fetch path is blocked, but the unbounded cache remains), search/list virtualization, metadata enrichment opt-in, duplicate detection, format-parser improvements and UI responsiveness remain separate follow-ups.
- **Desktop build hygiene:** DT-020's release-profile and generated-source cleanup are not part of this security/data-integrity pass. The repository has no Cargo.lock, so a lockfile-based dependency audit could not be performed.
- **Unverified Desktop/UI findings:** Debug/release devtools behavior, narrow-window layout and Media Session support remain outside this patch.

## ZIP v2 safety limits

To bound decompression and memory use, this implementation currently accepts up to 512 MB per media entry, 2 GB total media, 12 MB per playlist-artwork entry, 128 MB aggregate playlist artwork, 64 MB per JSON entry, 65,000 ZIP entries, a 32 MB central directory and an archive-size ceiling of 2 GB + 320 MB. ZIP64 is not supported. Existing ZIP v2 backups exceeding these safety limits will be rejected rather than partially restored. Confirm whether the release library has larger files before publishing.

## Modified files

- `winter-beta.html` — shared validation, import boundaries, ZIP integrity/limits, Google Drive restore/sync, storage/migration handling, destructive-operation safety and additional cleanup.
- `src-tauri/tauri.conf.json` — CSP and explicit Discord RPC command permission.
- `src-tauri/build.rs` — generated app-command ACL manifest.
- `SECURITY-STABILIZATION-0.8.2.md` — this audit mapping, test record and handoff.

Unchanged: `main.html`, `src-tauri/src/main.rs`, `desktop-shell.js`, `discord-presence.js`, Cargo dependencies, Desktop identifier, IndexedDB database name/version and the existing Tauri window-control permissions. The Desktop preview documentation identifies `winter-beta.html` as the shared standalone/Tauri source.

## Tests and verification

### Executed successfully

- Parsed the complete inline JavaScript block with the JavaScript engine (`new Function` syntax compilation).
- Parsed `src-tauri/tauri.conf.json` as JSON.
- Pure sanitizer probes passed: valid/hostile IDs, unsafe-ID remapping, invalid YouTube ID rejection, remote artwork rejection, valid data-image acceptance, numeric settings clamping, background-image sanitization, prototype playlist-key rejection and dangling playlist-ID filtering.
- CRC32 known-vector test passed for `123456789` (expected `0xCBF43926`).
- Chunked Blob CRC helper returned the same known CRC.
- Static scan found zero remaining track-ID interpolations in inline `onclick`/`onchange` attributes, no cloud `Object.assign(song, remote)`, and no `localStorage.clear()`.
- Static inspection confirmed the existing Desktop identifier and the generated `discord_presence` command permission.

### Not executed — do not treat as passed

- Browser runtime tests, actual IndexedDB transaction/quota failure injection, ZIP v2 round-trip against historical fixtures, corrupted/deflate-bomb fixtures, Google Drive API restore/concurrency tests, Desktop CSP integration tests, upgrade tests, Rust compilation, Windows packaging, `cargo test`, `cargo audit` or ARM64/x64 builds.

## Claude QA checklist

1. Restore historical ZIP v2 fixtures with ASCII and non-ASCII filenames.
2. Verify corrupted CRCs, local/central-header mismatch, duplicate paths, traversal paths, oversized JSON, 512 MB entry boundary, 2 GB aggregate boundary and 65,000/65,001 entry boundary.
3. Verify unsafe and legacy IDs remap consistently across songs, custom metadata, playlists, favorites, history and queue.
4. Force IndexedDB abort/quota failures during migration, deletion, ZIP restore and cloud restore; confirm previous data survives.
5. Test Google Drive sign-in after lazy script loading, 401 sign-out, cloud-only YouTube tracks, local-media preservation and modifiedTime conflict behavior across two devices.
6. Test Desktop CSP with Google Identity, Drive, YouTube, LRCLIB, artwork and custom window controls.
7. Build Tauri and verify only the Discord RPC app command is granted while existing window controls still work.
8. Upgrade an existing Desktop installation and confirm identifier, origin, database name/version and library continuity.

## Handoff to Pixel

- Track IDs now have a shared 1–64 character safe format. New imports/restores must go through `sanitizeTrack`; do not reintroduce imported IDs into inline event-handler strings.
- YouTube video IDs must match `^[A-Za-z0-9_-]{11}$`.
- Queue, favorites, history and playlist references are remapped/filtered during load and restore.
- `deleteSong` now atomically removes the song and metadata and prunes all related references. It also invalidates the pending play request when deleting the active track.
- The Desktop CSP explicitly allows YouTube scripts/frames and LRCLIB connections. Google Identity is loaded lazily after sign-in.
- Discord RPC's command remains available through the generated `allow-discord-presence` permission. Existing window-control permissions are unchanged.
- No playback clock, YouTube timer, source-switching, EQ, visualizer, gapless or audio processing code was intentionally rewritten. Please account for the narrow active-track deletion cleanup if touching `deleteSong`.
- The known residuals are the ZIP safety caps, non-atomic Drive modifiedTime preflight, localStorage-backed background image and the remaining artwork-cache issue.

