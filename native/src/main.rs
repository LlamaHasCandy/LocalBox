mod audio;
mod eq;
mod lyrics;
mod model;
mod visual;

use audio::AudioEngine;
use discord_rich_presence::{
    activity::{Activity, ActivityType, Assets, Timestamps},
    DiscordIpc, DiscordIpcClient,
};
use eframe::egui::{self, Align, Color32, Context, FontFamily, FontId, RichText, Stroke, TextureHandle, Ui, Vec2};
use model::{cover_data, Library, Song, Theme};
use std::{
    collections::HashMap,
    path::PathBuf,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const DISCORD_APP_ID: &str = "1578605542492872875";

fn rgb(r: u8, g: u8, b: u8) -> Color32 { Color32::from_rgb(r, g, b) }

#[derive(Clone, Copy)]
struct Palette {
    base: Color32,
    panel: Color32,
    raised: Color32,
    selected: Color32,
    text: Color32,
    muted: Color32,
    accent: Color32,
    line: Color32,
}

impl Palette {
    fn for_theme(theme: Theme) -> Self {
        match theme {
            Theme::Forest => Self {
                base: rgb(8, 18, 10), panel: rgb(22, 41, 25), raised: rgb(31, 48, 32),
                selected: rgb(37, 39, 39), text: rgb(249, 250, 248),
                muted: rgb(162, 170, 165), accent: rgb(61, 220, 121), line: rgb(52, 73, 55),
            },
            Theme::Winter => Self {
                base: rgb(1, 30, 111), panel: rgb(41, 38, 92), raised: rgb(41, 71, 141),
                selected: rgb(40, 75, 157), text: rgb(248, 251, 255),
                muted: rgb(213, 228, 255), accent: rgb(155, 220, 255), line: rgb(84, 78, 142),
            },
            Theme::Light => Self {
                base: rgb(220, 226, 231), panel: rgb(252, 253, 255), raised: rgb(236, 240, 244),
                selected: rgb(219, 226, 236), text: rgb(25, 30, 33),
                muted: rgb(95, 104, 110), accent: rgb(34, 160, 100), line: rgb(212, 218, 227),
            },
            Theme::Dark => Self {
                base: rgb(6, 7, 9), panel: rgb(20, 21, 24), raised: rgb(30, 32, 36),
                selected: rgb(42, 44, 51), text: Color32::WHITE,
                muted: rgb(166, 169, 177), accent: rgb(30, 215, 96), line: rgb(56, 59, 63),
            },
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
enum Screen {
    Library,
    Search,
    Favorites,
    History,
    Playlist(String),
    Settings,
    Account,
    Queue,
    NowPlaying,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Sort {
    RecentlyAdded,
    Title,
    Artist,
}

impl Sort {
    fn name(self) -> &'static str {
        match self {
            Self::RecentlyAdded => "Recently added",
            Self::Title => "Title",
            Self::Artist => "Artist",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RightTab { Queue, Lyrics }

struct LocalBox {
    library: Library,
    audio: Option<AudioEngine>,
    current: Option<PathBuf>,
    queue: Vec<PathBuf>,
    queue_index: usize,
    finished: bool,
    screen: Screen,
    sort: Sort,
    query: String,
    new_playlist: String,
    artwork_path: Option<PathBuf>,
    artwork: Option<TextureHandle>,
    status: String,
    rpc_enabled: bool,
    rpc_client: Option<DiscordIpcClient>,
    rpc_last: String,
    rpc_last_sent: Instant,
    right_tab: RightTab,
    collapsed: bool,
    cover_cache: HashMap<PathBuf, Option<TextureHandle>>,
    lyric_for: Option<PathBuf>,
    lyric_lines: Vec<lyrics::LyricLine>,
    create_playlist_open: bool,
    confirm_remove: Option<PathBuf>,
    rename_from: Option<String>,
    edit_metadata: Option<PathBuf>,
    edit_title: String,
    edit_artist: String,
    edit_album: String,
    selected: std::collections::HashSet<PathBuf>,
    playlist_view_action: Option<String>,
    status_open: bool,
    sleep_deadline: Option<Instant>,
    confirm_playlist_remove: Option<String>,
}

impl LocalBox {
    fn new(ctx: &eframe::CreationContext<'_>) -> Self {
        install_windows_font(&ctx.egui_ctx);
        egui_extras::install_image_loaders(&ctx.egui_ctx);
        let library = Library::load();
        let volume = library.volume;
        let (mut audio, status) = match AudioEngine::new(volume) {
            Ok(player) => (Some(player), "Ready • Native Rust audio".to_owned()),
            Err(e) => (None, format!("No audio device detected: {e}")),
        };
        if let Some(a) = &mut audio { a.set_eq(library.eq_bands, library.eq_bypass); }
        Self {
            library, audio, current: None, queue: Vec::new(), queue_index: 0,
            finished: false, screen: Screen::Library, sort: Sort::RecentlyAdded,
            query: String::new(), new_playlist: String::new(), artwork_path: None,
            artwork: None, status, rpc_enabled: false, rpc_client: None,
            rpc_last: String::new(), rpc_last_sent: Instant::now() - Duration::from_secs(60),
            right_tab: RightTab::Queue, collapsed: false,
            cover_cache: HashMap::new(), lyric_for: None, lyric_lines: Vec::new(),
            create_playlist_open: false, confirm_remove: None, rename_from: None,
            edit_metadata: None, edit_title: String::new(), edit_artist: String::new(), edit_album: String::new(),
            selected: std::collections::HashSet::new(), playlist_view_action: None, status_open: false,
            sleep_deadline: None, confirm_playlist_remove: None,
        }
    }

    fn persist(&mut self) {
        if let Err(e) = self.library.save() { self.status = format!("Couldn't save library: {e}"); }
    }

    fn add_files(&mut self) {
        let paths = rfd::FileDialog::new()
            .add_filter("Music", &["mp3", "flac", "wav", "ogg", "m4a", "aac", "mp4"])
            .pick_files();
        if let Some(paths) = paths {
            let n = self.library.add_paths(paths);
            self.persist();
            self.status = format!("Imported {n} track(s) • Audio stays on your disk");
            self.screen = Screen::Library;
        }
    }

    fn add_folder(&mut self) {
        if let Some(path) = rfd::FileDialog::new().pick_folder() {
            let n = self.library.add_folder(&path);
            self.persist();
            self.status = format!("Imported {n} track(s) from {}", path.display());
            self.screen = Screen::Library;
        }
    }

    fn selected_paths(&self) -> Vec<PathBuf> {
        let mut songs: Vec<&Song> = self.library.songs.iter().filter(|s| {
            let in_screen = match &self.screen {
                Screen::Library | Screen::Search | Screen::Settings | Screen::Account | Screen::NowPlaying | Screen::Queue => true,
                Screen::Favorites => self.library.favorites.contains(&s.path),
                Screen::History => self.library.history.contains(&s.path),
                Screen::Playlist(name) => self.library.playlists.iter()
                    .find(|p| p.name == *name)
                    .is_some_and(|p| p.songs.contains(&s.path)),
            };
            in_screen && {
                let q = self.query.trim().to_lowercase();
                q.is_empty() || s.title.to_lowercase().contains(&q)
                    || s.artist.to_lowercase().contains(&q)
                    || s.album.to_lowercase().contains(&q)
            }
        }).collect();
        match self.sort {
            Sort::RecentlyAdded => songs.sort_by_key(|s| std::cmp::Reverse(s.added_at)),
            Sort::Title => songs.sort_by_key(|s| s.title.to_lowercase()),
            Sort::Artist => songs.sort_by_key(|s| s.artist.to_lowercase()),
        }
        songs.into_iter().map(|s| s.path.clone()).collect()
    }

    fn song(&self, path: &PathBuf) -> Option<&Song> {
        self.library.songs.iter().find(|s| &s.path == path)
    }

    fn play_selection(&mut self, path: PathBuf, visible: &[PathBuf]) {
        self.queue = visible.to_vec();
        self.queue_index = self.queue.iter().position(|p| p == &path).unwrap_or(0);
        self.play_path(path);
    }

    fn play_path(&mut self, path: PathBuf) {
        if self.audio.is_none() {
            match AudioEngine::new(self.library.volume) {
                Ok(mut player) => { player.set_eq(self.library.eq_bands, self.library.eq_bypass); self.audio = Some(player); },
                Err(e) => { self.status = format!("Audio device unavailable: {e}"); return; }
            }
        }
        if let Some(audio) = &mut self.audio {
            if let Err(e) = audio.play_file(&path) {
                self.status = format!("Couldn't play {}: {e}", path.display());
                return;
            }
        }
        self.library.mark_played(&path);
        self.current = Some(path);
        self.lyric_for = None;
        self.finished = false;
        self.persist();
    }

    fn play_all(&mut self) {
        let mut paths = self.selected_paths();
        if self.library.shuffle { shuffle_paths(&mut paths); }
        if let Some(first) = paths.first().cloned() {
            self.play_selection(first, &paths);
        } else {
            self.status = "Import some music first".to_owned();
        }
    }

    fn next_track(&mut self) {
        if self.queue.is_empty() { self.finished = true; return; }
        let next = self.queue_index + 1;
        if next < self.queue.len() {
            self.queue_index = next;
        } else if self.library.repeat {
            self.queue_index = 0;
        } else {
            self.finished = true;
            if let Some(a) = &mut self.audio { a.stop(); }
            return;
        }
        self.play_path(self.queue[self.queue_index].clone());
    }

    fn previous_track(&mut self) {
        if let Some(audio) = &self.audio {
            if audio.position().as_secs_f32() > 3.0 {
                let _ = audio.seek(0.0);
                return;
            }
        }
        self.queue_index = self.queue_index.saturating_sub(1);
        if let Some(path) = self.queue.get(self.queue_index).cloned() {
            self.play_path(path);
        }
    }

    fn toggle_play(&mut self) {
        if self.current.is_none() || self.finished { self.play_all(); }
        else if let Some(audio) = &self.audio { audio.toggle(); }
    }

    fn thumbnail(&mut self, ctx: &Context, path: &PathBuf) -> Option<TextureHandle> {
        if !self.cover_cache.contains_key(path) {
            let thumb = cover_data(path).and_then(|bytes| {
                let img = image::load_from_memory(&bytes).ok()?.resize(96, 96, image::imageops::FilterType::Triangle);
                let rgba = img.to_rgba8();
                Some(ctx.load_texture(
                    format!("thumb-{}", path.display()),
                    egui::ColorImage::from_rgba_unmultiplied(
                        [rgba.width() as usize, rgba.height() as usize], rgba.as_raw()
                    ), Default::default()
                ))
            });
            self.cover_cache.insert(path.clone(), thumb);
        }
        self.cover_cache.get(path).and_then(Clone::clone)
    }

    fn start_edit_metadata(&mut self, path: PathBuf) {
        if let Some(song) = self.song(&path).cloned() {
            self.edit_title = song.title.clone();
            self.edit_artist = song.artist.clone();
            self.edit_album = song.album.clone();
            self.edit_metadata = Some(path);
        }
    }

    fn refresh_artwork(&mut self, ctx: &Context) {
        if self.artwork_path == self.current { return; }
        self.artwork_path = self.current.clone();
        self.artwork = self.current.as_ref().and_then(|path| cover_data(path)).and_then(|data| {
            let mut image = image::load_from_memory(&data).ok()?;
            image = image.resize(512, 512, image::imageops::FilterType::Triangle);
            let rgba = image.to_rgba8();
            let size = [rgba.width() as usize, rgba.height() as usize];
            Some(ctx.load_texture("native-cover", egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()), Default::default()))
        });
    }

    fn set_visuals(&self, ctx: &Context, p: Palette) {
        let mut visuals = if self.library.theme == Theme::Light { egui::Visuals::light() } else { egui::Visuals::dark() };
        visuals.panel_fill = p.panel;
        visuals.window_fill = p.panel;
        visuals.extreme_bg_color = p.raised;
        visuals.widgets.inactive.bg_fill = p.raised;
        visuals.widgets.hovered.bg_fill = p.selected;
        visuals.widgets.active.bg_fill = p.selected;
        visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, p.text);
        visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, p.text);
        visuals.selection.bg_fill = p.accent.gamma_multiply(0.35);
        visuals.selection.stroke = Stroke::new(1.0_f32, p.accent);
        ctx.set_visuals(visuals);
    }

    fn sidebar(&mut self, ctx: &Context, p: Palette) {
        let width = if self.collapsed { 70.0 } else { 272.0 };
        egui::SidePanel::left("native_sidebar")
            .exact_width(width).resizable(false)
            .frame(panel_frame(p.panel))
            .show(ctx, |ui| {
                ui.add_space(9.0);
                ui.horizontal(|ui| {
                    if self.collapsed {
                        visual::icon(ui, "music", 26.0, p.text);
                    } else {
                        visual::icon(ui, "music", 23.0, p.text);
                        ui.label(RichText::new("Local Box").size(24.0).strong().color(p.text));
                    }
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        let label = if self.collapsed { "Expand" } else { "Collapse" };
                        if visual::icon_button(ui, "list", label, false, p.muted, p.raised) {
                            self.collapsed = !self.collapsed;
                        }
                    });
                });
                ui.add_space(25.0);
                let entries = [
                    (Screen::Library, "library", "Library"),
                    (Screen::Search, "search", "Search"),
                    (Screen::Favorites, "heart", "Favorites"),
                    (Screen::History, "history", "History"),
                    (Screen::Account, "account", "Account"),
                    (Screen::Settings, "settings", "Settings"),
                ];
                for (screen, icon, title) in entries {
                    let selected = self.screen == screen;
                    let pressed = if self.collapsed {
                        visual::icon_button(ui, icon, title, selected, p.text, p.selected)
                    } else {
                        visual::nav_button(ui, icon, title, selected, p.text, p.muted, p.selected)
                    };
                    if pressed { self.screen = screen; }
                    ui.add_space(3.0);
                }
                if self.collapsed {
                    if visual::icon_button(ui, "upload", "Upload Music", false, p.muted, p.raised) {
                        self.add_files();
                    }
                } else {
                    ui.add_space(5.0);
                    if visual::nav_button(ui, "upload", "Upload Music", false, p.text, p.muted, p.raised) {
                        self.add_files();
                    }
                }
                ui.add_space(18.0);
                if !self.collapsed {
                    section_label(ui, "LIBRARY", p);
                    ui.add_space(7.0);
                    if visual::nav_button(ui, "plus", "Add Local Files", false, p.text, p.muted, p.panel) {
                        self.add_files();
                    }
                    if visual::nav_button(ui, "folder", "Import Folder", false, p.text, p.muted, p.panel) {
                        self.add_folder();
                    }
                    ui.add_space(16.0);
                    ui.horizontal(|ui| {
                        section_label(ui, "PLAYLISTS", p);
                        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                            if visual::icon_button(ui, "plus", "Create playlist", false, p.text, p.raised) {
                                self.create_playlist_open = true;
                            }
                        });
                    });
                    ui.add_space(8.0);
                    egui::ScrollArea::vertical().id_salt("sidebar_playlists").show(ui, |ui| {
                        for list in self.library.playlists.clone() {
                            let screen = Screen::Playlist(list.name.clone());
                            if visual::nav_button(ui, "music", &list.name, self.screen == screen, p.text, p.muted, p.selected) {
                                self.screen = screen;
                            }
                        }
                    });
                    ui.with_layout(egui::Layout::bottom_up(Align::LEFT), |ui| {
                        ui.label(RichText::new("LOCAL BOX  •  NATIVE v0.2").size(9.0).color(p.muted));
                    });
                } else if visual::icon_button(ui, "plus", "New playlist", false, p.muted, p.raised) {
                    self.create_playlist_open = true;
                }
            });
    }

    fn ensure_lyrics(&mut self) {
        if self.lyric_for == self.current { return; }
        self.lyric_for = self.current.clone();
        self.lyric_lines = self.current.as_ref().map(|path| {
            lyrics::load(path, self.library.lyric_files.get(path))
        }).unwrap_or_default();
    }

    fn import_lyrics(&mut self) {
        let Some(track) = self.current.clone() else {
            self.status = "Play a song before importing lyrics.".into();
            return;
        };
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("Lyrics", &["lrc", "txt"]).pick_file() {
            self.library.lyric_files.insert(track, path);
            self.lyric_for = None;
            self.ensure_lyrics();
            self.persist();
            self.right_tab = RightTab::Lyrics;
        }
    }

    fn right_panel(&mut self, ctx: &Context, p: Palette) {
        egui::SidePanel::right("native_now_playing")
            .default_width(304.0).width_range(250.0..=385.0)
            .resizable(true)
            .frame(panel_frame(p.panel))
            .show(ctx, |ui| {
                ui.add_space(4.0);
                let size = ui.available_width().min(310.0).max(120.0);
                ui.vertical_centered(|ui| {
                    if let Some(art) = &self.artwork {
                        ui.add(egui::Image::new((art.id(), Vec2::splat(size))).corner_radius(12));
                    } else {
                        egui::Frame::new().fill(p.raised).corner_radius(12).show(ui, |ui| {
                            ui.set_min_size(Vec2::splat(size));
                            ui.vertical_centered(|ui| {
                                ui.add_space(size * 0.33);
                                visual::icon(ui, "music", size * 0.3, p.muted);
                            });
                        });
                    }
                    ui.add_space(15.0);
                    if let Some(song) = self.current.as_ref().and_then(|id| self.song(id)) {
                        ui.label(RichText::new(&song.title).strong().size(20.0).color(p.text));
                        ui.label(RichText::new(&song.artist).color(p.muted).size(13.0));
                    } else {
                        ui.label(RichText::new("Local Box Music").size(20.0).strong().color(p.text));
                        ui.label(RichText::new("Select a track").color(p.muted));
                    }
                    ui.add_space(10.0);
                    let playing = self.audio.as_ref().is_some_and(|a| !a.paused() && !a.empty());
                    let level = if playing { 1.0 } else { 0.10 };
                    let (rect, _) = ui.allocate_exact_size(Vec2::new((size - 45.0).max(80.0), 42.0), egui::Sense::hover());
                    let tick = ctx.input(|i| i.time) as f32;
                    let center = rect.center();
                    for i in 0..30 {
                        let x = rect.left() + i as f32 * rect.width() / 30.0;
                        let height = 4.0 + level * (tick * 8.0 + i as f32 * 1.8).sin().abs() * 18.0;
                        ui.painter().line_segment(
                            [egui::pos2(x, center.y - height * 0.5), egui::pos2(x, center.y + height * 0.5)],
                            Stroke::new(2.0_f32, if playing { p.accent } else { p.muted }),
                        );
                    }
                });
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if pill(ui, "Up Next", p, self.right_tab == RightTab::Queue) { self.right_tab = RightTab::Queue; }
                    if pill(ui, "Lyrics", p, self.right_tab == RightTab::Lyrics) { self.right_tab = RightTab::Lyrics; }
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        if visual::icon_button(ui, "list", "Open queue", false, p.muted, p.raised) { self.screen = Screen::Queue; }
                    });
                });
                ui.separator();
                match self.right_tab {
                    RightTab::Queue => {
                        ui.horizontal(|ui| {
                            section_label(ui, "COMING UP", p);
                            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                                ui.label(RichText::new(format!("{} tracks", self.queue.len().saturating_sub(self.queue_index + 1))).size(11.0).color(p.muted));
                            });
                        });
                        egui::ScrollArea::vertical().id_salt("native_queue").show(ui, |ui| {
                            let upcoming: Vec<(usize, PathBuf)> = self.queue.iter().enumerate()
                                .skip(self.queue_index + 1).take(100).map(|(n, p)| (n, p.clone())).collect();
                            if upcoming.is_empty() {
                                ui.add_space(12.0);
                                ui.label(RichText::new("Queue is empty").color(p.muted));
                            }
                            for (index, path) in upcoming {
                                if let Some(song) = self.song(&path).cloned() {
                                    if ui.add_sized([ui.available_width(), 45.0], egui::Button::new(
                                        RichText::new(format!("{}  —  {}", trim(&song.title, 26), trim(&song.artist, 17))).color(p.text).size(12.0)
                                    ).fill(p.raised).corner_radius(7)).clicked() {
                                        self.queue_index = index;
                                        self.play_path(path);
                                    }
                                }
                            }
                        });
                    }
                    RightTab::Lyrics => {
                        if self.lyric_lines.is_empty() {
                            ui.add_space(18.0);
                            ui.label(RichText::new("No lyrics found. Add a .lrc or .txt file for this song.").color(p.muted).size(12.0));
                        } else {
                            let position = self.audio.as_ref().map(|a| a.position().as_secs_f32()).unwrap_or(0.0);
                            let mut highlight = 0;
                            for (i, line) in self.lyric_lines.iter().enumerate() {
                                if line.at.is_some_and(|t| t <= position) { highlight = i; }
                            }
                            egui::ScrollArea::vertical().id_salt("native_lyrics").show(ui, |ui| {
                                for (i, line) in self.lyric_lines.clone().iter().enumerate() {
                                    let playing = i == highlight;
                                    let text = if line.text.is_empty() { "♪" } else { &line.text };
                                    if ui.add_sized([ui.available_width(), 32.0], egui::Button::new(
                                        RichText::new(text).size(if playing { 14.0 } else { 12.0 })
                                            .strong().color(if playing { p.accent } else { p.muted })
                                    ).fill(if playing { p.selected } else { Color32::TRANSPARENT }).stroke(Stroke::NONE)).clicked() {
                                        if let (Some(at), Some(a)) = (line.at, &self.audio) { let _ = a.seek(at); }
                                    }
                                }
                            });
                        }
                        if ui.button("Import lyrics (.lrc / .txt)").clicked() { self.import_lyrics(); }
                    }
                }
            });
    }

    fn toolbar(&mut self, ui: &mut Ui, p: Palette) {
        ui.horizontal(|ui| {
            let search_width = (ui.available_width() - 104.0).min(390.0).max(140.0);
            ui.add_sized([search_width, 40.0],
                egui::TextEdit::singleline(&mut self.query)
                    .hint_text("Search your library...         Ctrl K")
                    .margin(egui::Margin::symmetric(13, 9))
                    .background_color(p.raised)
            );
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                if visual::icon_button(ui, "folder", "Import folder", false, p.text, p.raised) { self.add_folder(); }
                if visual::icon_button(ui, "upload", "Import audio", false, p.text, p.raised) { self.add_files(); }
            });
        });
        ui.add_space(19.0);
    }

    fn library_view(&mut self, ui: &mut Ui, p: Palette) {
        let title = match &self.screen {
            Screen::Library => "Library".to_owned(),
            Screen::Search => "Search".to_owned(),
            Screen::Favorites => "Favorites".to_owned(),
            Screen::History => "Recently Played".to_owned(),
            Screen::Playlist(name) => name.clone(),
            Screen::Settings => "Settings".to_owned(),
            Screen::Account => "Account".to_owned(),
            Screen::Queue => "Queue".to_owned(),
            Screen::NowPlaying => "Now Playing".to_owned(),
        };
        ui.label(RichText::new(title).size(36.0).strong().color(p.text));
        ui.add_space(20.0);
        ui.horizontal_wrapped(|ui| {
            if pill(ui, "Play All", p, false) { self.play_all(); }
            if pill(ui, "Shuffle", p, self.library.shuffle) {
                self.library.shuffle = !self.library.shuffle;
                self.persist();
            }
            if pill(ui, if self.selected.is_empty() { "Select visible" } else { "Clear selection" }, p, !self.selected.is_empty()) {
                if self.selected.is_empty() { self.selected = self.selected_paths().into_iter().collect(); }
                else { self.selected.clear(); }
            }
            if !self.selected.is_empty() {
                let number = self.selected.len();
                if pill(ui, &format!("Favorite ({number})"), p, false) {
                    let songs: Vec<_> = self.selected.iter().cloned().collect();
                    for path in &songs { self.library.favorites.insert(path.clone()); }
                    self.persist();
                }
                egui::ComboBox::from_id_salt("bulk_add_playlist").selected_text(format!("Add {number} to playlist")).show_ui(ui, |ui| {
                    let names = self.library.playlists.iter().map(|x| x.name.clone()).collect::<Vec<_>>();
                    for name in names {
                        if ui.button(&name).clicked() {
                            if let Some(list) = self.library.playlists.iter_mut().find(|x| x.name == name) {
                                for path in &self.selected {
                                    if !list.songs.contains(path) { list.songs.push(path.clone()); }
                                }
                            }
                            self.persist(); self.selected.clear(); ui.close();
                        }
                    }
                });
                if pill(ui, &format!("Delete ({number})"), p, false) {
                    self.confirm_remove = self.selected.iter().next().cloned();
                }
            }
            if let Screen::Playlist(name) = self.screen.clone() {
                if pill(ui, "Edit playlist", p, false) {
                    self.new_playlist = name.clone();
                    self.rename_from = Some(name.clone());
                }
                egui::ComboBox::from_id_salt("playlist_actions")
                    .selected_text("Add song")
                    .show_ui(ui, |ui| {
                        for song in self.library.songs.clone() {
                            if ui.button(format!("{} — {}", trim(&song.title, 25), trim(&song.artist, 14))).clicked() {
                                if let Some(list) = self.library.playlists.iter_mut().find(|p| p.name == name) {
                                    if !list.songs.contains(&song.path) { list.songs.push(song.path); self.persist(); }
                                }
                                ui.close();
                            }
                        }
                    });
            }
        });
        ui.add_space(13.0);
        egui::ComboBox::from_id_salt("sort")
            .selected_text(self.sort.name())
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut self.sort, Sort::RecentlyAdded, "Recently added");
                ui.selectable_value(&mut self.sort, Sort::Title, "Title");
                ui.selectable_value(&mut self.sort, Sort::Artist, "Artist");
            });
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            ui.add_sized([32.0, 18.0], egui::Label::new(RichText::new("#").color(p.muted).size(10.0)));
            ui.add_sized([ui.available_width() * 0.54, 18.0], egui::Label::new(RichText::new("TITLE").color(p.muted).size(11.0).strong()));
            ui.add_sized([ui.available_width() * 0.63, 18.0], egui::Label::new(RichText::new("ALBUM").color(p.muted).size(11.0).strong()));
            ui.label(RichText::new("ACTIONS").color(p.muted).size(10.0));
        });
        ui.separator();
        let paths = self.selected_paths();
        egui::ScrollArea::vertical().id_salt("native_track_list").auto_shrink([false, false]).show(ui, |ui| {
            if paths.is_empty() {
                ui.add_space(75.0);
                ui.vertical_centered(|ui| {
                    visual::icon(ui, "music", 40.0, p.muted);
                    ui.add_space(15.0);
                    ui.label(RichText::new(if self.library.songs.is_empty() { "Your library is empty. Add audio files to get started." } else { "No tracks found." }).size(14.0).color(p.muted));
                    ui.add_space(12.0);
                    if pill(ui, "Upload Music", p, false) { self.add_files(); }
                });
            }
            for (n, path) in paths.iter().enumerate() {
                let Some(song) = self.song(path).cloned() else { continue; };
                let active = self.current.as_ref() == Some(path);
                let thumb = self.thumbnail(ui.ctx(), path);
                let mut play_clicked = false;
                let mut fav_clicked = false;
                let mut select_clicked = false;
                let row_fill = if active { p.selected } else { Color32::TRANSPARENT };
                let result = egui::Frame::new().fill(row_fill).corner_radius(8)
                    .inner_margin(egui::Margin::symmetric(6, 6))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let is_sel = self.selected.contains(path);
                            if ui.add_sized([20.0, 32.0], egui::Button::new(
                                RichText::new(if is_sel { "✓".to_owned() } else { format!("{}", n + 1) }).size(11.0).color(p.muted)
                            ).frame(false)).clicked() { select_clicked = true; }
                            if let Some(thumb) = thumb.clone() {
                                ui.add(egui::Image::new((thumb.id(), Vec2::splat(43.0))).corner_radius(5));
                            } else {
                                egui::Frame::new().fill(p.raised).corner_radius(5)
                                    .show(ui, |ui| { ui.set_min_size(Vec2::splat(43.0)); visual::icon(ui, "music", 18.0, p.muted); });
                            }
                            let title_w = (ui.available_width() * 0.58).max(80.0);
                            play_clicked = ui.add_sized([title_w, 42.0], egui::Button::new(
                                RichText::new(format!("{}\n{}", trim(&song.title, 34), trim(&song.artist, 29)))
                                    .color(if active { p.accent } else { p.text }).size(12.0)
                            ).fill(Color32::TRANSPARENT).stroke(Stroke::NONE)).clicked();
                            let album_w = (ui.available_width() - 74.0).max(25.0);
                            ui.add_sized([album_w, 31.0], egui::Label::new(RichText::new(trim(&song.album, 22)).size(11.0).color(p.muted)));
                            let heart = if self.library.favorites.contains(path) { "♥" } else { "♡" };
                            fav_clicked = ui.add(egui::Button::new(RichText::new(heart).size(18.0).color(if heart == "♥" { p.accent } else { p.muted })).frame(false)).clicked();
                        });
                    });
                result.response.context_menu(|ui| {
                    if ui.button("Play now").clicked() { self.play_selection(path.clone(), &paths); ui.close(); }
                    if ui.button("Edit metadata").clicked() { self.start_edit_metadata(path.clone()); ui.close(); }
                    if ui.button("Remove from library").clicked() { self.selected.clear(); self.selected.insert(path.clone()); self.confirm_remove = Some(path.clone()); ui.close(); }
                    if let Screen::Playlist(name) = self.screen.clone() {
                        if ui.button("Remove from playlist").clicked() {
                            if let Some(list) = self.library.playlists.iter_mut().find(|p| p.name == name) {
                                list.songs.retain(|v| v != path);
                                self.persist();
                            }
                            ui.close();
                        }
                    }
                    ui.separator();
                    let names = self.library.playlists.iter().map(|p| p.name.clone()).collect::<Vec<_>>();
                    for name in names {
                        if ui.button(format!("Add to {name}")).clicked() {
                            if let Some(list) = self.library.playlists.iter_mut().find(|p| p.name == name) {
                                if !list.songs.contains(path) { list.songs.push(path.clone()); self.persist(); }
                            }
                            ui.close();
                        }
                    }
                });
                if select_clicked {
                    if !self.selected.remove(path) { self.selected.insert(path.clone()); }
                }
                if fav_clicked { self.library.toggle_favorite(path); self.persist(); }
                if play_clicked { self.play_selection(path.clone(), &paths); }
            }
        });
    }

    fn settings_view(&mut self, ui: &mut Ui, p: Palette) {
        ui.label(RichText::new("Settings").size(36.0).strong().color(p.text));
        ui.add_space(25.0);
        egui::ScrollArea::vertical().id_salt("settings_scroll").show(ui, |ui| {
            ui.label(RichText::new("Appearance & Labs").strong().size(20.0).color(p.text));
            ui.add_space(12.0);
            ui.label(RichText::new("Theme").size(13.0).color(p.muted));
            let before = self.library.theme;
            egui::ComboBox::from_id_salt("theme_select")
                .selected_text(self.library.theme.name())
                .width(ui.available_width().min(550.0))
                .show_ui(ui, |ui| {
                    for theme in Theme::ALL { ui.selectable_value(&mut self.library.theme, theme, theme.name()); }
                });
            if before != self.library.theme { self.persist(); }
            ui.add_space(8.0);
            ui.label(RichText::new("Winter Beta: original icy-purple Local Box colors, SVG controls and frosted panels.").size(12.0).color(p.muted));
            ui.add_space(24.0);
            ui.label(RichText::new("Equalizer").strong().size(20.0).color(p.text));
            ui.add_space(5.0);
            ui.label(RichText::new("Native five-band peaking filters. Changes take effect during playback.").size(12.0).color(p.muted));
            ui.add_space(12.0);
            let mut changed = ui.checkbox(&mut self.library.eq_bypass, "Bypass EQ").changed();
            ui.horizontal_wrapped(|ui| {
                if ui.button("Flat").clicked() { self.library.eq_bands = [0.0; 5]; changed = true; }
                if ui.button("Bass Boost").clicked() { self.library.eq_bands = [6.0, 3.0, 0.0, 0.0, 0.0]; changed = true; }
                if ui.button("Vocal Clarity").clicked() { self.library.eq_bands = [-1.0, -1.0, 2.0, 4.0, 2.0]; changed = true; }
                if ui.button("Bright").clicked() { self.library.eq_bands = [-1.0, 0.0, 1.0, 3.0, 4.0]; changed = true; }
            });
            ui.add_space(10.0);
            let graph_height = 72.0;
            let (graph, _) = ui.allocate_exact_size(Vec2::new(ui.available_width().min(615.0), graph_height), egui::Sense::hover());
            ui.painter().rect_filled(graph, 8.0, p.raised);
            let mids = graph.center().y;
            ui.painter().line_segment([egui::pos2(graph.left()+12.0, mids), egui::pos2(graph.right()-12.0, mids)], Stroke::new(1.0_f32, p.line));
            let step = (graph.width()-40.0) / 4.0;
            let mut points = Vec::new();
            for (i, val) in self.library.eq_bands.iter().enumerate() {
                let point = egui::pos2(graph.left()+20.0+i as f32*step,mids-(*val*2.0));
                points.push(point);
                ui.painter().circle_filled(point, 4.0, p.accent);
            }
            ui.painter().add(egui::Shape::line(points, Stroke::new(2.0_f32, p.accent)));
            ui.add_space(12.0);
            for (n, label) in eq::EQ_LABEL.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("{}  ({} Hz)", label, eq::EQ_FREQ[n] as u32)).color(p.muted).size(12.0));
                    changed |= ui.add(egui::Slider::new(&mut self.library.eq_bands[n], -12.0..=12.0).step_by(0.5).suffix(" dB")).changed();
                });
            }
            if changed {
                if let Some(engine) = &mut self.audio { engine.set_eq(self.library.eq_bands, self.library.eq_bypass); }
                self.persist();
            }
            ui.add_space(27.0);
            ui.label(RichText::new("Playback").strong().size(20.0).color(p.text));
            ui.add_space(6.0);
            let mut volume = self.library.volume;
            if ui.add(egui::Slider::new(&mut volume, 0.0..=1.0).text("Volume")).changed() {
                self.library.volume = volume;
                if let Some(a) = &mut self.audio { a.set_volume(volume); }
                self.persist();
            }
            let shuffle_change = ui.checkbox(&mut self.library.shuffle, "Shuffle").changed();
            let repeat_change = ui.checkbox(&mut self.library.repeat, "Repeat queue").changed();
            if shuffle_change || repeat_change { self.persist(); }
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Sleep timer").size(13.0).color(p.muted));
                for (minutes, name) in [(0,"Off"),(15,"15 min"),(30,"30 min"),(60,"1 hour")] {
                    if ui.button(name).clicked() {
                        self.sleep_deadline = if minutes==0 { None } else { Some(Instant::now()+Duration::from_secs(minutes*60)) };
                    }
                }
            });
            if let Some(deadline) = self.sleep_deadline {
                ui.label(RichText::new(format!("Playback stops in {} min", deadline.saturating_duration_since(Instant::now()).as_secs()/60+1)).size(11.0).color(p.muted));
            }
            ui.add_space(26.0);
            ui.label(RichText::new("Discord Rich Presence").strong().size(20.0).color(p.text));
            if ui.checkbox(&mut self.rpc_enabled, "Share listening activity on Discord").changed() {
                self.rpc_last.clear();
                self.update_presence(true);
            }
            ui.label(RichText::new("Off by default. Sends song metadata and progress to the local Discord desktop client.").color(p.muted).size(12.0));
            ui.add_space(24.0);
            ui.label(RichText::new("Playlists").strong().size(20.0).color(p.text));
            ui.horizontal(|ui| {
                ui.add_sized([ui.available_width().min(260.0), 34.0], egui::TextEdit::singleline(&mut self.new_playlist).hint_text("Playlist name"));
                if ui.button("Create").clicked() { self.create_playlist(); }
            });
            let names: Vec<String> = self.library.playlists.iter().map(|l| l.name.clone()).collect();
            for name in names {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&name).color(p.text));
                    if visual::icon_button(ui,"edit","Rename playlist",false,p.muted,p.raised) {
                        self.new_playlist = name.clone();
                        self.rename_from = Some(name.clone());
                    }
                    if visual::icon_button(ui,"trash","Delete playlist",false,p.muted,p.raised) {
                        self.confirm_playlist_remove=Some(name.clone());
                    }
                });
            }
            ui.add_space(24.0);
            ui.label(RichText::new("Library & Backups").strong().size(20.0).color(p.text));
            ui.horizontal_wrapped(|ui| {
                if ui.button("Import music").clicked() { self.add_files(); }
                if ui.button("Import folder").clicked() { self.add_folder(); }
                if ui.button("Export backup").clicked() { self.export_backup(); }
                if ui.button("Import backup").clicked() { self.import_backup(); }
                if ui.button("Remove missing files").clicked() {
                    let old = self.library.songs.len();
                    self.library.songs.retain(|s| s.path.exists());
                    self.persist();
                    self.status = format!("Removed {} missing references", old-self.library.songs.len());
                }
            });
            ui.add_space(8.0);
            ui.label(RichText::new(format!("Catalog: {}", model::data_path().display())).color(p.muted).size(11.0));
            ui.label(RichText::new("Audio stays on disk. Native library is separate from the HTML IndexedDB library.").color(p.muted).size(11.0));
        });
    }

    fn create_playlist(&mut self) {
        let name = self.new_playlist.trim().to_owned();
        if name.is_empty() { self.status = "Enter a playlist name".into(); return; }
        if self.library.playlists.iter().any(|p| p.name.eq_ignore_ascii_case(&name)) {
            self.status = "A playlist with this name already exists".into();
            return;
        }
        self.library.playlists.push(model::Playlist { name: name.clone(), songs: vec![] });
        self.new_playlist.clear();
        self.create_playlist_open = false;
        self.screen = Screen::Playlist(name);
        self.persist();
    }

    fn export_backup(&mut self) {
        if let Some(path) = rfd::FileDialog::new().set_file_name("localbox-native-backup.json")
            .add_filter("JSON", &["json"]).save_file() {
            match serde_json::to_vec_pretty(&self.library) {
                Ok(bytes) => match std::fs::write(path, bytes) {
                    Ok(()) => self.status = "Library backup exported".into(),
                    Err(e) => self.status = format!("Backup failed: {e}"),
                },
                Err(e) => self.status = format!("Backup serialization failed: {e}"),
            }
        }
    }

    fn import_backup(&mut self) {
        if let Some(path) = rfd::FileDialog::new().add_filter("JSON", &["json"]).pick_file() {
            let imported: Result<Library, String> = std::fs::read(path).map_err(|e| e.to_string())
                .and_then(|bytes| serde_json::from_slice(&bytes).map_err(|e| e.to_string()));
            match imported {
                Ok(new_library) => {
                    if let Some(a) = &mut self.audio { a.stop(); }
                    self.current = None; self.queue.clear(); self.queue_index = 0;
                    self.library = new_library;
                    self.cover_cache.clear(); self.artwork_path = None; self.lyric_for = None;
                    if let Some(a) = &mut self.audio {
                        a.set_volume(self.library.volume);
                        a.set_eq(self.library.eq_bands, self.library.eq_bypass);
                    }
                    self.persist();
                    self.status = "Native library backup imported. Check file paths.".into();
                }
                Err(e) => self.status = format!("Couldn't import backup: {e}"),
            }
        }
    }

    fn remove_selected(&mut self) {
        let paths: Vec<_> = self.selected.drain().collect();
        if paths.is_empty() { self.confirm_remove = None; return; }
        if self.current.as_ref().is_some_and(|p| paths.contains(p)) {
            if let Some(a) = &mut self.audio { a.stop(); }
            self.current = None;
            self.artwork_path = None;
        }
        self.library.songs.retain(|s| !paths.contains(&s.path));
        self.library.favorites.retain(|p| !paths.contains(p));
        self.library.history.retain(|p| !paths.contains(p));
        for list in &mut self.library.playlists { list.songs.retain(|p| !paths.contains(p)); }
        self.queue.retain(|p| !paths.contains(p));
        self.queue_index = self.queue_index.min(self.queue.len().saturating_sub(1));
        self.confirm_remove = None;
        self.persist();
        self.status = format!("Removed {} track reference(s); audio files were NOT deleted.", paths.len());
    }

    fn show_dialogs(&mut self, ctx: &Context, _p: Palette) {
        if self.create_playlist_open {
            let mut open = true;
            egui::Window::new("Create playlist").collapsible(false).resizable(false)
                .open(&mut open).show(ctx, |ui| {
                    ui.label("Playlist name");
                    ui.text_edit_singleline(&mut self.new_playlist);
                    ui.horizontal(|ui| {
                        if ui.button("Create playlist").clicked() { self.create_playlist(); }
                        if ui.button("Cancel").clicked() { self.create_playlist_open = false; }
                    });
                });
            if !open { self.create_playlist_open = false; }
        }
        if let Some(old) = self.rename_from.clone() {
            let mut open = true;
            egui::Window::new("Edit playlist").collapsible(false).resizable(false)
                .open(&mut open).show(ctx, |ui| {
                    ui.label("New playlist name");
                    ui.text_edit_singleline(&mut self.new_playlist);
                    ui.horizontal(|ui| {
                        if ui.button("Save name").clicked() {
                            let new = self.new_playlist.trim().to_owned();
                            if !new.is_empty() && (new == old || !self.library.playlists.iter().any(|p| p.name.eq_ignore_ascii_case(&new))) {
                                if let Some(list) = self.library.playlists.iter_mut().find(|p| p.name == old) { list.name = new.clone(); }
                                if self.screen == Screen::Playlist(old.clone()) { self.screen = Screen::Playlist(new); }
                                self.rename_from = None;
                                self.new_playlist.clear();
                                self.persist();
                            }
                        }
                        if ui.button("Cancel").clicked() { self.rename_from = None; }
                    });
                });
            if !open { self.rename_from = None; }
        }
        if let Some(path) = self.edit_metadata.clone() {
            let mut open = true;
            egui::Window::new("Edit track metadata").collapsible(false).resizable(false)
                .default_width(410.0).open(&mut open).show(ctx, |ui| {
                    ui.label("Title"); ui.text_edit_singleline(&mut self.edit_title);
                    ui.label("Artist"); ui.text_edit_singleline(&mut self.edit_artist);
                    ui.label("Album"); ui.text_edit_singleline(&mut self.edit_album);
                    ui.label(RichText::new("Edits are stored in the Local Box catalog, not written to your audio file.").small());
                    ui.horizontal(|ui| {
                        if ui.button("Save changes").clicked() {
                            if let Some(song) = self.library.songs.iter_mut().find(|s| s.path == path) {
                                song.title = self.edit_title.trim().to_owned();
                                song.artist = self.edit_artist.trim().to_owned();
                                song.album = self.edit_album.trim().to_owned();
                                self.persist();
                            }
                            self.edit_metadata = None;
                        }
                        if ui.button("Cancel").clicked() { self.edit_metadata = None; }
                    });
                });
            if !open { self.edit_metadata = None; }
        }
        if self.confirm_remove.is_some() {
            egui::Window::new("Remove tracks from library?").collapsible(false).resizable(false).show(ctx, |ui| {
                ui.label(format!("Remove {} selected track(s)?", self.selected.len()));
                ui.label("The original music files will stay on disk.");
                ui.horizontal(|ui| {
                    if ui.button("Remove references").clicked() { self.remove_selected(); }
                    if ui.button("Cancel").clicked() { self.confirm_remove = None; }
                });
            });
        }
        if let Some(name) = self.confirm_playlist_remove.clone() {
            egui::Window::new("Delete playlist?").collapsible(false).resizable(false).show(ctx, |ui| {
                ui.label(format!("Delete {name}? Music files stay untouched."));
                ui.horizontal(|ui| {
                    if ui.button("Delete playlist").clicked() {
                        self.library.playlists.retain(|p| p.name != name);
                        if self.screen == Screen::Playlist(name.clone()) { self.screen = Screen::Library; }
                        self.confirm_playlist_remove = None; self.persist();
                    }
                    if ui.button("Cancel").clicked() { self.confirm_playlist_remove = None; }
                });
            });
        }
    }

    fn account_view(&mut self, ui: &mut Ui, p: Palette) {
        ui.label(RichText::new("Account").size(36.0).strong().color(p.text));
        ui.add_space(22.0);
        ui.label(RichText::new("Local Box Music").size(22.0).strong().color(p.text));
        ui.label(RichText::new("Offline-first library • no sign-in required").size(13.0).color(p.muted));
        ui.add_space(25.0);
        egui::Frame::new().fill(p.raised).corner_radius(12).inner_margin(egui::Margin::same(18)).show(ui, |ui| {
            ui.label(RichText::new("Your music").size(18.0).strong().color(p.text));
            ui.label(format!("{} tracks", self.library.songs.len()));
            ui.label(format!("{} playlists", self.library.playlists.len()));
            ui.label(format!("{} favorites", self.library.favorites.len()));
        });
        ui.add_space(20.0);
        ui.label(RichText::new("Google Drive sync").strong().size(19.0).color(p.text));
        ui.label(RichText::new("Cloud sign-in is not supported by this native preview. Local playback and backups work without an account.").size(13.0).color(p.muted));
        ui.add_space(14.0);
        if ui.button("Export local backup").clicked() { self.export_backup(); }
    }

    fn queue_view(&mut self, ui: &mut Ui, p: Palette) {
        ui.label(RichText::new("Queue").size(36.0).strong().color(p.text));
        ui.add_space(16.0);
        ui.horizontal(|ui| {
            if pill(ui, "Play All", p, false) && !self.queue.is_empty() {
                self.queue_index = 0; self.play_path(self.queue[0].clone());
            }
            if pill(ui, "Clear upcoming", p, false) {
                self.queue.truncate((self.queue_index+1).min(self.queue.len()));
            }
        });
        ui.add_space(16.0);
        egui::ScrollArea::vertical().id_salt("queue_full").show(ui, |ui| {
            let queue = self.queue.clone();
            if queue.is_empty() { ui.label(RichText::new("Your queue is empty").color(p.muted)); }
            for (n, path) in queue.iter().enumerate() {
                let song = self.song(path).cloned();
                if let Some(song) = song {
                    ui.horizontal(|ui| {
                        if ui.add_sized([ui.available_width()*0.63, 38.0],
                            egui::Button::new(RichText::new(format!("{}  {} — {}", if n==self.queue_index {"▶"} else {"  "}, song.title,song.artist)).color(p.text))
                                .fill(if n==self.queue_index {p.selected} else {p.raised})).clicked() {
                            self.queue_index=n; self.play_path(path.clone());
                        }
                        if n>self.queue_index && ui.button("↑").clicked() { self.queue.swap(n-1,n); }
                        if n+1<self.queue.len() && ui.button("↓").clicked() { self.queue.swap(n,n+1); }
                        if n>self.queue_index && visual::icon_button(ui,"trash","Remove upcoming",false,p.muted,p.raised) {
                            self.queue.remove(n);
                        }
                    });
                }
            }
        });
    }

    fn now_playing_view(&mut self, ui: &mut Ui, p: Palette) {
        ui.label(RichText::new("Now Playing").size(36.0).strong().color(p.text));
        ui.add_space(14.0);
        ui.vertical_centered(|ui| {
            let size = ui.available_width().min(ui.available_height()*0.68).min(440.0).max(150.0);
            if let Some(art) = &self.artwork {
                ui.add(egui::Image::new((art.id(), Vec2::splat(size))).corner_radius(14));
            } else {
                egui::Frame::new().fill(p.raised).corner_radius(14).show(ui, |ui| {
                    ui.set_min_size(Vec2::splat(size));
                    ui.centered_and_justified(|ui| { visual::icon(ui,"music",60.0,p.muted); });
                });
            }
            ui.add_space(20.0);
            if let Some(song) = self.current.as_ref().and_then(|path|self.song(path)) {
                ui.label(RichText::new(&song.title).size(26.0).strong().color(p.text));
                ui.label(RichText::new(format!("{}  •  {}", song.artist,song.album)).size(15.0).color(p.muted));
            } else {
                ui.label(RichText::new("Select a track").color(p.muted));
            }
            ui.add_space(12.0);
            if ui.button("Show lyrics").clicked() { self.right_tab=RightTab::Lyrics; }
        });
    }

    fn center(&mut self, ctx: &Context, p: Palette) {
        egui::CentralPanel::default().frame(panel_frame(p.panel)).show(ctx, |ui| {
            self.toolbar(ui, p);
            match self.screen.clone() {
                Screen::Settings => self.settings_view(ui, p),
                Screen::Account => self.account_view(ui, p),
                Screen::Queue => self.queue_view(ui, p),
                Screen::NowPlaying => self.now_playing_view(ui, p),
                _ => self.library_view(ui, p),
            }
        });
    }

    fn title_bar(&mut self, ctx: &Context, p: Palette) {
        egui::TopBottomPanel::top("native_chrome").exact_height(39.0)
            .frame(egui::Frame::new().fill(p.base).inner_margin(egui::Margin::symmetric(12, 4)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let drag_width = (ui.available_width()-138.0).max(200.0);
                    let (rect, response) = ui.allocate_exact_size(Vec2::new(drag_width, 29.0), egui::Sense::click_and_drag());
                    ui.painter().text(rect.left_center(),egui::Align2::LEFT_CENTER,
                        "♪   Local Box Music    ·    Native Preview",
                        FontId::proportional(12.5),p.text);
                    if response.drag_started() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                    }
                    if response.double_clicked() {
                        let maximized=ctx.input(|i|i.viewport().maximized.unwrap_or(false));
                        ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
                    }
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        if visual::icon_button(ui,"close","Close",false,p.text,p.selected) {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                        let maximized=ctx.input(|i|i.viewport().maximized.unwrap_or(false));
                        if ui.add(egui::Button::new(if maximized {"❐"} else {"□"}).frame(false)).on_hover_text(if maximized {"Restore"} else {"Maximize"}).clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
                        }
                        if ui.add(egui::Button::new("−").frame(false)).on_hover_text("Minimize").clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                        }
                    });
                });
            });
    }

    fn playback_bar(&mut self, ctx: &Context, p: Palette) {
        egui::TopBottomPanel::bottom("native_player")
            .exact_height(93.0).frame(egui::Frame::new().fill(p.panel).inner_margin(egui::Margin::symmetric(14, 9)))
            .show(ctx, |ui| {
                let total = ui.available_width();
                let left = total * 0.29;
                let right = total * 0.21;
                let center = (total - left - right - 30.0).max(230.0);
                ui.horizontal(|ui| {
                    ui.allocate_ui_with_layout(Vec2::new(left, 76.0), egui::Layout::left_to_right(Align::Center), |ui| {
                        if let Some(art) = &self.artwork {
                            ui.add(egui::Image::new((art.id(), Vec2::splat(57.0))).corner_radius(7));
                        } else {
                            egui::Frame::new().fill(p.raised).corner_radius(7).show(ui, |ui| {
                                ui.set_min_size(Vec2::splat(57.0));
                                ui.centered_and_justified(|ui| { visual::icon(ui, "music", 25.0, p.muted); });
                            });
                        }
                        ui.vertical(|ui| {
                            if let Some(song) = self.current.as_ref().and_then(|path| self.song(path)) {
                                ui.label(RichText::new(trim(&song.title, 29)).strong().size(13.0).color(p.text));
                                ui.label(RichText::new(trim(&song.artist, 26)).size(11.0).color(p.muted));
                            } else {
                                ui.label(RichText::new("Local Box").strong().color(p.text));
                                ui.label(RichText::new("Ready").color(p.muted).size(11.0));
                            }
                        });
                        if let Some(path) = self.current.clone() {
                            let f = self.library.favorites.contains(&path);
                            if visual::icon_button(ui, "heart", if f {"Unfavorite"} else {"Favorite"}, f, if f {p.accent} else {p.muted}, p.raised) {
                                self.library.toggle_favorite(&path); self.persist();
                            }
                        }
                    });
                    ui.allocate_ui_with_layout(Vec2::new(center, 76.0), egui::Layout::top_down(Align::Center), |ui| {
                        ui.horizontal_centered(|ui| {
                            if visual::icon_button(ui,"shuffle","Shuffle",self.library.shuffle,if self.library.shuffle {p.accent}else{p.muted},p.raised) {
                                self.library.shuffle=!self.library.shuffle; self.persist();
                            }
                            if visual::icon_button(ui,"skip-back","Previous track",false,p.muted,p.raised) { self.previous_track(); }
                            let playing = self.audio.as_ref().is_some_and(|a| !a.paused() && !a.empty()) && !self.finished;
                            let play = egui::Image::new(visual::icon_source(if playing {"pause"} else {"play"}))
                                .fit_to_exact_size(Vec2::splat(21.0)).tint(p.base);
                            if ui.add(egui::Button::image(play).fill(p.text).corner_radius(28)
                                .min_size(Vec2::new(42.0,42.0))).on_hover_text(if playing {"Pause"} else {"Play"}).clicked() {
                                self.toggle_play();
                            }
                            if visual::icon_button(ui,"skip-forward","Next track",false,p.muted,p.raised) { self.next_track(); }
                            if visual::icon_button(ui,"repeat","Repeat queue",self.library.repeat,if self.library.repeat {p.accent}else{p.muted},p.raised) {
                                self.library.repeat=!self.library.repeat; self.persist();
                            }
                        });
                        let duration = self.current.as_ref().and_then(|p| self.song(p)).map(|s| s.duration_ms as f32 / 1000.0).unwrap_or(0.0);
                        let mut pos = self.audio.as_ref().map(|a| a.position().as_secs_f32()).unwrap_or(0.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(format_time(pos)).size(10.0).color(p.muted));
                            let bar_width = (ui.available_width()-72.0).max(60.0);
                            if ui.add_sized([bar_width, 14.0], egui::Slider::new(&mut pos, 0.0..=duration.max(1.0)).show_value(false)
                                .trailing_fill(true)).changed() {
                                if let Some(a) = &self.audio {
                                    if let Err(e) = a.seek(pos) { self.status = format!("Seek unsupported: {e}"); }
                                }
                            }
                            ui.label(RichText::new(format_time(duration)).size(10.0).color(p.muted));
                        });
                    });
                    ui.allocate_ui_with_layout(Vec2::new(right, 75.0), egui::Layout::left_to_right(Align::Center), |ui| {
                        if visual::icon_button(ui,"list","Show queue",false,p.muted,p.raised) {
                            self.screen=Screen::Queue;
                        }
                        if visual::icon_button(ui,"lyrics","Lyrics",self.right_tab==RightTab::Lyrics,p.muted,p.raised) {
                            self.right_tab=RightTab::Lyrics;
                        }
                        visual::icon(ui,"volume",18.0,p.muted);
                        let mut volume=self.library.volume;
                        if ui.add_sized([ui.available_width().max(50.0), 20.0], egui::Slider::new(&mut volume, 0.0..=1.0).show_value(false)).changed() {
                            self.library.volume=volume;
                            if let Some(a)=&mut self.audio {a.set_volume(volume);}
                            self.persist();
                        }
                    });
                });
            });
    }

    fn update_presence(&mut self, force: bool) {
        let song = self.current.as_ref().and_then(|path| self.song(path)).cloned();
        let playing = self.audio.as_ref().is_some_and(|a| !a.paused() && !a.empty()) && !self.finished;
        let key = if self.rpc_enabled && playing {
            song.as_ref().map(|s| format!("{}|{}|{}", s.title, s.artist, s.album)).unwrap_or_default()
        } else { String::new() };
        if !force && key == self.rpc_last && self.rpc_last_sent.elapsed() < Duration::from_secs(20) { return; }
        self.rpc_last_sent = Instant::now();
        self.rpc_last = key.clone();
        if key.is_empty() {
            if let Some(mut client) = self.rpc_client.take() { let _ = client.clear_activity(); let _ = client.close(); }
            return;
        }
        let Some(song) = song else { return; };
        if self.rpc_client.is_none() {
            let mut client = DiscordIpcClient::new(DISCORD_APP_ID);
            match client.connect() {
                Ok(()) => self.rpc_client = Some(client),
                Err(e) => { self.status = format!("Discord unavailable: {e}"); self.rpc_last.clear(); return; }
            }
        }
        let truncate = |s: &str| s.chars().take(120).collect::<String>();
        let title = truncate(&song.title);
        let details = truncate(&format!("{} — {}", song.artist, song.album));
        let current = self.audio.as_ref().map(|a| a.position().as_secs()).unwrap_or(0);
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() as i64;
        let activity = Activity::new().activity_type(ActivityType::Listening)
            .details(&title).state(&details)
            .assets(Assets::new().large_image(if self.library.theme == Theme::Winter { "winter" } else { "localbox" }).large_text("Local Box Music"))
            .timestamps(Timestamps::new()
                .start(now - current as i64)
                .end(now + (song.duration_ms / 1000).saturating_sub(current) as i64));
        if let Some(client) = &mut self.rpc_client {
            if let Err(e) = client.set_activity(activity) {
                self.status = format!("Discord update failed: {e}");
                self.rpc_last.clear();
                if let Some(mut bad) = self.rpc_client.take() { let _ = bad.close(); }
            }
        }
    }
}

