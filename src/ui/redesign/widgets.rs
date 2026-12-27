//! Shared widgets for the redesign shell.

use super::{fonts, tokens::RedesignTokens};
use crate::mame::download_queue::{DownloadProgress, DownloadState};
use crate::mame::version_manager::format_bytes;
use crate::{tr, trf};
use eframe::egui;

pub fn section_header(ui: &mut egui::Ui, label: &str) {
    ui.label(
        egui::RichText::new(label)
            .font(fonts::semibold(13.5))
            .color(RedesignTokens::TEXT_SECONDARY()),
    );
}

/// A quiet sign for a genre, used where a game has no picture of its own.
pub fn genre_symbol(genre: &str) -> &'static str {
    match genre {
        "Shooter" => "🚀",
        "Fighter" => "👊",
        "Driving" => "🚗",
        "Sports" => "⚽",
        "Puzzle" => "🔲",
        "Maze" => "👻",
        "Platform" | "Climbing" => "🏃",
        "Quiz" => "❓",
        "Music Game" | "Musical Instrument" | "Music Player" => "🎵",
        "Slot Machine" | "Gambling" | "Casino" => "🎲",
        "Tabletop" | "Board Game" | "Card Games" => "♠",
        "Computer" => "💻",
        "Ball & Paddle" => "🎾",
        "Electromechanical" => "⚙",
        _ => "🎮",
    }
}

/// How a picture sits in a box whose proportions are not its own.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Fit {
    /// Whole, with the box showing around it.
    Contain,
    /// Filling the box when little would be cut off, otherwise whole.
    Fill,
}

fn contained_in(rect: egui::Rect, picture_size: egui::Vec2) -> egui::Rect {
    let scale = (rect.width() / picture_size.x).min(rect.height() / picture_size.y);
    egui::Rect::from_center_size(rect.center(), picture_size * scale)
}

fn whole_texture() -> egui::Rect {
    egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0))
}

/// A picture with rounded corners. Returns the area it covers.
pub fn paint_picture(
    painter: &egui::Painter,
    rect: egui::Rect,
    texture: &egui::TextureHandle,
    fit: Fit,
    radius: u8,
    opacity: f32,
) -> egui::Rect {
    let picture_size = texture.size_vec2();
    if picture_size.x <= 0.0 || picture_size.y <= 0.0 || !rect.is_positive() {
        return rect;
    }

    let mut uv = whole_texture();
    let area = if fit == Fit::Fill {
        let ratio = (picture_size.x / picture_size.y) / (rect.width() / rect.height());
        if (0.72..=1.38).contains(&ratio) {
            let visible = egui::vec2((1.0 / ratio).min(1.0), ratio.min(1.0));
            uv = egui::Rect::from_center_size(egui::pos2(0.5, 0.5), visible);
            rect
        } else {
            contained_in(rect, picture_size)
        }
    } else {
        contained_in(rect, picture_size)
    };

    let corner = if area.width() >= rect.width() - 1.0 && area.height() >= rect.height() - 1.0 {
        radius
    } else {
        0
    };
    painter.add(
        egui::epaint::RectShape::filled(
            area,
            egui::CornerRadius::same(corner),
            egui::Color32::WHITE.gamma_multiply(opacity),
        )
        .with_texture(texture.id(), uv),
    );
    area
}

/// `44,215`.
pub fn format_count(count: usize) -> String {
    let mut text = count.to_string();
    let mut comma = text.len();
    while comma > 3 {
        comma -= 3;
        text.insert(comma, ',');
    }
    text
}

const ROUNDED: egui::CornerRadius = egui::CornerRadius::same(RedesignTokens::RADIUS_MD);

/// The box that groups what belongs together on a page.
pub fn card_frame() -> egui::Frame {
    let border = egui::Stroke::new(1.0_f32, RedesignTokens::BORDER());
    egui::Frame::new()
        .inner_margin(egui::vec2(16.0, 14.0))
        .corner_radius(RedesignTokens::RADIUS_LG)
        .fill(RedesignTokens::BG_PANEL())
        .stroke(border)
}

pub fn secondary_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let text = egui::RichText::new(label).font(fonts::semibold(13.0));
    let text = text.color(RedesignTokens::TEXT_PRIMARY());
    ui.add(egui::Button::new(text).corner_radius(ROUNDED))
}

