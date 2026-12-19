#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use discord_rich_presence::{activity::{Activity, ActivityType, Assets, Timestamps}, DiscordIpc, DiscordIpcClient};
use std::sync::{Arc, Mutex};
use tauri::State;
mod native_visualizer;
use native_visualizer::{NativeVisualizer, native_visualizer};

const APP_ID: &str = "1578605542492872875";
#[derive(Default)]
struct Presence(Arc<Mutex<Option<DiscordIpcClient>>>);


#[derive(Default)]
struct ArtworkLookup {
    gate: Mutex<()>,
    last_request: Mutex<Option<std::time::Instant>>,
    client: Mutex<Option<reqwest::blocking::Client>>,
}

fn normalized(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

fn valid_mbid(id: &str) -> bool {
    id.len() == 36 && id.bytes().enumerate().all(|(i,b)| {
        if matches!(i, 8|13|18|23) { b == b'-' } else { b.is_ascii_hexdigit() }
    })
}

fn quoted_query(value: &str) -> String {
    let escaped = value.replace('\\', "\\\\").replace('"', "\\\"");
    format!("\"{escaped}\"")
}


fn valid_deezer_cover(url: &str) -> bool {
    let Some(tail) = url.strip_prefix("https://cdn-images.dzcdn.net/images/cover/") else { return false; };
    let Some((hash, file)) = tail.split_once('/') else { return false; };
    hash.len() == 32 && hash.bytes().all(|b| b.is_ascii_hexdigit())
        && file == "500x500-000000-80-0-0.jpg"
}

fn deezer_cover(client: &reqwest::blocking::Client, artist: &str, album: &str) -> Result<Option<String>, String> {
    let query = format!("{artist} {album}");
    let response = client.get("https://api.deezer.com/search/album")
        .query(&[("q", query.as_str()), ("limit", "25")])
        .send().map_err(|_| "Deezer request failed".to_string())?;
    if !response.status().is_success() { return Err("Deezer unavailable".into()); }
    let data: serde_json::Value = response.json().map_err(|_| "Invalid Deezer response".to_string())?;
    if data.get("error").is_some() { return Err("Deezer API error".into()); }
    let Some(albums) = data["data"].as_array() else { return Err("Invalid Deezer album list".into()); };
    for item in albums {
        if normalized(item["title"].as_str().unwrap_or("")) != normalized(album)
            || normalized(item["artist"]["name"].as_str().unwrap_or("")) != normalized(artist) { continue; }
        if let Some(url) = item["cover_big"].as_str().filter(|url| valid_deezer_cover(url)) {
            return Ok(Some(url.to_owned()));
        }
        // Some search responses omit cover_big; fetch the matched album itself.
        if let Some(id) = item["id"].as_u64() {
            let response = client.get(format!("https://api.deezer.com/album/{id}"))
                .send().map_err(|_| "Deezer album request failed".to_string())?;
            if !response.status().is_success() { continue; }
            let detail: serde_json::Value = response.json().map_err(|_| "Invalid Deezer album response".to_string())?;
            if normalized(detail["title"].as_str().unwrap_or("")) == normalized(album)
                && normalized(detail["artist"]["name"].as_str().unwrap_or("")) == normalized(artist) {
                if let Some(url) = detail["cover_big"].as_str().filter(|url| valid_deezer_cover(url)) {
                    return Ok(Some(url.to_owned()));
                }
            }
        }
    }
    Ok(None)
}

#[cfg(test)]
mod artwork_tests {
    use super::*;
    #[test]
    fn deezer_allowlist() {
        assert!(valid_deezer_cover("https://cdn-images.dzcdn.net/images/cover/7ce6b8452fae425557067db6e6a1cad5/500x500-000000-80-0-0.jpg"));
        assert!(!valid_deezer_cover("https://cdn-images.dzcdn.net/images/artist/7ce6b8452fae425557067db6e6a1cad5/500x500-000000-80-0-0.jpg"));
        assert!(!valid_deezer_cover("https://cdn-images.dzcdn.net.evil.example/images/cover/7ce6b8452fae425557067db6e6a1cad5/500x500-000000-80-0-0.jpg"));
    }
}

#[tauri::command]
async fn lookup_cover_art(state: State<'_, Arc<ArtworkLookup>>, artist: String, album: String) -> Result<Option<String>, String> {
    if artist.trim().is_empty() || album.trim().is_empty() || artist.chars().count() > 256 || album.chars().count() > 256 {
        return Ok(None);
    }
    let shared = Arc::clone(state.inner());
    tauri::async_runtime::spawn_blocking(move || {
        // Serialize requests and enforce MusicBrainz's one-request-per-second limit.
        // The frontend also allows only one outstanding lookup.
        let _gate = shared.gate.lock().map_err(|_| "Artwork lookup unavailable".to_string())?;
        let client = {
            let mut cached = shared.client.lock().map_err(|_| "Artwork network unavailable".to_string())?;
            if let Some(client) = cached.as_ref() { client.clone() } else {
            let client = reqwest::blocking::Client::builder()
            .timeout(std::time::Duration::from_secs(4))
            .user_agent("LocalBoxMusic/0.8.2 (https://github.com/LlamaHasCandy/LocalBox)")
            .redirect(reqwest::redirect::Policy::none())
            .build().map_err(|_| "Artwork network unavailable".to_string())?;
            *cached = Some(client.clone());
            client
            }
        };
        {
            let mut last = shared.last_request.lock().map_err(|_| "Artwork lookup unavailable".to_string())?;
            if let Some(previous) = *last {
                if let Some(wait) = std::time::Duration::from_millis(1100).checked_sub(previous.elapsed()) { std::thread::sleep(wait); }
            }
            *last = Some(std::time::Instant::now());
        }
        let started = std::time::Instant::now();
        match deezer_cover(&client, &artist, &album) {
            Ok(Some(url)) => { eprintln!("[RPC artwork] Deezer match in {} ms", started.elapsed().as_millis()); return Ok(Some(url)); },
            Ok(None) => eprintln!("[RPC artwork] Deezer: no exact cover match; trying MusicBrainz"),
            Err(_) => eprintln!("[RPC artwork] Deezer unavailable; trying MusicBrainz"),
        }
        let query = format!("artist:{} AND release:{}", quoted_query(&artist), quoted_query(&album));
        let response = client.get("https://musicbrainz.org/ws/2/release/")
            .query(&[("query",query.as_str()),("fmt","json"),("limit","10")])
            .send().map_err(|_| "Artwork lookup failed".to_string())?;
        if !response.status().is_success() { return Err("Artwork provider unavailable".into()); }
        let data: serde_json::Value = response.json().map_err(|_| "Invalid artwork response".to_string())?;
        let Some(releases) = data["releases"].as_array() else { return Ok(None); };
        let expected_artist = normalized(&artist);
        let expected_album = normalized(&album);
        for release in releases {
            let title = release["title"].as_str().unwrap_or("");
            if normalized(title) != expected_album { continue; }
            let Some(credits) = release["artist-credit"].as_array() else { continue; };
            let credited = credits.iter().map(|c| format!("{}{}", c["name"].as_str().or_else(||c["artist"]["name"].as_str()).unwrap_or(""),c["joinphrase"].as_str().unwrap_or(""))).collect::<Vec<_>>().join("");
            if normalized(&credited) != expected_artist { continue; }
            let Some(id) = release["id"].as_str().filter(|id| valid_mbid(id)) else { continue; };
            let url = format!("https://coverartarchive.org/release/{id}/front-250");
            // CAA redirects to the actual public image; no download or upload needed.
            let check = client.head(&url).send().map_err(|_| "Artwork availability check failed".to_string())?;
            if check.status().is_success() || check.status().is_redirection() { eprintln!("[RPC artwork] MusicBrainz match in {} ms", started.elapsed().as_millis()); return Ok(Some(url)); }
            if check.status().as_u16() != 404 { return Err("Artwork provider unavailable".into()); }
        }
        Ok(None)
    }).await.map_err(|e| e.to_string())?
}

fn clean(text: String) -> String {
    let value: String = text.chars().filter(|c| !c.is_control()).take(128).collect();
    if value.trim().is_empty() { "Unknown".into() } else { value }
}

#[tauri::command]
async fn discord_presence(state: State<'_, Presence>, enabled: bool, keep_connected: bool, artwork_url: Option<String>, title: String, artist: String, album: String, winter: bool, start: Option<i64>, end: Option<i64>) -> Result<(), String> {
    let shared = state.0.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut guard = shared.lock().map_err(|_| "RPC state unavailable".to_string())?;
        if !enabled {
            if keep_connected {
                if let Some(client) = guard.as_mut() {
                    if let Err(error) = client.clear_activity() {
                        if let Some(mut failed) = guard.take() { let _ = failed.close(); }
                        return Err(error.to_string());
                    }
                }
            } else if let Some(mut client) = guard.take() {
                let _ = client.clear_activity();
                let _ = client.close();
            }
            return Ok(());
        }
        if guard.is_none() {
            let mut client = DiscordIpcClient::new(APP_ID);
            client.connect().map_err(|e| e.to_string())?;
            *guard = Some(client);
        }
        let title = clean(title);
        let description = clean(if album.trim().is_empty() { artist } else { format!("{artist} — {album}") });
        // Only accept fixed public YouTube, Deezer and Cover Art Archive URL shapes.
        let public_artwork = artwork_url.as_deref().filter(|url| {
            valid_deezer_cover(url) || url.strip_prefix("https://coverartarchive.org/release/").and_then(|tail| tail.strip_suffix("/front-250")).is_some_and(valid_mbid) || url.strip_prefix("https://img.youtube.com/vi/")
                .and_then(|tail| tail.strip_suffix("/hqdefault.jpg"))
                .is_some_and(|id| id.len() == 11 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-'))
        });
        let image = public_artwork.unwrap_or(if winter { "winter" } else { "localbox" });
        let mut activity = Activity::new().activity_type(ActivityType::Listening)
            .details(title).state(description)
            .assets(Assets::new().large_image(image).large_text("LocalBox Music"));
        if let (Some(s), Some(e)) = (start, end) {
            if s > 0 && e > s { activity = activity.timestamps(Timestamps::new().start(s).end(e)); }
        }
        let result = guard.as_mut().unwrap().set_activity(activity).map_err(|e| e.to_string());
        if result.is_err() {
            if let Some(mut client) = guard.take() { let _ = client.close(); }
        }
        result
    }).await.map_err(|e| e.to_string())?
}

fn main() {
    tauri::Builder::default()
        .manage(Presence::default())
        .manage(NativeVisualizer::default())
        .manage(Arc::new(ArtworkLookup::default()))
        .invoke_handler(tauri::generate_handler![discord_presence, lookup_cover_art, native_visualizer])
        .build(tauri::generate_context!())
        .expect("LocalBox desktop failed to start")
        .run(|app, event| {
            if matches!(event, tauri::RunEvent::Exit) {
                use tauri::Manager;
                let state = app.state::<Presence>();
                if let Ok(mut guard) = state.0.lock() {
                    if let Some(mut client) = guard.take() {
                        let _ = client.clear_activity();
                        let _ = client.close();
                    }
                };
            }
        });
}
