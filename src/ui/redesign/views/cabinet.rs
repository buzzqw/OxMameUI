//! Arcade mode: the whole screen for choosing a game, readable from a few
//! steps away and made for a gamepad or a cabinet's controls.

use super::super::fonts;
use super::super::state::{RedesignCollection, RedesignScreen, RedesignState};
use super::super::tokens::RedesignTokens;
use super::super::widgets::{Fit, format_count, paint_picture};
use super::detail::{animated_hue, load_game_artwork};
use super::library::LibraryAction;
use super::library_grid::{maker_and_year, one_line, short_title, title_card};
use crate::app::MameApp;
use crate::models::{Game, RomStatus};
use crate::ui::panels::artwork_loader::ArtworkType;
use crate::{tr, trf};
use eframe::egui;
use std::collections::BTreeMap;

const PAGE: usize = 10;

#[derive(Default)]
pub struct CabinetState {
    lists: Vec<GameList>,
    list: usize,
    position: usize,
    games_len: usize,
    /// Lists need rebuilding after favorites, history or the game list changed.
    stale: bool,
    /// The window was already full screen before arcade mode.
    was_fullscreen: bool,
}

struct GameList {
    title: String,
    games: Vec<usize>,
}

pub fn enter(ctx: &egui::Context, app: &MameApp, state: &mut RedesignState) {
    state.pending_open = None;
    state.cabinet.was_fullscreen = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
    build(app, &mut state.cabinet);
    // Start from the game that was highlighted.
    if let Some(cursor) = state.cursor
        && let Some(position) = state
            .cabinet
            .lists
            .first()
            .and_then(|list| list.games.iter().position(|&index| index == cursor))
    {
        state.cabinet.position = position;
    }
    state.screen = RedesignScreen::Cabinet;
    ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(true));
}

pub fn leave(ctx: &egui::Context, state: &mut RedesignState) {
    if !state.cabinet.was_fullscreen {
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
    }
    state.cursor = state.cabinet.current().or(state.cursor);
    state.scroll_to_cursor = true;
    state.screen = RedesignScreen::Library;
}

impl CabinetState {
    fn current(&self) -> Option<usize> {
        self.lists.get(self.list)?.games.get(self.position).copied()
    }

    pub(crate) fn invalidate(&mut self) {
        self.stale = true;
    }
}

/// Every list only holds games that can be started now.
fn build(app: &MameApp, cabinet: &mut CabinetState) {
    let mut ready: Vec<(String, usize)> = app
        .games
        .iter()
        .enumerate()
        .filter(|(_, game)| {
            game.status == RomStatus::Available
                && game.requires_roms
                && !game.is_clone
                && game.is_game()
                && !(app.config.preferences.modern_hide_gambling && game.is_gambling())
                && !(app.config.preferences.modern_hide_pocket && game.is_pocket_game())
                && game.driver_status != "preliminary"
        })
        .map(|(index, game)| (game.description.to_lowercase(), index))
        .collect();
    ready.sort_unstable();
    let ready: Vec<usize> = ready.into_iter().map(|(_, index)| index).collect();

    let mut played: Vec<(&str, usize)> = Vec::new();
    let mut favorites: Vec<(String, usize)> = Vec::new();
    for (index, game) in app.games.iter().enumerate() {
        if game.status != RomStatus::Available {
            continue;
        }
        if let Some(stats) = app.config.game_stats.get(&game.name) {
            played.push((stats.last_played.as_deref().unwrap_or_default(), index));
        }
        if app.config.favorite_games.contains(&game.name) {
            favorites.push((game.description.to_lowercase(), index));
        }
    }
    played.sort_unstable_by(|a, b| b.cmp(a));
    favorites.sort_unstable();
    let mut genres: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for &index in &ready {
        let genre = app.games[index].genre();
        if !genre.is_empty() {
            genres.entry(genre).or_default().push(index);
        }
    }

    let mut lists = vec![
        (tr!("All games").to_string(), ready.clone()),
        (
            RedesignCollection::Favorites.label().to_string(),
            favorites.into_iter().map(|(_, index)| index).collect(),
        ),
        (
            tr!("Played lately").to_string(),
            played.into_iter().map(|(_, index)| index).collect(),
        ),
    ];
    lists.extend(
        genres
            .into_iter()
            .map(|(genre, games)| (genre.to_string(), games)),
    );
    cabinet.lists = lists
        .into_iter()
        .filter(|(_, games)| !games.is_empty())
        .map(|(title, games)| GameList { title, games })
        .collect();
    cabinet.list = 0;
    cabinet.position = 0;
    cabinet.games_len = app.games.len();
    cabinet.stale = false;
}

