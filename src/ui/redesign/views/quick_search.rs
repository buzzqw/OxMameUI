//! Results under the search box, on every screen but the library: there the
//! games themselves follow what is typed.

use super::super::fonts;
use super::super::state::RedesignState;
use super::super::tokens::RedesignTokens;
use super::super::widgets::{Fit, genre_symbol, paint_picture};
use super::detail::load_game_artwork;
use super::library_grid::{maker_and_year, one_line, tile_types};
use crate::app::MameApp;
use crate::models::query::squash;
use crate::models::{Game, GameQuery, GameSearch, RomStatus, TileArt, search_at};
use crate::tr;
use eframe::egui;
use rayon::prelude::*;

const RESULTS: usize = 7;
const ROW: f32 = 54.0;
const MIN_WIDTH: f32 = 420.0;

#[derive(Default)]
pub struct QuickSearch {
    query: String,
    games_len: usize,
    results: Vec<usize>,
    total: usize,
    highlighted: usize,
    /// Drawn in the last frame, so the keys belong to it.
    pub open: bool,
}

impl QuickSearch {
    pub fn best(&self) -> Option<usize> {
        self.results.first().copied()
    }

    /// Forget results built from a previous game list.
    pub(crate) fn invalidate_games(&mut self) {
        self.query.clear();
        self.games_len = usize::MAX;
        self.results.clear();
        self.total = 0;
        self.highlighted = 0;
        self.open = false;
    }
}

pub enum QuickAction {
    Open(usize),
    /// Everything that matches, in the library.
    ShowAll,
    Close,
}

/// How well a game answers the words typed: lower is better, `None` is no match.
fn rank(
    game: &Game,
    search: &GameSearch,
    words: &[&str],
    whole: &str,
    squashed_whole: &str,
) -> Option<(u8, usize)> {
    let title = search.title.as_str();
    if !words.iter().all(|word| {
        title.contains(word)
            || search.squashed_title.contains(word)
            || search.name.contains(word)
            || search.manufacturer.contains(word)
            || search.year == *word
    }) {
        return None;
    }
    // The very title or set typed comes first, whatever else is true of it.
    if search.name == whole || search.squashed_short == squashed_whole {
        return Some((u8::from(search.name != whole), title.len()));
    }
    let closeness = if search.squashed_title.starts_with(squashed_whole) {
        0
    } else if words.iter().all(|word| {
        title
            .split(|c: char| !c.is_alphanumeric())
            .any(|part| part.starts_with(word))
    }) {
        1
    } else if title.contains(whole) {
        2
    } else {
        3
    };
    let handicap = u8::from(game.status != RomStatus::Available) * 2
        + u8::from(game.is_clone)
        + u8::from(!game.is_game()) * 2
        + u8::from(game.is_gambling());
    let broken = u8::from(game.driver_status == "preliminary") * 2;
    Some((2 + closeness + handicap + broken, title.len()))
}

/// The best few matches, and how many there are in all.
#[cfg(test)]
fn find(games: &[Game], text: &str, has_categories: bool) -> (Vec<usize>, usize) {
    let searches: Vec<_> = games.iter().map(GameSearch::new).collect();
    find_indexed(games, &searches, text, has_categories)
}

fn find_indexed(
    games: &[Game],
    searches: &[GameSearch],
    text: &str,
    has_categories: bool,
) -> (Vec<usize>, usize) {
    let query = GameQuery::parse(text, has_categories);
    if query == GameQuery::default() {
        return (Vec::new(), 0);
    }
    let whole = query.words.join(" ");
    let words: Vec<&str> = query.words.iter().map(String::as_str).collect();
    let left_out = query.left_out_indexed(games, searches);
    let squashed_whole = squash(&whole);
    let mut found: Vec<_> = games
        .par_iter()
        .enumerate()
        .filter(|(index, game)| {
            let search = search_at(games, searches, *index);
            game.is_machine()
                && query.wants_kind_indexed(game, &search)
                && !left_out.contains(&game.name)
        })
        .filter_map(|(index, game)| {
            let search = search_at(games, searches, index);
            rank(game, &search, &words, &whole, &squashed_whole).map(|rank| (rank, index))
        })
        .collect();
    let total = found.len();
    found.sort_unstable();
    found.truncate(RESULTS);
    (found.into_iter().map(|(_, index)| index).collect(), total)
}