impl eframe::App for LocalBox {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        let p = Palette::for_theme(self.library.theme);
        self.set_visuals(ctx, p);
        self.refresh_artwork(ctx);
        self.ensure_lyrics();
        ctx.input(|i| {
            // OS drag-and-drop paths, rather than browser file copies.
            for file in &i.raw.dropped_files {
                if let Some(path) = &file.path {
                    if path.is_file() {
                        if self.library.add_path(path.to_path_buf()) {
                            self.status = format!("Imported {}", path.display());
                        }
                    } else if path.is_dir() {
                        let count = self.library.add_folder(path);
                        self.status = format!("Imported {count} tracks");
                    }
                }
            }
        });
        if ctx.input(|i| !i.raw.dropped_files.is_empty()) { self.persist(); }
        if self.sleep_deadline.is_some_and(|t|Instant::now()>=t) {
            if let Some(a)=&self.audio {if !a.paused(){a.toggle();}}
            self.sleep_deadline=None;
            self.status="Sleep timer finished".into();
        }
        if !self.finished && self.current.is_some() && self.audio.as_ref().is_some_and(|a| a.empty()) {
            self.next_track();
        }

        self.title_bar(ctx, p);
        self.playback_bar(ctx, p);
        self.sidebar(ctx, p);
        self.right_panel(ctx, p);
        self.center(ctx, p);
        self.show_dialogs(ctx,p);
        if ctx.input(|i| i.key_pressed(egui::Key::Space)) && !ctx.wants_keyboard_input() {
            self.toggle_play();
        }
        self.update_presence(false);
        let playing = self.audio.as_ref().is_some_and(|a| !a.paused() && !a.empty());
        if playing { ctx.request_repaint_after(Duration::from_millis(100)); }
        else if self.rpc_enabled { ctx.request_repaint_after(Duration::from_secs(2)); }
    }
}