/// Rebuild the lists but keep the highlighted game and list when possible.
fn refresh(app: &MameApp, cabinet: &mut CabinetState) {
    let previous_game = cabinet.current();
    let previous_list = cabinet
        .lists
        .get(cabinet.list)
        .map(|list| list.title.clone());
    build(app, cabinet);
    if let Some(title) = previous_list
        && let Some(index) = cabinet.lists.iter().position(|list| list.title == title)
    {
        cabinet.list = index;
    }
    if let Some(game) = previous_game
        && let Some(position) = cabinet
            .lists
            .get(cabinet.list)
            .and_then(|list| list.games.iter().position(|&index| index == game))
    {
        cabinet.position = position;
    }
}

/// The first letter a title is filed under; digits share one.
fn letter(game: &Game) -> char {
    game.description
        .chars()
        .find(|c| c.is_alphanumeric())
        .map_or('#', |c| {
            if c.is_ascii_digit() {
                '#'
            } else {
                c.to_uppercase().next().unwrap_or(c)
            }
        })
}

/// Start of the next letter, or of this one and then the previous.
fn jump_letter(games: &[Game], list: &[usize], position: usize, forward: bool) -> usize {
    if list.is_empty() || position >= list.len() {
        return 0;
    }
    let at = |position: usize| letter(&games[list[position]]);
    let here = at(position);
    if forward {
        return (position..list.len())
            .find(|&next| at(next) != here)
            .unwrap_or(list.len() - 1);
    }
    let first_of = |mut position: usize| {
        let letter = at(position);
        while position > 0 && at(position - 1) == letter {
            position -= 1;
        }
        position
    };
    let start = first_of(position);
    if start < position || start == 0 {
        start
    } else {
        first_of(start - 1)
    }
}

pub fn show(ctx: &egui::Context, app: &mut MameApp, state: &mut RedesignState) -> LibraryAction {
    let mut action = LibraryAction::default();
    if state.cabinet.stale || state.cabinet.games_len != app.games.len() {
        refresh(app, &mut state.cabinet);
    }
    if app.running_games == 0 {
        keys(ctx, app, state, &mut action);
    }
    egui::CentralPanel::default()
        .frame(egui::Frame::new().fill(RedesignTokens::BG_ROOT()))
        .show(ctx, |ui| draw(ui, app, state, &mut action));
    action
}

fn keys(ctx: &egui::Context, app: &MameApp, state: &mut RedesignState, action: &mut LibraryAction) {
    use egui::Key;
    let cabinet = &mut state.cabinet;
    let Some(count) = cabinet.lists.get(cabinet.list).map(|list| list.games.len()) else {
        return;
    };
    if count == 0 {
        return;
    }
    let last = count - 1;
    let lists = cabinet.lists.len();
    let before = cabinet.position;
    ctx.input_mut(|i| {
        let wheel = i.raw_scroll_delta.y;
        if i.key_pressed(Key::ArrowUp) || wheel > 0.0 {
            // Past an end the list goes round, unless the key is held down.
            cabinet.position = match before {
                0 if !held(i, Key::ArrowUp) => last,
                position => position.saturating_sub(1),
            };
        }
        if i.key_pressed(Key::ArrowDown) || wheel < 0.0 {
            cabinet.position = if before < last {
                before + 1
            } else if held(i, Key::ArrowDown) {
                last
            } else {
                0
            };
        }
        if i.key_pressed(Key::PageUp) {
            cabinet.position = before.saturating_sub(PAGE);
        }
        if i.key_pressed(Key::PageDown) {
            cabinet.position = (before + PAGE).min(last);
        }
        if i.key_pressed(Key::Home) {
            cabinet.position = 0;
        }
        if i.key_pressed(Key::End) {
            cabinet.position = last;
        }
        for (key, forward) in [(Key::ArrowLeft, false), (Key::ArrowRight, true)] {
            if i.key_pressed(key) {
                let games = &cabinet.lists[cabinet.list].games;
                cabinet.position = jump_letter(&app.games, games, before, forward);
            }
        }
        // Shift first: a plain match ignores that it is held.
        if i.consume_key(egui::Modifiers::SHIFT, Key::Tab) {
            cabinet.list = (cabinet.list + lists - 1) % lists;
            cabinet.position = 0;
        } else if i.consume_key(egui::Modifiers::NONE, Key::Tab) {
            cabinet.list = (cabinet.list + 1) % lists;
            cabinet.position = 0;
        }
    });
    let Some(index) = state.cabinet.current() else {
        return;
    };
    let (play, favorite) = ctx.input(|i| {
        (
            i.key_pressed(Key::Enter) && !held(i, Key::Enter),
            i.key_pressed(Key::Space),
        )
    });
    if play {
        action.play = Some(index);
    }
    if favorite {
        action.toggle_favorite = app.games.get(index).map(|game| game.name.clone());
    }
}

