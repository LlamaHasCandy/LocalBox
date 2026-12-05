# Local Box Native — v0.1 preview

A real **Rust-rendered application**. It does not load, host, or render the HTML frontend. This is a separate native prototype in `native/`; the working Tauri version remains in `src-tauri/`.

## Run on Windows

Install Rust stable (MSVC toolchain), Visual Studio C++ Build Tools and Windows SDK. In PowerShell from the LocalBox repository:

```powershell
git fetch origin
git switch feat/native-ui
git pull --ff-only
cargo run --release --manifest-path native/Cargo.toml
```

First build downloads dependencies and can be substantial. No Node.js, browser, WebView2, Tauri, or frontend web server is needed.

## Native features

- Three-pane library, sidebar playlists, album artwork, queue and persistent bottom player.
- Theme variants: Forest (like the current green screenshot), Winter Beta (purple/icy), Dark and Light.
- Native folder and music file importing, drag-and-drop from Explorer.
- Metadata and cover art from audio files, using Lofty.
- Local Rodio playback, play/pause, previous/next, seeking, volume, shuffle, repeat queue.
- Search, sorting, favorites, playback history and editable playlists.
- Persistent catalog in your OS app-data folder. Audio remains at its original path; moving a track will break its link until reimported.
- Optional native Discord Rich Presence (off by default each launch).

## Known limits

This is a functional first port, **not visual or feature parity yet**. The HTML implementation remains the reference. In particular: 5-band EQ, lyrics, smart shuffle, live spectral visualizer, custom image backgrounds, Google Drive, ZIP uploads and Spotify-style playlist cover editor have **not** been implemented natively. The animated bars are decorative, not an audio-level meter. This preview does not import browser IndexedDB libraries or settings; music must be imported again. Album covers require usable embedded metadata. Seek support depends on the decoder and audio format.

Native Rust UI visual fidelity uses egui immediate-mode widgets rather than pixel-perfect HTML/CSS. Screenshots of mismatches and Windows compile errors are useful for refinements.

## Source files

- `src/main.rs` — native UI, themes, interaction, and Discord integration
- `src/model.rs` — music metadata, import, persistence, playlists
- `src/audio.rs` — Rodio audio playback

The experimental branch changes no files on the `main` branch.
