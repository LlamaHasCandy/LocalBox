#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use discord_rich_presence::{activity::{Activity, ActivityType, Assets, Timestamps}, DiscordIpc, DiscordIpcClient};
use std::sync::{Arc, Mutex};
use tauri::State;

const APP_ID: &str = "1578605542492872875";
#[derive(Default)]
struct Presence(Arc<Mutex<Option<DiscordIpcClient>>>);

fn clean(text: String) -> String {
    let value: String = text.chars().filter(|c| !c.is_control()).take(128).collect();
    if value.trim().is_empty() { "Unknown".into() } else { value }
}

#[tauri::command]
async fn discord_presence(state: State<'_, Presence>, enabled: bool, title: String, artist: String, album: String, winter: bool, start: Option<i64>, end: Option<i64>) -> Result<(), String> {
    let shared = state.0.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut guard = shared.lock().map_err(|_| "RPC state unavailable".to_string())?;
        if !enabled {
            if let Some(mut client) = guard.take() {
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
        let mut activity = Activity::new().activity_type(ActivityType::Listening)
            .details(title).state(description)
            .assets(Assets::new().large_image(if winter { "winter" } else { "localbox" }).large_text("Local Box Music"));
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
        .invoke_handler(tauri::generate_handler![discord_presence])
        .run(tauri::generate_context!())
        .expect("Local Box desktop failed to start");
}
