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

A checkpoint includes the prior media Blobs, metadata, and relevant LocalStorage values. After the IndexedDB commit, LocalStorage state is written separately. Browser APIs do not permit an atomic transaction across LocalStorage and IndexedDB.

### Interrupted LocalStorage writes

- The IndexedDB restore transaction also writes the reserved `__localbox_pending_restore__` marker, pointing to the pre-restore checkpoint.
- Once the LocalStorage state has been written, the marker is deleted. The user sees a successful restore only after these steps.
- If LocalStorage cannot be written, LocalBox attempts immediate rollback of the IndexedDB songs/metadata and every LocalStorage key. Failures are logged and surfaced, not suppressed.
- If a crash or persistent LocalStorage failure interrupts rollback, the marker remains. On next launch **before legacy migration and normal library loading**, LocalBox restores the pre-operation IndexedDB and LocalStorage data and clears the marker only after successful recovery.
- If browser storage remains unwritable on the next launch, startup aborts and the checkpoint is retained. Free browser storage and reload; do not wipe the origin as a workaround. The user may still need to export a backup from another healthy profile.

This is crash recovery, not a cross-API atomic transaction; it follows a **rollback-to-pre-operation** policy rather than silently finishing an incomplete restore.

### Recovery retention and storage estimates

The Settings screen adds **Restore previous recovery checkpoint**. It first records another checkpoint of the current library and then restores the previous snapshot. This is a local recovery mechanism, **not** a portable cloud backup or replacement for a ZIP export.

- **Retention:** Keep at most **three** most recent successful recovery checkpoints. Older checkpoints are pruned inside the *same IndexedDB transaction* that adds a new checkpoint. If the new transaction aborts, earlier checkpoints are not pruned.
- **Protected marker:** The pending-recovery marker is excluded from ordinary retention counts; an unresolved marker blocks new restores.
- **Estimated logical bytes:** Sum Blob sizes + serialized song metadata + metadata store + saved LocalStorage strings, kept in `estimatedLogicalBytes` alongside `mediaBytes` and `metadataBytes` per checkpoint.
- **Actual browser storage:** `navigator.storage.estimate().usage` is measured before and after checkpoints in Chromium and Firefox acceptance tests. This includes other storage for the same origin and need not equal the logical estimate. IndexedDB engines may deduplicate Blob backing files or add storage overhead.
- **Quota behavior:** Checkpoint creation may require substantial space. If it fails, the restore is aborted and existing music is preserved. This PR deliberately does **not** fall back to an unprotected restore.

**Release limitation:** The three-checkpoint retention rule is a starting policy for Patch/Newsy review. No manual list/delete UI or cross-provider backup versioning is included. Users should export and verify ZIP backups before significant changes.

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

Node regression tests use Node 22 built-ins with no npm dependencies. CI also installs Playwright and runs `node tests/browser-acceptance.mjs` against Chromium and Firefox in clean, disposable contexts. Browser suites use intercepted Google Drive API requests and fake userinfo; they **do not** authenticate to an actual Google account.

Browser acceptance measures disk usage using `navigator.storage.estimate().usage` and includes migration conflicts/relaunch, local audio import, ZIP backup, cloud v1 metadata round-trip, and recovery undo.

## Intentionally deferred

- Provider-independent `CloudSyncManager` and v2 cloud snapshot format
- OneDrive and Dropbox implementations
- Cloud conflict merging, background sync, and automatic media uploads
- Selective features from existing PR #3
- Equalizer/UI redesign and Windows desktop conversion

## Automated browser acceptance report (November 20, 2026)

Executed using Playwright Chromium **145.0.7632.6** and Firefox **146.0.1** on an Ubuntu 24.04 GitHub Actions runner with two clean, disposable browser contexts. Google's browser OAuth UI was stubbed and Google Drive network responses were intercepted, so this is a **mock-provider acceptance test**, not real-account authorization.

All seven browser acceptance scenarios passed in both engines:
- Import and reopen one local WAV and verify stable library ID.
- Restore Google Drive **v1** track metadata from mock API without changing local audio or filenames; reload and confirm persistence.
- Upload a v1 cloud save payload without audio bytes, using the mock provider endpoint.
- Export a ZIP, add a second track, restore ZIP, then use Settings recovery undo to restore the pre-ZIP library.
- Migrate `GreenBoxMusic` into a separate profile, preserve a conflicting newer track, retain the legacy database and repeat the launch without duplicating tracks.
- No uncaught page exceptions during the above flows.

### Actual browser-reported storage (bytes)

`navigator.storage.estimate().usage` reported the following approximate whole-origin disk usage; values include browser database bookkeeping and can vary between runs:

| Step | Chromium 145 | Firefox 146 |
|---|---:|---:|
| Before restore checkpoint | 2,767 | 162,784 |
| After Google v1 restore checkpoint | 5,845 | 175,176 |
| After ZIP restore checkpoint | 11,082 | 256,077 |
| After manual recovery undo | 16,202 | 239,517 |

The 48,044-byte local test WAV yielded a **48,380–48,381-byte logical cloud checkpoint estimate**, but the *measured* browser storage increase was much smaller and engine-dependent. This is expected because browsers may share Blob backing storage and use different quota accounting.

A follow-up browser acceptance test simulated **persistent LocalStorage write/remove failures** during Google v1 restore. It verified that the pending-recovery marker remained in IndexedDB and that the previous songs, local media, settings, and marker state were safely recovered on a clean restart in **both Chromium and Firefox**. This scenario passed in [GitHub Actions run 44731307078](https://github.com/LlamaHasCandy/LocalBox/actions/runs/44731307078).

### Browser-specific observations

- **Chromium:** Warns that the CSS `appearance: slider-vertical` keyword is nonstandard and may be removed; this relates to the EQ controls and should be handled in a separate UI PR.
- **Firefox:** Reports that the document is rendered in Quirks Mode. Address the HTML doctype/layout behavior separately without changing Phase 1 persistence.
- Google Identity script errors in the run are expected because the network request is deliberately blocked by test interception.
- `navigator.storage.estimate()` does not promise exact physical disk consumption, and no realistic large library stress/quota test is complete.

### Still required before merge

- An end-to-end browser trial with a disposable **actual Google Drive account and saved cloud-save.json**.
- Storage quota tests with larger media libraries, corruption cases, and interrupted browser processes.
- Cross-device library ID propagation tests using separate origin/profile ZIP imports.
- Patch and Newsy review of the three-checkpoint retention default and whether an explicit checkpoint management UI is needed.

