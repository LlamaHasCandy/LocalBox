# LocalBox Phase 1 — Data Protection (Review Notes)

Branch: `pixel/localbox-data-protection-20261119`. This document describes web-app changes proposed for review, not a released version.

## Compatibility contracts

- Existing Google Drive `cloud-save.json` files continue to use and accept `format: localbox-cloud-save, version: 1`.
- New v1 saves include an **optional** `libraryId`; old files without it remain readable.
- Cloud saves are **metadata only**. They never contain or replace local audio/video Blobs.
- The existing `localbox-zip-backup` ZIP manifest remains version 2. Its optional `libraryId` is also stored in `library.json`.
- New libraries create one `lb_library_id` in origin-scoped LocalStorage; exports carry this value across devices. Old ZIPs without an ID retain the target browser's existing identity.
- A remote cloud save with a different library ID is refused if the local library already contains tracks. This guards against accidental cross-library overwrites.
- Existing `GreenBoxMusic` databases are never automatically deleted.

## Restore transaction and recovery

The `LocalBoxMusic` IndexedDB schema increases from version 1 to 2 to add a `recovery` object store. Before a cloud or ZIP restore commits, one IndexedDB transaction reads the original `songs` and `meta`, writes the recovery checkpoint, then makes the new `songs`/`meta` changes. A quota error or aborted transaction preserves the original IndexedDB contents.

A checkpoint includes the prior media Blobs, metadata, and relevant LocalStorage values. After IndexedDB commit, LocalStorage state is written separately with best-effort rollback. Browser APIs do not permit an atomic transaction across LocalStorage and IndexedDB.

The Settings screen adds **Restore previous recovery checkpoint**. It first records another checkpoint of the current library and then restores the previous snapshot. This is a local recovery mechanism, **not** a portable cloud backup or replacement for a ZIP export.

**Storage caveat:** checkpoints include media and may be large. Browsers can reject restores if insufficient storage is available to preserve an undo copy. No automatic checkpoint pruning is implemented in this PR; the retention/cleanup policy should be decided before widespread release.

## ZIP safety

The ZIP reader now separates compressed and uncompressed entry sizes, detects truncated central-directory and file entries, and verifies entry length and CRC. It supports uncompressed and raw-deflated entries where `DecompressionStream('deflate-raw')` is available. ZIP64 and data-descriptor variants remain unsupported; the restore should report these rather than modifying the library.

## Suggested manual smoke tests before merging

Use a **disposable browser profile**, test media, and a throwaway cloud-save file. Never validate destructive behaviors against Newsy's real library.

1. On a clean origin, import two local audio tracks, edit metadata, favorite one, and create a playlist.
2. Reload: verify the files still play, metadata persists, and `lb_library_id` is unchanged.
3. Export a ZIP; restore it into a separate clean origin/profile. Confirm blobs, playlists, settings, and library identity are preserved.
4. Restore a known previous ZIP and use the checkpoint UI to recover the pre-restore library.
5. Simulate insufficient storage / invalid ZIP / bad CRC; ensure the previous library remains untouched.
6. With an existing legacy `GreenBoxMusic` database, boot LocalBox: verify missing tracks are imported without overwriting newer tracks or deleting the legacy database. Repeat to verify idempotence.
7. Use a **throwaway Google Drive cloud-save.json**, verify v1 read/write and restore, reload the page, and confirm track metadata remains changed while the original local media still plays.
8. Try a cloud save from a different `libraryId` against a non-empty local library and verify it is rejected.
9. Test Firefox, Chromium/Edge, mobile viewport, and offline local playback. In `file://` mode, YouTube and Google OAuth remain unavailable by design.
10. Verify that no local media Blobs are sent to Google Drive by inspecting the request payload.

## Automated tests

```sh
node --test tests/*.test.mjs
```

Uses Node 22 built-ins and no npm dependencies. CI runs on push to the feature branch and on PR updates.

## Intentionally deferred

- Provider-independent `CloudSyncManager` and v2 cloud snapshot format
- OneDrive and Dropbox implementations
- Cloud conflict merging, background sync, and automatic media uploads
- Selective features from existing PR #3
- Equalizer/UI redesign and Windows desktop conversion