/// Take the keys before the text box sees them.
pub fn keys(ctx: &egui::Context, state: &mut RedesignState) -> Option<QuickAction> {
    if !state.quick.open {
        return None;
    }
    let none = egui::Modifiers::NONE;
    let (up, down, enter, escape) = ctx.input_mut(|i| {
        (
            i.consume_key(none, egui::Key::ArrowUp),
            i.consume_key(none, egui::Key::ArrowDown),
            i.consume_key(none, egui::Key::Enter),
            i.consume_key(none, egui::Key::Escape),
        )
    });
    let quick = &mut state.quick;
    // One step past the results is "show all".
    if down {
        quick.highlighted = (quick.highlighted + 1).min(quick.results.len());
    }
    if up {
        quick.highlighted = quick.highlighted.saturating_sub(1);
    }
    if escape {
        return Some(QuickAction::Close);
    }
    if enter {
        return Some(match quick.results.get(quick.highlighted) {
            Some(&index) => QuickAction::Open(index),
            None => QuickAction::ShowAll,
        });
    }
    None
}

pub fn show(
    ctx: &egui::Context,
    app: &MameApp,
    state: &mut RedesignState,
    field: &egui::Response,
) -> Option<QuickAction> {
    let query = state.search_text_buf.trim();
    let was_open = std::mem::replace(&mut state.quick.open, false);
    let popup = egui::Id::new("quick_search_results");
    let pointer_inside = ctx
        .memory(|memory| memory.area_rect(popup))
        .zip(ctx.input(|i| i.pointer.interact_pos()))
        .is_some_and(|(area, pos)| area.contains(pos));
    // Clicking a result takes the focus away from the box one frame before
    // the click is complete.
    if query.is_empty() || !(field.has_focus() || (was_open && pointer_inside)) {
        return None;
    }
    if state.quick.query.as_str() != query || state.quick.games_len != app.games.len() {
        let (results, total) = find_indexed(
            &app.games,
            &app.search_index,
            query,
            app.config.catver_ini_path.is_some(),
        );
        state.quick.results = results;
        state.quick.total = total;
        state.quick.highlighted = 0;
        state.quick.query = query.to_string();
        state.quick.games_len = app.games.len();
    }
    state.quick.open = true;

    let mut action = None;
    let width = field.rect.width().max(MIN_WIDTH);
    let left = field.rect.center().x - width / 2.0;
    egui::Area::new(popup)
        .order(egui::Order::Foreground)
        .fixed_pos(egui::pos2(left.max(8.0), field.rect.bottom() + 6.0))
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(RedesignTokens::BG_SURFACE())
                .stroke(egui::Stroke::new(1.0_f32, RedesignTokens::BORDER_STRONG()))
                .corner_radius(egui::CornerRadius::same(RedesignTokens::RADIUS_LG))
                .shadow(egui::Shadow {
                    offset: [0, 8],
                    blur: 24,
                    spread: 0,
                    color: egui::Color32::from_black_alpha(110),
                })
                .inner_margin(6)
                .show(ui, |ui| {
                    ui.set_width(width - 12.0);
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let result_count = state.quick.results.len();
                    for position in 0..result_count {
                        let Some(&index) = state.quick.results.get(position) else {
                            break;
                        };
                        let Some(game) = app.games.get(index) else {
                            continue;
                        };
                        if result(ui, app, state, position, game).clicked() {
                            action = Some(QuickAction::Open(index));
                        }
                    }
                    if footer(ui, state).clicked() {
                        action = Some(QuickAction::ShowAll);
                    }
                });
        });
    action
}

fn row(
    ui: &mut egui::Ui,
    state: &mut RedesignState,
    position: usize,
    height: f32,
) -> (egui::Rect, egui::Response) {
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), height),
        egui::Sense::click(),
    );
    if response.hovered() && ui.input(|i| i.pointer.delta() != egui::Vec2::ZERO) {
        state.quick.highlighted = position;
    }
    if state.quick.highlighted == position {
        ui.painter().rect_filled(
            rect,
            egui::CornerRadius::same(RedesignTokens::RADIUS_MD),
            RedesignTokens::BG_RAISED(),
        );
    }
    (
        rect,
        response.on_hover_cursor(egui::CursorIcon::PointingHand),
    )
}