impl Drop for LocalBox {
    fn drop(&mut self) {
        if let Some(mut client) = self.rpc_client.take() {
            let _ = client.clear_activity();
            let _ = client.close();
        }
    }
}

fn panel_frame(color: Color32) -> egui::Frame {
    egui::Frame::new().fill(color).corner_radius(12)
        .inner_margin(egui::Margin::same(15))
        .outer_margin(egui::Margin::same(4))
}

fn section_label(ui: &mut Ui, label: &str, p: Palette) {
    ui.label(RichText::new(label).color(p.muted).size(11.0).strong());
}

fn nav_button(ui: &mut Ui, label: &str, selected: bool, p: Palette) -> bool {
    ui.add_sized([ui.available_width(), 36.0],
        egui::Button::new(RichText::new(label).size(14.0).color(if selected { p.text } else { p.muted }))
            .fill(if selected { p.selected } else { Color32::TRANSPARENT })
            .stroke(Stroke::NONE).corner_radius(8)
    ).clicked()
}

fn pill(ui: &mut Ui, label: &str, p: Palette, selected: bool) -> bool {
    ui.add(egui::Button::new(RichText::new(label).size(13.0).color(p.text))
        .fill(if selected { p.selected } else { p.raised }).corner_radius(8)).clicked()
}

