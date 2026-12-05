# Local Box Native 0.2

An experimental fully Rust-rendered alternative to the WebView2 edition. The original Winter Beta v3 HTML in `winter-beta.html` is used as a reference, not displayed by the native app.

## Windows run

```powershell
git fetch origin
git switch feat/native-ui
git pull --ff-only
cargo run --release --manifest-path native/Cargo.toml
```

This builds a standalone Rust app with **eframe/egui 0.33.3**, **Rodio 0.21.1** and **Lofty 0.22.4**. It uses the native audio device and reads existing music files directly.

## Visual references

The `assets/html-reference-*.svg` files recreate the source HTML's 280px sidebar, center library, 292px right artwork/queue panel, 96px bottom player, and Winter Beta gradient, using the actual HTML color tokens. They are *design reference illustrations*, not a screenshot or a bitmap used as the UI. `assets/icons/*.svg` contains individually rendered icons, including six taken directly from the source HTML. They render natively via egui's SVG loader. The original embedded favicon artwork supplies the app's Windows taskbar icon.

## Screens and features (first native port)

- Library, Search, Favorites, History, Account, Playlists, Queue, Settings and Now Playing
- Native file and folder import, drag and drop, persistent JSON catalog, metadata/album art from local files
- Native play/pause, queue, previous/next, seek, volume, repeat, shuffle and playback history
- Sidebar playlists; create, rename, add/remove song and delete; track metadata editing; bulk selection
- Album cover and thumbnails, right Up Next / Lyrics tabs
- Sidecar .lrc synchronized lyrics, plain text lyrics, and manual lyric file import
- **Real native five-band EQ** with presets and live update
- Theme choices: Forest, Winter Beta, Dark and Light
- Opt-in Discord Rich Presence using the configured application ID
- Sleep timer, JSON catalog backup export and restore, file references only (original audio is not removed)

## Incomplete vs. HTML

Not yet one-to-one parity: Google Drive login/cloud sync, background uploads and elaborate dynamic wallpaper, the original reactive FFT visualizer (bars currently animate rather than meter the signal), smart shuffle, MP4 video window, ZIP imports, playlist artwork editor, Spotify-style card layout, and media-key/system media-session integration are not yet implemented or tested in this native version. Native libraries are separate from the browser's IndexedDB and do not automatically transfer playlists.

The Windows CI pipeline runs cargo check and a release build, but the UI still needs visual QA on an actual PC. Provide screenshots showing which elements differ from the HTML.

## Layout and sources

- `src/main.rs`: native windows, layout and interaction
- `src/visual.rs`: HTML-derived vector controls and shared SVG widgets
- `src/model.rs`: disk library, metadata, playlists and persistence
- `src/audio.rs` and `src/eq.rs`: Rodio player and 5-band audio DSP
- `src/lyrics.rs`: LRC/txt parsing
