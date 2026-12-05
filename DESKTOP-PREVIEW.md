# Local Box Music v0.8.2 — Listening Experience (development build)

This is a **work-in-progress feature branch**. The updated `winter-beta.html` is shared between the standalone browser HTML app and the Rust/Tauri desktop edition. It is not a final/stable release. The default `main` branch is unchanged.

## Features added in this first v0.8.2 build

- Permanent playlist reordering via drag handle, Alt + Arrow Up/Down, or tap-handle Move Up/Down actions. Only available while the playlist is sorted by **Playlist order**.
- Themed asynchronous confirmation, text-entry and info dialogs to replace native JavaScript `confirm()`, `prompt()` and `alert()` calls; supports keyboard focus and Escape.
- Fullscreen Now Playing opens in **Artwork** view by default, with artwork and lyrics icon switching and an independent queue drawer.
- Immersive synchronized lyrics in fullscreen, with typography, highlight transitions, artwork-driven background and click-to-seek; existing lyrics search modal also has improved styling.
- Resizable, collapsible queue with drag-to-reorder, Play Next, Move to End, Remove, Clear Upcoming and Save Queue as Playlist.
- Existing queue drag target logic corrected.
- v0.8.2 labels in the web Settings and desktop package.

## Test / run

From the repository root:

```powershell
git fetch origin
git switch feat/v0.8.2
cargo run --manifest-path src-tauri/Cargo.toml
```

Or open `winter-beta.html` directly in Chrome/Edge to inspect the shared browser UI. Note that `file://` mode disables the pre-existing YouTube features.

Test manually with a **backup of your library first**: playlist ordering after reload, reordering with duplicate tracks, dialogs and cancel behavior, album art, lyric seeking, queue operations, narrow windows and full-screen Escape behavior. Tauri requires Rust stable MSVC, Windows C++ build tools, Windows SDK and WebView2. The desktop shell still injects `discord-presence.js` at Cargo build time; Discord Rich Presence stays desktop-exclusive.

## Important notes

The JavaScript has passed syntax checks, but this version has **not yet passed end-to-end browser or Tauri visual/runtime testing**. Remaining v0.8.2 tasks: playback regression fixes, detailed accessibility/responsive review, real-device testing, and final release QA. The local IndexedDB database name and version were not changed intentionally, so existing stored music should be retained on the same app origin. Always back up before testing large changes.

Google sign-in may be restricted by embedded browsers. The older native UI experiment is not part of this release. This branch does not implement Spotify audio downloads or a new audio engine.
