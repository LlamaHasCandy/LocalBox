# Local Box Desktop Preview (0.1.0)

This experimental Tauri 2 shell uses the existing root main.html as its frontend, copied into desktop-dist by Cargo's build script. The original HTML is unchanged. On Windows it uses the system WebView2 runtime; audio, playlists, EQ, and storage still use the web implementation. No custom privileged Rust commands or filesystem permissions are exposed.

## Windows prerequisites

- Rust stable with the MSVC toolchain.
- Visual Studio Build Tools with Desktop development with C++ and Windows SDK.
- Microsoft Edge WebView2 Runtime.

From the repository root:

```powershell
cargo run --manifest-path src-tauri/Cargo.toml
```

For an optimized standalone executable:

```powershell
cargo build --release --manifest-path src-tauri/Cargo.toml
.\src-tauri\target\release\localbox-desktop.exe
```

No Node.js or npm is needed. Generated assets and icons are ignored by Git. The Cargo.lock generated on first build should be committed once the Windows build is verified.

## First test

Import a legally owned audio file; test playback, seeking, EQ and playlists. Restart the app and check library persistence. Desktop storage is separate from Chrome's storage; use the existing backup/import feature if compatible. Test drag and drop (native interception is disabled to allow HTML drop handlers), window resizing and media keys.

This is a webview preview, not a Rust audio engine. Folder import, native filesystem library, native media integration, account login, installers and ARM64 testing are not guaranteed. Google sign-in may reject embedded webviews. The existing HTML is used with inline scripts and no CSP in this initial preview; do not expose privileged native APIs until a restrictive security policy and frontend review are in place.