/// The key press comes from holding the key down.
fn held(input: &egui::InputState, wanted: egui::Key) -> bool {
    input.events.iter().any(|event| {
        matches!(event, egui::Event::Key { key, pressed: true, repeat: true, .. } if *key == wanted)
    })
}

fn draw(
    ui: &mut egui::Ui,
    app: &mut MameApp,
    state: &mut RedesignState,
    action: &mut LibraryAction,
) {
    let screen = ui.max_rect();
    // Sizes follow the height, so a television and a laptop look alike.
    let unit = (screen.height() / 900.0).clamp(0.55, 2.4);
    let Some(game) = state
        .cabinet
        .current()
        .and_then(|index| app.games.get(index))
    else {
        ui.painter().text(
            screen.center(),
            egui::Align2::CENTER_CENTER,
            tr!("No games ready to play. Press Esc to go back."),
            fonts::semibold(24.0 * unit),
            RedesignTokens::TEXT_SECONDARY(),
        );
        return;
    };
    let hue = animated_hue(
        ui.ctx(),
        &state.artwork_loader,
        game,
        egui::Id::new("cabinet_hue"),
    );
    RedesignTokens::glow(ui.painter(), screen, RedesignTokens::BG_ROOT(), hue);

    let margin = 48.0 * unit;
    let split = screen.left() + screen.width() * 0.46;
    let footer = screen.bottom() - 58.0 * unit;
    let wheel = egui::Rect::from_min_max(
        egui::pos2(screen.left() + margin, screen.top()),
        egui::pos2(split - 24.0 * unit, footer),
    );
    draw_wheel(ui, app, state, action, wheel, unit);
    let side = egui::Rect::from_min_max(
        egui::pos2(split + 12.0 * unit, screen.top() + 40.0 * unit),
        egui::pos2(screen.right() - margin, footer - 16.0 * unit),
    );
    draw_game(ui, app, state, game, side, unit);
    draw_footer(
        ui,
        app,
        egui::Rect::from_min_max(
            egui::pos2(screen.left() + margin, footer),
            egui::pos2(screen.right() - margin, screen.bottom()),
        ),
        unit,
    );
    if app.running_games > 0 {
        ui.painter().rect_filled(
            screen,
            egui::CornerRadius::ZERO,
            egui::Color32::from_black_alpha(190),
        );
        ui.painter().text(
            screen.center(),
            egui::Align2::CENTER_CENTER,
            trf!("Playing {}", short_title(game)),
            fonts::bold(34.0 * unit),
            egui::Color32::WHITE,
        );
    }
}