pub fn accent_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    ui.scope(|ui| {
        let widgets = &mut ui.style_mut().visuals.widgets;
        widgets.inactive.weak_bg_fill = RedesignTokens::ACCENT();
        widgets.inactive.bg_stroke = egui::Stroke::NONE;
        widgets.hovered.weak_bg_fill = RedesignTokens::ACCENT_HOVER();
        widgets.hovered.bg_stroke = egui::Stroke::NONE;
        widgets.active.weak_bg_fill = RedesignTokens::ACCENT_HOVER();
        widgets.active.bg_stroke = egui::Stroke::NONE;

        ui.add(
            egui::Button::new(
                egui::RichText::new(label)
                    .font(fonts::bold(13.0))
                    .color(RedesignTokens::ACCENT_TEXT()),
            )
            .corner_radius(egui::CornerRadius::same(RedesignTokens::RADIUS_MD)),
        )
    })
    .inner
}

/// Words that do something when clicked, and light up under the pointer.
///
/// A link of egui always has the same color, whatever its text wants.
pub fn text_link(
    ui: &mut egui::Ui,
    label: &str,
    font: egui::FontId,
    color: egui::Color32,
) -> egui::Response {
    let text = egui::RichText::new(label).font(font).color(color);
    let words = egui::Label::new(text)
        .selectable(false)
        .sense(egui::Sense::click());
    let (at, galley, response) = words.layout_in_ui(ui);
    let lit = response.hovered().then(RedesignTokens::TEXT_BRIGHT);
    let mut shape = egui::epaint::TextShape::new(at, galley, color);
    shape.override_text_color = lit;
    ui.painter().add(shape);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A dot that shows how something is by its color.
pub fn status_dot(ui: &mut egui::Ui, color: egui::Color32) {
    const SIZE: f32 = 8.0;
    let (_, place) = ui.allocate_space(egui::Vec2::splat(SIZE));
    ui.painter()
        .circle_filled(place.center(), SIZE / 2.0, color);
}

/// One of several views of a page; the open one is outlined.
pub fn tab_button<T: PartialEq>(ui: &mut egui::Ui, current: &mut T, value: T, label: &str) {
    let selected = *current == value;
    let mut button = egui::Button::new(
        egui::RichText::new(label)
            .font(fonts::semibold(12.5))
            .color(if selected {
                RedesignTokens::TEXT_BRIGHT()
            } else {
                RedesignTokens::TEXT_SECONDARY()
            }),
    )
    .selected(selected);
    if selected {
        button = button.stroke(egui::Stroke::new(1.0_f32, RedesignTokens::ACCENT()));
    }
    if ui.add(button).clicked() {
        *current = value;
    }
}

fn status_line(ui: &mut egui::Ui, text: String, color: egui::Color32) {
    ui.add(egui::Label::new(egui::RichText::new(text).size(11.5).color(color)).wrap());
}

fn running_download(ui: &mut egui::Ui, progress: &DownloadProgress, hue: egui::Color32) {
    let total = progress.total_bytes.filter(|total| *total > 0);
    let amount = match total {
        Some(total) => trf!(
            " {} of {}",
            format_bytes(progress.downloaded),
            format_bytes(total)
        ),
        None if progress.downloaded > 0 => {
            format!(" {}", format_bytes(progress.downloaded))
        }
        None => String::new(),
    };
    let fraction = total.map_or(0.0, |total| progress.downloaded as f32 / total as f32);
    ui.add(
        egui::ProgressBar::new(fraction.clamp(0.0, 1.0))
            .fill(hue.gamma_multiply(0.55))
            .text(format!("{}{amount}", progress.step))
            .desired_width(ui.available_width()),
    );
}

/// Progress or outcome of one download.
pub fn download_status(ui: &mut egui::Ui, state: &DownloadState, hue: egui::Color32) {
    match state {
        DownloadState::Waiting => status_line(
            ui,
            tr!("Waiting for another download to finish").to_string(),
            RedesignTokens::TEXT_MUTED(),
        ),
        DownloadState::Running(progress) => running_download(ui, progress, hue),
        DownloadState::Done(note) => status_line(ui, note.clone(), RedesignTokens::STATUS_OK()),
        DownloadState::Failed(error) => status_line(
            ui,
            trf!("Could not download: {}", error),
            RedesignTokens::STATUS_MISSING(),
        ),
    }
}

/// Where the parts of a row go that is a single thing to click.
fn inside_row(ui: &mut egui::Ui, row: egui::Rect, indent: f32, gap: f32) -> egui::Ui {
    let from_left = egui::Layout::left_to_right(egui::Align::Center);
    let mut inside = ui.new_child(egui::UiBuilder::new().max_rect(row).layout(from_left));
    // What does not fit must not reach over the next column.
    inside.shrink_clip_rect(row);
    inside.spacing_mut().item_spacing.x = gap;
    inside.add_space(indent);
    inside
}

/// Text on a row. If it could be selected, it would take the clicks.
fn row_text(ui: &mut egui::Ui, text: &str, font: egui::FontId, color: egui::Color32) {
    let text = egui::RichText::new(text).font(font).color(color);
    ui.add(egui::Label::new(text).selectable(false));
}

/// A choice that can be on or off, with the number of things it stands for.
pub fn checkbox_row(
    ui: &mut egui::Ui,
    checked: &mut bool,
    label: &str,
    count: Option<usize>,
) -> egui::Response {
    let size = egui::vec2(ui.available_width(), 30.0);
    let (row, response) = ui.allocate_exact_size(size, egui::Sense::click());
    *checked ^= response.clicked();
    if response.hovered() {
        let fill = RedesignTokens::BG_HOVER();
        ui.painter().rect_filled(row, ROUNDED, fill);
    }
    let mut inside = inside_row(ui, row, 9.0, 8.0);

    let (_, tick) = inside.allocate_space(egui::Vec2::splat(14.0));
    let (fill, color) = if *checked {
        (RedesignTokens::ACCENT(), RedesignTokens::TEXT_BRIGHT())
    } else {
        (egui::Color32::TRANSPARENT, RedesignTokens::TEXT_SECONDARY())
    };
    let border = egui::Stroke::new(1.0_f32, RedesignTokens::BORDER_STRONG());
    let corners = RedesignTokens::RADIUS_SM;
    (inside.painter()).rect(tick, corners, fill, border, egui::StrokeKind::Inside);
    if *checked {
        let hook = [(3.0, 7.0), (6.0, 10.5), (11.5, 3.0)];
        let hook = hook.map(|(x, y)| tick.min + egui::vec2(x, y));
        let pen = egui::Stroke::new(1.8_f32, RedesignTokens::ACCENT_TEXT());
        inside.painter().line(hook.to_vec(), pen);
    }

    row_text(&mut inside, label, fonts::regular(13.0), color);
    if let Some(count) = count {
        let from_right = egui::Layout::right_to_left(egui::Align::Center);
        inside.with_layout(from_right, |ui| {
            ui.add_space(10.0);
            let color = RedesignTokens::TEXT_MUTED();
            row_text(ui, &format_count(count), fonts::regular(11.5), color);
        });
    }
    response
}

/// One of the entries of a list, of which one is open.
pub fn sidebar_row(
    ui: &mut egui::Ui,
    selected: bool,
    content: impl FnOnce(&mut egui::Ui),
) -> egui::Response {
    // It lies below the content, but its size is only known after that.
    let background = ui.painter().add(egui::Shape::Noop);
    let margin = egui::Margin::symmetric(10, 7);
    let width = (ui.available_width() - margin.sum().x).max(0.0);
    let row = egui::Frame::new().inner_margin(margin).show(ui, |ui| {
        ui.set_width(width);
        content(ui);
    });
    let response = row.response.interact(egui::Sense::click());
    let fill = match response.hovered() {
        _ if selected => RedesignTokens::BG_RAISED(),
        true => RedesignTokens::BG_HOVER(),
        false => return response,
    };
    let shape = egui::Shape::rect_filled(response.rect, ROUNDED, fill);
    ui.painter().set(background, shape);
    response
}

/// The title of a part that can be folded. While it is, `active_hint` tells
/// what is chosen in it.
pub fn collapsible_header(
    ui: &mut egui::Ui,
    label: &str,
    open: &mut bool,
    active_hint: Option<&str>,
) -> egui::Response {
    let size = egui::vec2(ui.available_width(), 24.0);
    let (row, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let color = if response.hovered() {
        RedesignTokens::STATUS_NEUTRAL()
    } else {
        RedesignTokens::TEXT_FAINT()
    };
    let mut inside = inside_row(ui, row, 10.0, 6.0);
    row_text(&mut inside, label, fonts::semibold(13.0), color);
    let from_right = egui::Layout::right_to_left(egui::Align::Center);
    inside.with_layout(from_right, |ui| {
        ui.add_space(8.0);
        let (arrow, hint) = if *open {
            ("▾", None)
        } else {
            ("▸", active_hint)
        };
        row_text(ui, arrow, fonts::regular(10.0), color);
        if let Some(hint) = hint {
            let hint = egui::RichText::new(hint).font(fonts::semibold(11.0));
            let hint = egui::Label::new(hint.color(RedesignTokens::ACCENT()));
            let from_left = egui::Layout::left_to_right(egui::Align::Center);
            ui.with_layout(from_left, |ui| ui.add(hint.truncate().selectable(false)));
        }
    });
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    fn genre_fixture() -> [(&'static str, &'static str); 23] {
        [
            ("Shooter", "🚀"),
            ("Fighter", "👊"),
            ("Driving", "🚗"),
            ("Sports", "⚽"),
            ("Puzzle", "🔲"),
            ("Maze", "👻"),
            ("Platform", "🏃"),
            ("Climbing", "🏃"),
            ("Quiz", "❓"),
            ("Music Game", "🎵"),
            ("Musical Instrument", "🎵"),
            ("Music Player", "🎵"),
            ("Slot Machine", "🎲"),
            ("Gambling", "🎲"),
            ("Casino", "🎲"),
            ("Tabletop", "♠"),
            ("Board Game", "♠"),
            ("Card Games", "♠"),
            ("Computer", "💻"),
            ("Ball & Paddle", "🎾"),
            ("Electromechanical", "⚙"),
            ("Unlisted genre", "🎮"),
            ("", "🎮"),
        ]
    }

    #[test]
    fn long_numbers_are_grouped() {
        let numbers = [0, 12, 999, 1_000, 50_368, 123_456, 7_654_321];
        let expected = ["0", "12", "999", "1,000", "50,368", "123,456", "7,654,321"];
        assert_eq!(numbers.map(format_count), expected);
    }

    #[test]
    fn a_click_on_a_row_switches_it_and_words_answer_too() {
        let ctx = egui::Context::default();
        fonts::install(&ctx);
        let mut checked = false;
        let mut words = 0;
        let mut frame = |at: Option<(f32, bool)>| {
            let mut input = egui::RawInput::default();
            if let Some((y, pressed)) = at {
                let pos = egui::pos2(30.0, y);
                input.events = vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ];
            }
            let mut places = [0.0; 2];
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let row = checkbox_row(ui, &mut checked, "Only favorites", Some(12));
                    let color = egui::Color32::GRAY;
                    let link = text_link(ui, "Clear all filters", fonts::regular(13.0), color);
                    words += usize::from(link.clicked());
                    places = [row.rect.center().y, link.rect.center().y];
                });
            });
            (places, checked, words)
        };
        frame(None);
        let ([row, link], ..) = frame(None);
        let mut click = |y| {
            frame(Some((y, true)));
            let (_, checked, words) = frame(Some((y, false)));
            (checked, words)
        };
        assert_eq!(click(row), (true, 0));
        assert_eq!(click(link), (true, 1));
        assert_eq!(click(row), (false, 1));
    }

    #[test]
    fn genre_symbols_match_and_render_with_installed_fonts() {
        let ctx = egui::Context::default();
        fonts::install(&ctx);
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            for (genre, expected) in genre_fixture() {
                let symbol = genre_symbol(genre);
                assert_eq!(symbol, expected, "symbol for {genre:?}");
                assert!(
                    ctx.fonts(|fonts| fonts.has_glyphs(&fonts::regular(16.0), symbol)),
                    "missing glyph for {genre:?}: {symbol}"
                );
            }
        });
    }
}
