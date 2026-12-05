use eframe::egui::{self, Color32, RichText, Ui, Vec2};

pub fn icon_source(name: &str) -> egui::ImageSource<'static> {
    match name {
        "library" => egui::include_image!("../assets/icons/library.svg"),
        "search" => egui::include_image!("../assets/icons/search.svg"),
        "heart" => egui::include_image!("../assets/icons/heart.svg"),
        "history" => egui::include_image!("../assets/icons/history.svg"),
        "account" => egui::include_image!("../assets/icons/account.svg"),
        "settings" => egui::include_image!("../assets/icons/settings.svg"),
        "play" => egui::include_image!("../assets/icons/play.svg"),
        "pause" => egui::include_image!("../assets/icons/pause.svg"),
        "skip-back" => egui::include_image!("../assets/icons/skip-back.svg"),
        "skip-forward" => egui::include_image!("../assets/icons/skip-forward.svg"),
        "shuffle" => egui::include_image!("../assets/icons/shuffle.svg"),
        "repeat" => egui::include_image!("../assets/icons/repeat.svg"),
        "folder" => egui::include_image!("../assets/icons/folder.svg"),
        "upload" => egui::include_image!("../assets/icons/upload.svg"),
        "music" => egui::include_image!("../assets/icons/music.svg"),
        "more" => egui::include_image!("../assets/icons/more.svg"),
        "list" => egui::include_image!("../assets/icons/list.svg"),
        "lyrics" => egui::include_image!("../assets/icons/lyrics.svg"),
        "plus" => egui::include_image!("../assets/icons/plus.svg"),
        "volume" => egui::include_image!("../assets/icons/volume.svg"),
        "trash" => egui::include_image!("../assets/icons/trash.svg"),
        "edit" => egui::include_image!("../assets/icons/edit.svg"),
        "check" => egui::include_image!("../assets/icons/check.svg"),
        "close" => egui::include_image!("../assets/icons/close.svg"),
        "arrow-left" => egui::include_image!("../assets/icons/arrow-left.svg"),
        _ => egui::include_image!("../assets/icons/music.svg"),
    }
}

/// Render one of the original HTML's icons, rasterized from its SVG at the
/// requested size. Avoid platform-specific emoji/square glyphs.
pub fn icon(ui: &mut Ui, name: &str, size: f32, tint: Color32) {
    ui.add(egui::Image::new(icon_source(name)).fit_to_exact_size(Vec2::splat(size)).tint(tint));
}

pub fn icon_button(ui: &mut Ui, name: &str, hint: &str, selected: bool, color: Color32, panel: Color32) -> bool {
    let icon = egui::Image::new(icon_source(name))
        .fit_to_exact_size(Vec2::splat(18.0)).tint(color);
    ui.add(egui::Button::image(icon)
        .fill(if selected { panel } else { Color32::TRANSPARENT })
        .stroke(egui::Stroke::NONE)
        .corner_radius(7)
        .min_size(Vec2::splat(30.0)))
        .on_hover_text(hint)
        .clicked()
}

pub fn nav_button(ui: &mut Ui, name: &str, label: &str, active: bool, ink: Color32, muted: Color32, panel: Color32) -> bool {
    let icon = egui::Image::new(icon_source(name))
        .fit_to_exact_size(Vec2::splat(19.0))
        .tint(if active { ink } else { muted });
    ui.add_sized([ui.available_width(), 43.0],
        egui::Button::image_and_text(
            icon, RichText::new(label).size(13.5).color(if active { ink } else { muted }).strong()
        ).fill(if active { panel } else { Color32::TRANSPARENT })
         .stroke(egui::Stroke::NONE)
         .corner_radius(9)
    ).clicked()
}
