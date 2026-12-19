use std::{env, fs, path::PathBuf};
use base64::{Engine as _, engine::general_purpose::STANDARD};

fn main() {
    let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap());
    let html_path = root.join("../winter-beta.html");
    println!("cargo:rerun-if-changed={}", html_path.display());
    println!("cargo:rerun-if-changed=desktop-shell.html");
    println!("cargo:rerun-if-changed=desktop-shell.css");
    println!("cargo:rerun-if-changed=desktop-shell.js");
    let html = fs::read_to_string(&html_path).expect("Read Winter Beta");
    let dist = root.join("../desktop-dist");
    fs::create_dir_all(&dist).expect("Create desktop assets");
    let page = if html.trim_start().to_ascii_lowercase().starts_with("<!doctype") {
        html.clone()
    } else {
        format!("<!DOCTYPE html>\n{html}")
    };
    assert!(page.contains("</head>") && page.contains("<body data-mode=\"local\">"));
    let page = page.replacen("</head>", "<link rel=\"stylesheet\" href=\"desktop-shell.css\">\n</head>", 1)
        .replacen("<body data-mode=\"local\">", &format!("<body data-mode=\"local\" class=\"lb-desktop\">\n{}", include_str!("desktop-shell.html")), 1)
        .replacen("</body>", "<script src=\"desktop-shell.js\"></script>\n</body>", 1);
    println!("cargo:rerun-if-changed=discord-presence.js");
    assert!(page.contains("// BOOT"), "Missing playback integration anchor");
    let page = page.replacen("// BOOT", &format!("{}\n// BOOT", include_str!("discord-presence.js")), 1);
    println!("cargo:rerun-if-changed=native-visualizer.js");
    let page = page.replacen("// BOOT", &format!("{}\n// BOOT", include_str!("native-visualizer.js")), 1);
    fs::write(dist.join("index.html"), page).expect("Write desktop frontend");
    fs::write(dist.join("desktop-shell.css"), include_str!("desktop-shell.css")).unwrap();
    fs::write(dist.join("desktop-shell.js"), include_str!("desktop-shell.js")).unwrap();

    let prefix = "data:image/svg+xml;base64,";
    let data = html.lines()
        .find(|line| line.contains("rel=\"icon\"") && line.contains(prefix))
        .and_then(|line| line.split_once(prefix))
        .and_then(|(_, tail)| tail.split('"').next())
        .expect("Embedded SVG favicon");
    let svg = STANDARD.decode(data).expect("Decode SVG favicon");
    let tree = resvg::usvg::Tree::from_data(&svg, &resvg::usvg::Options::default()).expect("Parse SVG favicon");
    let mut pixmap = resvg::tiny_skia::Pixmap::new(256, 256).unwrap();
    let size = tree.size();
    resvg::render(&tree, resvg::tiny_skia::Transform::from_scale(256.0 / size.width(), 256.0 / size.height()), &mut pixmap.as_mut());
    let icons = root.join("icons");
    fs::create_dir_all(&icons).unwrap();
    pixmap.save_png(icons.join("icon.png")).expect("Write PNG icon");
    let icon = image::open(icons.join("icon.png")).expect("Read rendered PNG");
    icon.save(icons.join("icon.ico")).expect("Write Windows icon");
    fs::copy(icons.join("icon.png"), dist.join("app-icon.png")).unwrap();
    tauri_build::try_build(tauri_build::Attributes::new()
        .app_manifest(tauri_build::AppManifest::new().commands(&["discord_presence", "lookup_cover_art", "native_visualizer"])))
        .expect("Failed to configure LocalBox Tauri command permissions");
}
