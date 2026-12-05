# Local Box Desktop Preview 0.3.0

The desktop branch uses winter-beta.html, an unchanged copy of Winter Beta v3, and injects the desktop shell at build time. main.html and the main branch are unchanged. The application identifier stays the same so the existing WebView2 storage origin should be retained; back up the library before updating.

Run from the repository root:

```powershell
git pull --ff-only
cargo run --manifest-path src-tauri/Cargo.toml
```

Windows requirements: Rust stable MSVC, Visual Studio C++ Build Tools and Windows SDK, and WebView2 Runtime. No npm required.

Changes: current Winter interface, SVG-derived native icon, custom theme-aware titlebar with dragging and minimize/maximize/close. Window commands are restricted to the local main window. Existing WebView audio and storage remain in use. Google sign-in may fail in embedded browsers. Native filesystem music storage, Windows media session, installers and a Rust audio engine are not included yet. The existing frontend retains its known issues and external scripts; do not expose privileged native APIs without a security review.

Test imports, persistence, playback, EQ, lyrics, drag/drop, titlebar controls, resizing, fullscreen and RAM usage. This revision has not been compiled on Windows.

## Discord Rich Presence (0.3)
Enable in Settings for each session. Requires the Discord desktop client. Local audio/video only; paused/idle clears activity. Sends title, artist, album and approximate progress, not files. Uses application ID 1578605542492872875 and optional uploaded asset keys localbox and winter. No token required. Windows compile and live Discord test pending.