/// Titles gliding past the one in the middle.
fn draw_wheel(
    ui: &mut egui::Ui,
    app: &MameApp,
    state: &mut RedesignState,
    action: &mut LibraryAction,
    rect: egui::Rect,
    unit: f32,
) {
    let cabinet = &mut state.cabinet;
    let list = &cabinet.lists[cabinet.list];
    let time = ui.style().animation_time;
    let id = egui::Id::new(("cabinet_wheel", cabinet.list));
    let center = ui
        .ctx()
        .animate_value_with_time(id, cabinet.position as f32, time);
    // A long jump would only blur; keep the last few steps of it.
    let center = center.clamp(cabinet.position as f32 - 6.0, cabinet.position as f32 + 6.0);
    let step = 62.0 * unit;
    let middle = rect.center().y + 20.0 * unit;
    let reach = (rect.height() / step / 2.0).ceil() as isize + 1;
    let painter = ui
        .painter()
        .with_clip_rect(rect.expand2(egui::vec2(24.0 * unit, 0.0)));

    let bar = egui::Rect::from_center_size(
        egui::pos2(rect.center().x, middle),
        egui::vec2(rect.width() + 32.0 * unit, step * 1.15),
    );
    painter.rect_filled(
        bar,
        egui::CornerRadius::same(RedesignTokens::RADIUS_LG),
        RedesignTokens::ACCENT(),
    );
    let mut clicked = None;
    for offset in -reach..=reach {
        let Some(position) = (center.round() as usize).checked_add_signed(offset) else {
            continue;
        };
        let Some(&index) = list.games.get(position) else {
            continue;
        };
        let Some(game) = app.games.get(index) else {
            continue;
        };
        let distance = position as f32 - center;
        let y = middle + distance * step;
        if y < rect.top() + 96.0 * unit || y > rect.bottom() {
            continue;
        }
        let near = 1.0 - distance.abs().min(1.0);
        let fade = (1.0 - distance.abs() / (reach as f32)).clamp(0.12, 1.0);
        let size = (22.0 + 9.0 * near) * unit;
        let color = RedesignTokens::mix(
            RedesignTokens::TEXT_PRIMARY().gamma_multiply(fade),
            RedesignTokens::ACCENT_TEXT(),
            near,
        );
        let favorite = app.config.favorite_games.contains(&game.name);
        let title = if favorite {
            format!("★ {}", short_title(game))
        } else {
            short_title(game).to_string()
        };
        one_line(
            &painter,
            egui::pos2(rect.left(), y - size * 0.62),
            rect.width(),
            title,
            fonts::bold(size),
            color,
        );
        let line = egui::Rect::from_center_size(
            egui::pos2(rect.center().x, y),
            egui::vec2(rect.width(), step),
        );
        let response = ui.interact(line, id.with(position), egui::Sense::click());
        if response.clicked() {
            clicked = Some((position, index));
        }
    }
    painter.text(
        egui::pos2(rect.left(), rect.top() + 40.0 * unit),
        egui::Align2::LEFT_TOP,
        &list.title,
        fonts::bold(26.0 * unit),
        RedesignTokens::TEXT_BRIGHT(),
    );
    painter.text(
        egui::pos2(rect.right(), rect.top() + 48.0 * unit),
        egui::Align2::RIGHT_TOP,
        trf!(
            "{} of {}",
            format_count(cabinet.position + 1),
            format_count(list.games.len())
        ),
        fonts::regular(17.0 * unit),
        RedesignTokens::TEXT_SECONDARY(),
    );
    // A click chooses; a click on the chosen one plays it.
    if let Some((position, index)) = clicked {
        if position == cabinet.position {
            action.play = Some(index);
        }
        cabinet.position = position;
    }
}

fn draw_game(
    ui: &mut egui::Ui,
    app: &MameApp,
    state: &mut RedesignState,
    game: &Game,
    rect: egui::Rect,
    unit: f32,
) {
    let mut art = |types: &[ArtworkType]| {
        load_game_artwork(
            ui.ctx(),
            &mut state.artwork_loader,
            game,
            types,
            &app.config,
        )
    };
    let marquee = art(&[ArtworkType::Marquee]);
    let screen = art(&[
        ArtworkType::Screenshot,
        ArtworkType::Title,
        ArtworkType::Flyer,
    ]);
    let painter = ui.painter();
    let mut top = rect.top();
    if let Some(marquee) = marquee {
        let area = egui::Rect::from_min_size(rect.min, egui::vec2(rect.width(), 130.0 * unit));
        paint_picture(painter, area, &marquee, Fit::Contain, 10, 1.0);
        top = area.bottom() + 18.0 * unit;
    }
    let facts_height = 96.0 * unit;
    let area = egui::Rect::from_min_max(
        egui::pos2(rect.left(), top),
        egui::pos2(rect.right(), rect.bottom() - facts_height),
    );
    let ratio = screen.as_ref().map_or(4.0 / 3.0, |screen| {
        let size = screen.size_vec2();
        // Old screens had square-looking pixels neither way: 4:3 or 3:4.
        if size.x >= size.y {
            4.0 / 3.0
        } else {
            3.0 / 4.0
        }
    });
    let size = if area.width() / area.height().max(1.0) > ratio {
        egui::vec2(area.height() * ratio, area.height())
    } else {
        egui::vec2(area.width(), area.width() / ratio)
    };
    let picture = egui::Rect::from_center_size(area.center(), size);
    match &screen {
        Some(screen) => {
            painter.rect_filled(picture, egui::CornerRadius::same(14), egui::Color32::BLACK);
            paint_picture(painter, picture, screen, Fit::Fill, 14, 1.0);
        }
        None => title_card(painter, picture, game),
    }

    let line = |y: f32, text: String, font, color| {
        let mut job = egui::text::LayoutJob::simple_singleline(text, font, color);
        job.wrap = egui::text::TextWrapping::truncate_at_width(rect.width());
        let galley = painter.layout_job(job);
        painter.galley(
            egui::pos2(rect.center().x - galley.size().x / 2.0, y),
            galley,
            color,
        );
    };
    let facts = rect.bottom() - facts_height + 14.0 * unit;
    line(
        facts,
        maker_and_year(game),
        fonts::semibold(22.0 * unit),
        RedesignTokens::TEXT_PRIMARY(),
    );
    let plays = app
        .config
        .game_stats
        .get(&game.name)
        .map_or(0, |stats| stats.play_count);
    let mut more = game.category.clone();
    if plays > 0 {
        let played = if plays == 1 {
            tr!("played once").to_string()
        } else {
            trf!("played {} times", plays)
        };
        more = if more.is_empty() {
            played
        } else {
            format!("{more}, {played}")
        };
    }
    line(
        facts + 32.0 * unit,
        more,
        fonts::regular(17.0 * unit),
        RedesignTokens::TEXT_SECONDARY(),
    );
}