fn result(
    ui: &mut egui::Ui,
    app: &MameApp,
    state: &mut RedesignState,
    position: usize,
    game: &Game,
) -> egui::Response {
    let (rect, response) = row(ui, state, position, ROW);
    let picture =
        egui::Rect::from_min_size(rect.min + egui::vec2(6.0, 6.0), egui::vec2(56.0, 42.0));
    let texture = load_game_artwork(
        ui.ctx(),
        &mut state.artwork_loader,
        game,
        tile_types(TileArt::Screen),
        &app.config,
    );
    let painter = ui.painter();
    painter.rect_filled(picture, egui::CornerRadius::same(4), egui::Color32::BLACK);
    match texture {
        Some(texture) => {
            paint_picture(painter, picture, &texture, Fit::Fill, 4, 1.0);
        }
        None => {
            painter.text(
                picture.center(),
                egui::Align2::CENTER_CENTER,
                genre_symbol(game.genre()),
                fonts::regular(18.0),
                egui::Color32::from_gray(150),
            );
        }
    }
    let left = picture.right() + 12.0;
    let ready = game.status == RomStatus::Available;
    let status_width = if ready { 0.0 } else { 100.0 };
    let width = rect.right() - left - status_width - 10.0;
    one_line(
        painter,
        egui::pos2(left, rect.top() + 9.0),
        width,
        game.description.clone(),
        fonts::semibold(13.5),
        RedesignTokens::TEXT_BRIGHT(),
        egui::Align::Min,
    );
    one_line(
        painter,
        egui::pos2(left, rect.top() + 28.0),
        width,
        maker_and_year(game),
        fonts::regular(12.0),
        RedesignTokens::TEXT_MUTED(),
        egui::Align::Min,
    );
    if !ready {
        painter.text(
            rect.right_center() - egui::vec2(10.0, 0.0),
            egui::Align2::RIGHT_CENTER,
            RedesignTokens::status_label(game.status),
            fonts::regular(12.0),
            RedesignTokens::status_color(game.status),
        );
    }
    response
}

fn footer(ui: &mut egui::Ui, state: &mut RedesignState) -> egui::Response {
    let total = state.quick.total;
    let position = state.quick.results.len();
    let (rect, response) = row(ui, state, position, 34.0);
    let text = match total {
        0 => tr!("No game matches. Look in the library").to_string(),
        1 => tr!("Show it in the library").to_string(),
        _ => tr!("Show all in the library").to_string(),
    };
    ui.painter().text(
        rect.left_center() + egui::vec2(10.0, 0.0),
        egui::Align2::LEFT_CENTER,
        text,
        fonts::semibold(12.5),
        RedesignTokens::ACCENT(),
    );
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::game;

    fn catalog() -> Vec<Game> {
        let mut games = vec![
            game("superpac", "Super Pac-Man", "Namco", "1982"),
            game("pacland", "Pac-Land", "Namco", "1984"),
            game("pacman", "Pac-Man", "Namco", "1980"),
            game("packetman", "Packetman", "Sanritsu", "1981"),
            game("sf2", "Street Fighter II", "Capcom", "1991"),
        ];
        games[3].status = RomStatus::Missing;
        games
    }

    fn found(games: &[Game], query: &str) -> Vec<usize> {
        find(games, query, true).0
    }

    #[test]
    fn invalidating_games_drops_cached_results_and_reopens_on_next_search() {
        let games = catalog();
        let (results, total) = find(&games, "pac", true);
        let mut quick = QuickSearch {
            query: "pac".to_string(),
            games_len: games.len(),
            results,
            total,
            highlighted: 2,
            open: true,
        };

        quick.invalidate_games();

        assert!(quick.results.is_empty());
        assert_eq!(quick.total, 0);
        assert_eq!(quick.highlighted, 0);
        assert_eq!(quick.best(), None);
        assert!(!quick.open);
        assert_ne!(quick.games_len, games.len());
    }

    #[test]
    fn ranking_prefers_exact_titles_then_available_sets() {
        let mut games = catalog();

        let (matches, total) = find(&games, "pac", true);
        assert_eq!(total, 4);
        assert_eq!(matches, [2, 1, 0, 3]);
        assert_eq!(found(&games, "capcom 1991"), [4]);
        assert_eq!(found(&games, "fighter street"), [4]);
        assert_eq!(find(&games, "  ", true).1, 0);

        // Punctuation in titles is ignored when matching the same words.
        assert_eq!(found(&games, "pacman"), [2, 0]);

        games[2].driver_status = "preliminary".to_string();
        assert_eq!(found(&games, "pac"), [1, 0, 2, 3]);
    }
}
