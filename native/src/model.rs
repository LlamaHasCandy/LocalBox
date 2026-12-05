use lofty::prelude::{Accessor, AudioFile, TaggedFileExt};
use lofty::probe::read_from_path;
use serde::{Deserialize, Serialize};
use std::collections::{HashSet, HashMap};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Theme {
    #[default]
    Forest,
    Dark,
    Winter,
    Light,
}

impl Theme {
    pub const ALL: [Theme; 4] = [Theme::Forest, Theme::Dark, Theme::Winter, Theme::Light];
    pub fn name(self) -> &'static str {
        match self {
            Theme::Forest => "Forest",
            Theme::Dark => "Dark",
            Theme::Winter => "Winter Beta",
            Theme::Light => "Light",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Song {
    pub path: PathBuf,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration_ms: u64,
    pub added_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Playlist {
    pub name: String,
    #[serde(default)]
    pub songs: Vec<PathBuf>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Library {
    pub songs: Vec<Song>,
    pub favorites: HashSet<PathBuf>,
    pub history: Vec<PathBuf>,
    pub playlists: Vec<Playlist>,
    pub theme: Theme,
    pub volume: f32,
    pub shuffle: bool,
    pub repeat: bool,
    pub eq_bands: [f32;5],
    pub eq_bypass: bool,
    pub lyric_files: HashMap<PathBuf, PathBuf>,
    pub bg_hue: f32,
    pub sort_mode: String,
}

impl Default for Library {
    fn default() -> Self {
        Self {
            songs: Vec::new(),
            favorites: HashSet::new(),
            history: Vec::new(),
            playlists: Vec::new(),
            theme: Theme::default(),
            volume: 0.8,
            shuffle: false,
            repeat: false,
            eq_bands: [0.0;5], eq_bypass: false,
            lyric_files: HashMap::new(), bg_hue: 0.0,
            sort_mode: "recent".into(),
        }
    }
}

pub fn data_path() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("LocalBox")
        .join("native-library.json")
}

impl Library {
    pub fn load() -> Self {
        let Ok(data) = std::fs::read(data_path()) else { return Self::default(); };
        serde_json::from_slice::<Library>(&data).unwrap_or_default()
    }

    pub fn save(&self) -> Result<(), String> {
        let path = data_path();
        std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
        let data = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        // This catalog contains paths and metadata, NOT copies of audio files.
        std::fs::write(path, data).map_err(|e| e.to_string())
    }

    pub fn add_path(&mut self, path: PathBuf) -> bool {
        if !is_audio(&path) || self.songs.iter().any(|song| song.path == path) {
            return false;
        }
        let stem = path.file_stem().and_then(|name| name.to_str()).unwrap_or("Unknown").to_owned();
        let mut song = Song {
            path: path.clone(),
            title: stem,
            artist: "Unknown artist".to_owned(),
            album: "Unknown album".to_owned(),
            duration_ms: 0,
            added_at: SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs(),
        };
        if let Ok(tagged) = read_from_path(&path) {
            song.duration_ms = tagged.properties().duration().as_millis() as u64;
            if let Some(tag) = tagged.primary_tag().or_else(|| tagged.first_tag()) {
                if let Some(title) = tag.title() { if !title.trim().is_empty() { song.title = title.into_owned(); } }
                if let Some(artist) = tag.artist() { if !artist.trim().is_empty() { song.artist = artist.into_owned(); } }
                if let Some(album) = tag.album() { if !album.trim().is_empty() { song.album = album.into_owned(); } }
            }
        }
        self.songs.push(song);
        true
    }

    pub fn add_paths(&mut self, paths: impl IntoIterator<Item = PathBuf>) -> usize {
        paths.into_iter().filter(|p| self.add_path(p.clone())).count()
    }

    pub fn add_folder(&mut self, root: &Path) -> usize {
        let paths = walkdir::WalkDir::new(root).follow_links(false).max_depth(24)
            .into_iter().filter_map(Result::ok)
            .filter(|entry| entry.file_type().is_file())
            .filter(|entry| is_audio(entry.path()))
            .take(10000)
            .map(|entry| entry.path().to_path_buf())
            .collect::<Vec<_>>();
        self.add_paths(paths)
    }

    pub fn mark_played(&mut self, path: &Path) {
        self.history.retain(|old| old != path);
        self.history.insert(0, path.to_path_buf());
        self.history.truncate(150);
    }

    pub fn toggle_favorite(&mut self, path: &Path) {
        if !self.favorites.remove(path) {
            self.favorites.insert(path.to_path_buf());
        }
    }
}

pub fn is_audio(path: &Path) -> bool {
    path.extension().and_then(|s| s.to_str())
        .map(|s| matches!(s.to_ascii_lowercase().as_str(), "mp3" | "flac" | "wav" | "ogg" | "m4a" | "aac" | "mp4"))
        .unwrap_or(false)
}

pub fn cover_data(path: &Path) -> Option<Vec<u8>> {
    let tagged = read_from_path(path).ok()?;
    tagged.primary_tag().or_else(|| tagged.first_tag())?
        .pictures().first().map(|pic| pic.data().to_vec())
}
