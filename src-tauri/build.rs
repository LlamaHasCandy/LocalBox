use std::{env, fs, path::PathBuf};
use base64::{Engine as _, engine::general_purpose::STANDARD};

fn main() {
    let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap());
    let html_path = root.join("../main.html");
    println!("cargo:rerun-if-changed={}", html_path.display());
    let html = fs::read_to_string(&html_path).expect("Read main.html");
    let dist = root.join("../desktop-dist");
    fs::create_dir_all(&dist).expect("Create desktop assets");
    // Reuse the web UI. Add a standards-mode doctype if absent.
    let page = if html.trim_start().to_ascii_lowercase().starts_with("<!doctype") {
        html.clone()
    } else {
        format!("<!DOCTYPE html>\n{html}")
    };
    fs::write(dist.join("index.html"), page).expect("Write desktop frontend");

    // Derive the Windows icon from the existing embedded favicon.
    let prefix = "data:image/png;base64,";
    let icon_data = html.lines()
        .find(|line| line.contains("rel=\"icon\"") && line.contains(prefix))
        .and_then(|line| line.split_once(prefix))
        .and_then(|(_, tail)| tail.split('"').next())
        .expect("Embedded PNG favicon");
    let png = STANDARD.decode(icon_data).expect("Decode favicon");
    let icon = image::load_from_memory(&png).expect("Read favicon")
        .resize_exact(256, 256, image::imageops::FilterType::Lanczos3);
    let icons = root.join("icons");
    fs::create_dir_all(&icons).expect("Create icon directory");
    icon.save(icons.join("icon.ico")).expect("Write Windows icon");
    icon.save(icons.join("icon.png")).expect("Write PNG icon");

    tauri_build::build();
}