fn draw_footer(ui: &mut egui::Ui, app: &MameApp, rect: egui::Rect, unit: f32) {
    let hints: [(&str, &str); 5] = if app.gamepad.is_connected() {
        [
            ("A", tr!("Play")),
            ("X", tr!("Favorite")),
            ("← →", tr!("Letter")),
            (tr!("LB RB"), tr!("List")),
            ("B", tr!("Leave")),
        ]
    } else {
        [
            (tr!("Enter"), tr!("Play")),
            (tr!("Space"), tr!("Favorite")),
            ("← →", tr!("Letter")),
            (tr!("Tab"), tr!("List")),
            (tr!("Esc"), tr!("Leave")),
        ]
    };
    let painter = ui.painter();
    let mut x = rect.left();
    for (key, what) in hints {
        let key = painter.layout_no_wrap(
            key.to_string(),
            fonts::bold(14.0 * unit),
            RedesignTokens::TEXT_BRIGHT(),
        );
        let cap = egui::Rect::from_min_size(
            egui::pos2(x, rect.center().y - 14.0 * unit),
            egui::vec2(key.size().x + 18.0 * unit, 28.0 * unit),
        );
        painter.rect_filled(
            cap,
            egui::CornerRadius::same(RedesignTokens::RADIUS_MD),
            RedesignTokens::BG_RAISED(),
        );
        painter.galley(
            cap.center() - key.size() / 2.0,
            key,
            RedesignTokens::TEXT_BRIGHT(),
        );
        let label = painter.text(
            egui::pos2(cap.right() + 8.0 * unit, rect.center().y),
            egui::Align2::LEFT_CENTER,
            what,
            fonts::regular(15.0 * unit),
            RedesignTokens::TEXT_SECONDARY(),
        );
        x = label.right() + 26.0 * unit;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::game;

    fn letter_list_fixture() -> (Vec<Game>, Vec<usize>) {
        let games = ["1942", "88 Games", "Asteroids", "Astro", "Bagman", "Zaxxon"]
            .iter()
            .map(|title| game("x", title, "", ""))
            .collect::<Vec<_>>();
        let list = (0..games.len()).collect();
        (games, list)
    }

    #[test]
    fn letter_jumps_move_between_title_groups_in_both_directions() {
        let (games, list) = letter_list_fixture();

        assert_eq!(jump_letter(&games, &list, 0, true), 2);
        assert_eq!(jump_letter(&games, &list, 2, true), 4);
        assert_eq!(jump_letter(&games, &list, 5, true), 5);
        assert_eq!(jump_letter(&games, &list, 3, false), 2);
        assert_eq!(jump_letter(&games, &list, 2, false), 0);
        assert_eq!(jump_letter(&games, &list, 0, false), 0);
        assert_eq!(jump_letter(&games, &[], 0, true), 0);
        // A stale position cannot index past the end of the list.
        assert_eq!(jump_letter(&games, &list, list.len() + 4, true), 0);
        assert_eq!(jump_letter(&games, &list, list.len() + 4, false), 0);
    }
}