fn trim(s: &str, max: usize) -> String {
    if s.chars().count() > max {
        format!("{}…", s.chars().take(max.saturating_sub(1)).collect::<String>())
    } else { s.to_owned() }
}

fn format_time(seconds: f32) -> String {
    if !seconds.is_finite() { return "0:00".into(); }
    let seconds = seconds.max(0.0) as u64;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

fn shuffle_paths(paths: &mut [PathBuf]) {
    // Simple Fisher-Yates without an additional RNG dependency.
    let mut seed = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos() as u64;
    for index in (1..paths.len()).rev() {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        paths.swap(index, (seed as usize) % (index + 1));
    }
}

fn install_windows_font(ctx: &Context) {
    #[cfg(windows)]
    {
        if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\segoeui.ttf") {
            let mut fonts = egui::FontDefinitions::default();
            fonts.font_data.insert("Segoe UI".into(), egui::FontData::from_owned(bytes).into());
            fonts.families.entry(FontFamily::Proportional).or_default().insert(0, "Segoe UI".into());
            ctx.set_fonts(fonts);
        }
    }
    #[cfg(not(windows))]
    let _ = ctx;
}

fn app_icon() -> egui::IconData {
    let image = image::load_from_memory(include_bytes!("../assets/app-icon.png"))
        .expect("embedded Local Box app icon")
        .resize_to_fill(64, 64, image::imageops::FilterType::Lanczos3).to_rgba8();
    egui::IconData { rgba: image.into_raw(), width: 64, height: 64 }
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Local Box Music — Native v0.2")
            .with_inner_size([1400.0, 850.0])
            .with_min_inner_size([1020.0, 675.0])
            .with_decorations(false)
            .with_resizable(true)
            .with_icon(app_icon()),
        ..Default::default()
    };
    eframe::run_native(
        "Local Box Music — Native Rust Preview",
        options,
        Box::new(|ctx| Ok(Box::new(LocalBox::new(ctx)))),
    )
}
