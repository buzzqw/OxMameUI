//! Arcade mode: the whole screen for choosing a game, readable from a few
//! steps away and made for a gamepad or a cabinet's controls.

use super::super::fonts;
use super::super::state::{RedesignCollection, RedesignScreen, RedesignState};
use super::super::tokens::{self, RedesignTokens};
use super::super::widgets::{Fit, format_count, paint_picture};
use super::cabinet_exit::ExitMenu;
use super::cabinet_layout::{self as places, Layout};
use super::detail::{animated_hue, load_game_artwork};
use super::library::LibraryAction;
use super::library_grid::{maker_and_year, one_line, short_title, title_card};
use crate::app::MameApp;
use crate::models::{
    ArcadeBars, ArcadeExit, ArcadeHighlight, ArcadePicture, Game, GameQuery, RomStatus, one_of_each,
};
use crate::ui::panels::artwork_loader::{ArtworkLoader, ArtworkType};
use crate::{tr, trf};
use eframe::egui;
use std::collections::BTreeMap;

const PAGE: usize = 10;
/// Seconds without a touch before other games are shown, and for each of them.
const ATTRACT_AFTER: f64 = 60.0;
const ATTRACT_EVERY: f64 = 7.0;
/// Seconds after a game in which Esc does nothing: it may be the one that
/// ended the game.
const CALM: f64 = 0.7;

#[derive(Default)]
pub struct CabinetState {
    lists: Vec<GameList>,
    list: usize,
    position: usize,
    games_len: usize,
    /// Which of the lists has the favorites, if there are any.
    favorites: Option<usize>,
    /// Lists need rebuilding after favorites, history or the game list changed.
    stale: bool,
    /// The window was already full screen before arcade mode.
    was_fullscreen: bool,
    /// When it was last touched, or another game was last shown by itself.
    touched: Option<f64>,
    attracted: Option<f64>,
    /// All games that can be started, which a search goes through.
    ready: Vec<usize>,
    /// What was typed, and what was found. Without it the list is shown.
    search: String,
    found: Vec<usize>,
    pub exit_menu: Option<ExitMenu>,
    /// A game is running, or was until this time.
    was_playing: bool,
    calm_until: f64,
    /// It was opened from the settings and goes back there.
    pub from_settings: bool,
}

struct GameList {
    title: String,
    games: Vec<usize>,
}

pub fn enter(ctx: &egui::Context, app: &MameApp, state: &mut RedesignState) {
    state.pending_open = None;
    state.cabinet.touched = None;
    state.cabinet.search.clear();
    state.cabinet.exit_menu = None;
    state.cabinet.from_settings = false;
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
    state.cabinet.search.clear();
    state.cabinet.exit_menu = None;
    state.scroll_to_cursor = true;
    state.screen = if std::mem::take(&mut state.cabinet.from_settings) {
        RedesignScreen::Settings
    } else {
        RedesignScreen::Library
    };
}

impl CabinetState {
    fn current(&self) -> Option<usize> {
        self.shown().get(self.position).copied()
    }

    /// The games to choose from: those that were found or those of the list.
    fn shown(&self) -> &[usize] {
        if self.is_searching() {
            return &self.found;
        }
        (self.lists.get(self.list)).map_or(&[], |list| list.games.as_slice())
    }

    fn shows_favorites(&self) -> bool {
        !self.is_searching() && self.favorites == Some(self.list)
    }

    /// Show the favorites or, from there, all games. The highlighted game stays
    /// so if the other list has it. Returns whether there are favorites.
    fn switch_favorites(&mut self) -> bool {
        let Some(favorites) = self.favorites else {
            return false;
        };
        let game = self.current();
        self.list = if self.shows_favorites() { 0 } else { favorites };
        self.search.clear();
        self.highlight(game);
        true
    }

    fn is_searching(&self) -> bool {
        !self.search.is_empty()
    }

    /// Highlight this game if it is there, or else the first.
    fn highlight(&mut self, game: Option<usize>) {
        let place = |game| self.shown().iter().position(|&index| index == game);
        self.position = game.and_then(place).unwrap_or(0);
    }

    /// Show the whole list again, at the game that was found. Returns whether
    /// there was a search.
    pub fn end_search(&mut self) -> bool {
        let was_searching = self.is_searching();
        if was_searching {
            let game = self.current();
            self.search.clear();
            self.highlight(game);
        }
        was_searching
    }

    /// Esc was pressed. Closes the menu or ends the search, whichever is there;
    /// otherwise returns that arcade mode should be left.
    pub fn escape(&mut self, now: f64) -> bool {
        now >= self.calm_until && self.exit_menu.take().is_none() && !self.end_search()
    }

    /// Without games there is nothing but a way back to the library.
    pub fn has_games(&self) -> bool {
        !self.lists.is_empty()
    }

    fn follow_games(&mut self, is_playing: bool, now: f64) {
        if self.was_playing && !is_playing {
            self.calm_until = now + CALM;
        }
        self.was_playing = is_playing;
    }

    pub(crate) fn invalidate(&mut self) {
        self.stale = true;
    }
}

/// Every list only holds games that can be started now.
fn build(app: &MameApp, cabinet: &mut CabinetState) {
    let is_ready = |game: &Game| {
        game.status == RomStatus::Available
            && game.requires_roms
            && game.is_game()
            && !app.config.preferences.hides_kind(game)
            && game.driver_status != "preliminary"
    };
    let mut ready: Vec<(String, usize)> = one_of_each(&app.games, is_ready)
        .into_iter()
        .map(|index| (app.title_lower(index).into_owned(), index))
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
            favorites.push((app.title_lower(index).into_owned(), index));
        }
    }
    played.sort_unstable_by(|a, b| b.cmp(a));
    favorites.sort_unstable();
    let has_categories = app.config.catver_ini_path.is_some();
    let saved = app.config.saved_filters.iter().filter_map(|filter| {
        let query = GameQuery::parse(&filter.query, has_categories);
        if query == GameQuery::default() {
            return None;
        }
        let left_out = query.left_out_indexed(&app.games, &app.search_index);
        let wanted = |index: &usize| {
            let game = &app.games[*index];
            let search = crate::models::search_at(&app.games, &app.search_index, *index);
            query.wants_indexed(game, &search) && !left_out.contains(&game.name)
        };
        let games = ready.iter().copied().filter(wanted).collect();
        Some((filter.name.clone(), games))
    });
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
    lists.extend(saved);
    lists.extend(
        genres
            .into_iter()
            .map(|(genre, games)| (genre.to_string(), games)),
    );
    // Lists without games are left out, and only all games come before these.
    cabinet.favorites = (!lists[1].1.is_empty()).then_some(usize::from(!ready.is_empty()));
    cabinet.ready = ready;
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
    find(app, cabinet);
    cabinet.highlight(previous_game);
}

/// Look for what was typed. Titles that begin with it come first, then those
/// that have it further on; it can also be the maker, the year or anything the search box of the library knows.
fn find(app: &MameApp, cabinet: &mut CabinetState) {
    let query = GameQuery::parse(&cabinet.search, app.config.catver_ini_path.is_some());
    let left_out = query.left_out_indexed(&app.games, &app.search_index);
    let game = |index: &usize| &app.games[*index];
    let typed = cabinet.search.trim().to_lowercase();
    let mut found: Vec<(u8, usize)> = cabinet
        .ready
        .iter()
        .copied()
        .filter(|index| {
            let search = crate::models::search_at(&app.games, &app.search_index, *index);
            query.wants_indexed(game(index), &search) && !left_out.contains(&game(index).name)
        })
        .map(|index| {
            let title = app.title_lower(index);
            let rank = if title.starts_with(&typed) {
                0
            } else if query.words.iter().all(|word| title.contains(word)) {
                1
            } else {
                2
            };
            (rank, index)
        })
        .collect();
    found.sort_by(|(left_rank, left), (right_rank, right)| {
        left_rank
            .cmp(right_rank)
            .then_with(|| app.title_lower(*left).cmp(&app.title_lower(*right)))
    });
    cabinet.found = found.into_iter().map(|(_, index)| index).collect();
    cabinet.position = 0;
}

/// Take over what was typed since the last frame.
fn type_search(ctx: &egui::Context, app: &MameApp, cabinet: &mut CabinetState) {
    let before = cabinet.search.clone();
    let highlighted = cabinet.current();
    ctx.input(|i| {
        for event in &i.events {
            match event {
                egui::Event::Text(text) => {
                    let text = text.chars().filter(|letter| !letter.is_control());
                    cabinet.search.extend(text);
                    // A space alone marks a favorite.
                    if cabinet.search.trim().is_empty() {
                        cabinet.search.clear();
                    }
                }
                egui::Event::Key {
                    key: egui::Key::Backspace,
                    pressed: true,
                    ..
                } => {
                    cabinet.search.pop();
                }
                _ => {}
            }
        }
    });
    if cabinet.search == before {
        return;
    }
    find(app, cabinet);
    // More letters lead to the best match; fewer keep what was found.
    if cabinet.search.len() < before.len() {
        cabinet.highlight(highlighted);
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
    let now = ctx.input(|i| i.time);
    state.cabinet.follow_games(app.running_games > 0, now);
    if app.running_games > 0 {
        state.cabinet.exit_menu = None;
    } else if let Some(menu) = &mut state.cabinet.exit_menu {
        action.exit = menu.keys(ctx);
    } else {
        keys(ctx, app, state, &mut action);
        if wants_favorites(ctx) && !state.cabinet.switch_favorites() {
            let message =
                tr!("None is ready to play yet. Choose a game and press Space, or X on a gamepad.");
            app.notifications.info(tr!("Favorites"), message);
        }
    }
    attract(ctx, app, &mut state.cabinet);
    egui::CentralPanel::default()
        .frame(egui::Frame::new().fill(RedesignTokens::BG_ROOT()))
        .show(ctx, |ui| draw(ui, app, state, &mut action));
    action
}

/// Show games by chance while nobody plays, as the machines of an arcade do.
fn attract(ctx: &egui::Context, app: &MameApp, cabinet: &mut CabinetState) {
    let is_idle = app.running_games == 0 && cabinet.exit_menu.is_none();
    if !is_idle || !app.config.preferences.arcade_attract {
        cabinet.touched = None;
        return;
    }
    let (now, touched) = ctx.input(|i| (i.time, !i.events.is_empty() || !i.focused));
    if touched || cabinet.touched.is_none() {
        cabinet.touched = Some(now);
        cabinet.attracted = None;
    }
    let due = match (cabinet.attracted, cabinet.touched) {
        (Some(last), _) => last + ATTRACT_EVERY,
        (None, touched) => touched.unwrap_or(now) + ATTRACT_AFTER,
    };
    let mut wait = due - now;
    if wait <= 0.0 {
        // Whoever was looking for something has gone.
        cabinet.end_search();
        if let Some(list) = cabinet.lists.get(cabinet.list) {
            let other = |position: &usize| {
                *position != cabinet.position
                    && (app.games.get(list.games[*position])).is_some_and(|game| !game.is_mature())
            };
            let others: Vec<usize> = (0..list.games.len()).filter(other).collect();
            if !others.is_empty() {
                cabinet.position = others[super::home::random_below(others.len())];
            }
        }
        cabinet.attracted = Some(now);
        wait = ATTRACT_EVERY;
    }
    ctx.request_repaint_after(std::time::Duration::from_secs_f64(wait));
}

fn keys(ctx: &egui::Context, app: &MameApp, state: &mut RedesignState, action: &mut LibraryAction) {
    use egui::Key;
    let cabinet = &mut state.cabinet;
    // While something is typed the space bar belongs to it, unlike the button
    // of a gamepad that stands for the same key.
    let types_space = cabinet.is_searching()
        && ctx.input(|i| (i.events.iter()).any(|event| *event == egui::Event::Text(" ".into())));
    type_search(ctx, app, cabinet);
    if cabinet.lists.is_empty() {
        return;
    }
    let last = cabinet.shown().len().saturating_sub(1);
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
                cabinet.position = jump_letter(&app.games, cabinet.shown(), before, forward);
            }
        }
        // Shift first: a plain match ignores that it is held.
        if i.consume_key(egui::Modifiers::SHIFT, Key::Tab) {
            cabinet.search.clear();
            cabinet.list = (cabinet.list + lists - 1) % lists;
            cabinet.position = 0;
        } else if i.consume_key(egui::Modifiers::NONE, Key::Tab) {
            cabinet.search.clear();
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
            i.key_pressed(Key::Space) && !types_space,
        )
    });
    if play {
        action.play = Some(index);
    }
    if favorite {
        action.toggle_favorite = app.games.get(index).map(|game| game.name.clone());
    }
}

/// F2, or Y on a gamepad, which stands for a letter that comes without a text.
fn wants_favorites(ctx: &egui::Context) -> bool {
    ctx.input(|i| {
        let is_text = |event: &egui::Event| matches!(event, egui::Event::Text(_));
        let pad = i.key_pressed(egui::Key::I)
            && !i.modifiers.any()
            && !held(i, egui::Key::I)
            && !i.events.iter().any(is_text);
        pad || (i.key_pressed(egui::Key::F2) && !held(i, egui::Key::F2))
    })
}

/// The key press comes from holding the key down.
pub fn held(input: &egui::InputState, wanted: egui::Key) -> bool {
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
    let searching = state.cabinet.is_searching();
    let arcade = app.config.preferences.arcade.clone();
    let has_logos = app.config.wheel_path.is_some();
    let layout = places::layout(screen, unit, &arcade, has_logos, searching);
    let Some(game) = state
        .cabinet
        .current()
        .and_then(|index| app.games.get(index))
    else {
        if searching {
            let ink = Ink::new(false);
            draw_search(ui.painter(), &state.cabinet.search, layout.list, unit);
            if let Some(footer) = layout.footer {
                draw_footer(ui, app, &state.cabinet, footer, unit, ink);
            }
        }
        ui.painter().text(
            screen.center(),
            egui::Align2::CENTER_CENTER,
            if searching {
                tr!("Nothing matches")
            } else {
                tr!("No games ready to play. Press Esc to go back.")
            },
            fonts::semibold(24.0 * unit),
            RedesignTokens::TEXT_SECONDARY(),
        );
        draw_exit_menu(ui, app, state, action, unit);
        return;
    };
    let hue = animated_hue(
        ui.ctx(),
        &state.artwork_loader,
        game,
        egui::Id::new("cabinet_hue"),
    );
    let picture = game_picture(ui.ctx(), app, state, game);
    let is_full_screen = arcade.is_full_screen();
    let ink = Ink::new(is_full_screen);
    let base = if is_full_screen && arcade.bars == ArcadeBars::Black {
        egui::Color32::BLACK
    } else {
        RedesignTokens::BG_ROOT()
    };
    if is_full_screen {
        match &picture {
            Some(picture) => {
                if arcade.bars == ArcadeBars::Black {
                    (ui.painter()).rect_filled(screen, egui::CornerRadius::ZERO, base);
                } else {
                    RedesignTokens::glow(ui.painter(), screen, base, hue);
                }
                let filled = arcade.shown_picture() == ArcadePicture::Filled;
                let (area, part) = places::background(screen, picture.size_vec2(), filled);
                let white = egui::Color32::WHITE;
                ui.painter().image(picture.id(), area, part, white);
            }
            None => RedesignTokens::glow(ui.painter(), screen, base, hue),
        }
        let is_bright = arcade.bars == ArcadeBars::Theme && tokens::is_light();
        draw_shades(ui.painter(), screen, &layout, unit, is_bright);
    } else {
        RedesignTokens::glow(ui.painter(), screen, base, hue);
    }

    draw_wheel(ui, app, state, action, &layout, unit, ink);
    let picture = (!is_full_screen).then_some(picture);
    draw_game(ui, app, state, game, picture, &layout, unit, ink);
    if let Some(footer) = layout.footer {
        draw_footer(ui, app, &state.cabinet, footer, unit, ink);
    }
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
    draw_exit_menu(ui, app, state, action, unit);
}

fn draw_exit_menu(
    ui: &mut egui::Ui,
    app: &MameApp,
    state: &mut RedesignState,
    action: &mut LibraryAction,
    unit: f32,
) {
    if let Some(menu) = &mut state.cabinet.exit_menu {
        let is_busy = app.game_videos.is_busy() || app.game_wheels.is_running();
        action.exit = menu.draw(ui, unit, is_busy).or(action.exit);
    }
    if action.exit.is_some() {
        state.cabinet.exit_menu = None;
    }
}

/// The colours of texts that stand on no box.
#[derive(Clone, Copy)]
struct Ink {
    strong: egui::Color32,
    normal: egui::Color32,
    soft: egui::Color32,
}

impl Ink {
    /// Over a picture they are light in every theme, as its shades are dark.
    fn new(over_picture: bool) -> Self {
        if over_picture {
            Self {
                strong: egui::Color32::WHITE,
                normal: egui::Color32::from_gray(235),
                soft: egui::Color32::from_gray(200),
            }
        } else {
            Self {
                strong: RedesignTokens::TEXT_BRIGHT(),
                normal: RedesignTokens::TEXT_PRIMARY(),
                soft: RedesignTokens::TEXT_SECONDARY(),
            }
        }
    }
}

/// Darkens a full-screen picture where texts stand on it, and more so with the
/// colours of a light theme around it.
fn draw_shades(
    painter: &egui::Painter,
    screen: egui::Rect,
    layout: &Layout,
    unit: f32,
    is_bright: bool,
) {
    let black = egui::Color32::from_black_alpha;
    let shade = |area: egui::Rect, [top_left, top_right, bottom_right, bottom_left]: [u8; 4]| {
        let mut mesh = egui::Mesh::default();
        mesh.colored_vertex(area.left_top(), black(top_left));
        mesh.colored_vertex(area.right_top(), black(top_right));
        mesh.colored_vertex(area.right_bottom(), black(bottom_right));
        mesh.colored_vertex(area.left_bottom(), black(bottom_left));
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        painter.add(mesh);
    };
    let columns = |from: f32, to: f32| egui::Rect::from_x_y_ranges(from..=to, screen.y_range());
    let (edge, middle, center) = if is_bright {
        (200, 180, 190)
    } else {
        (190, 130, 150)
    };
    let fade = 140.0 * unit;
    let list = layout.list;
    match layout.align() {
        egui::Align::Min => {
            let at = list.right();
            shade(columns(screen.left(), at), [edge, middle, middle, edge]);
            shade(columns(at, at + fade), [middle, 0, 0, middle]);
        }
        egui::Align::Max => {
            let at = list.left();
            shade(columns(at, screen.right()), [middle, edge, edge, middle]);
            shade(columns(at - fade, at), [0, middle, middle, 0]);
        }
        egui::Align::Center => {
            let (from, to) = (list.left() - 24.0 * unit, list.right() + 24.0 * unit);
            shade(columns(from, to), [center; 4]);
            shade(columns(from - fade, from), [0, center, center, 0]);
            shade(columns(to, to + fade), [center, 0, 0, center]);
        }
    }
    let footer = layout.footer.map_or(0.0, |footer| footer.height());
    let texts = footer + layout.facts_height;
    if texts > 0.0 {
        let top = screen.bottom() - texts;
        let rows = |from: f32, to: f32| egui::Rect::from_x_y_ranges(screen.x_range(), from..=to);
        shade(rows(top - 60.0 * unit, top), [0, 0, 180, 180]);
        shade(rows(top, screen.bottom()), [180, 180, 225, 225]);
    }
}

/// The video of a game or, until it starts, a picture.
fn game_picture(
    ctx: &egui::Context,
    app: &MameApp,
    state: &mut RedesignState,
    game: &Game,
) -> Option<egui::TextureHandle> {
    let types = [
        ArtworkType::Screenshot,
        ArtworkType::Title,
        ArtworkType::Flyer,
    ];
    let still = load_game_artwork(ctx, &mut state.artwork_loader, game, &types, &app.config);
    (app.config.preferences.arcade_videos && app.running_games == 0)
        .then(|| state.videos.show(ctx, game, &app.config))
        .flatten()
        .or(still)
}

/// The logo of a game, shown instead of its title.
fn logo(
    ctx: &egui::Context,
    app: &MameApp,
    loader: &mut ArtworkLoader,
    game: &Game,
) -> Option<egui::TextureHandle> {
    load_game_artwork(ctx, loader, game, &[ArtworkType::Wheel], &app.config)
}

/// Titles or logos gliding past the one in the middle.
fn draw_wheel(
    ui: &mut egui::Ui,
    app: &MameApp,
    state: &mut RedesignState,
    action: &mut LibraryAction,
    layout: &Layout,
    unit: f32,
    ink: Ink,
) {
    let rect = layout.list;
    let arcade = &app.config.preferences.arcade;
    let scale = arcade.enlargement();
    let has_bar = arcade.highlight == ArcadeHighlight::Bar;
    let cabinet = &mut state.cabinet;
    let games = cabinet.shown();
    let time = ui.style().animation_time;
    let id = egui::Id::new(("cabinet_wheel", cabinet.list, &cabinet.search));
    let center = ui
        .ctx()
        .animate_value_with_time(id, cabinet.position as f32, time);
    // A long jump would only blur; keep the last few steps of it.
    let center = center.clamp(cabinet.position as f32 - 6.0, cabinet.position as f32 + 6.0);
    // Logos need more room than titles.
    let has_logos = app.config.wheel_path.is_some();
    let step = if has_logos { 88.0 } else { 62.0 } * unit;
    let top = rect.top() + layout.list_top;
    let middle = rect.center().y + if layout.has_header { 20.0 * unit } else { 0.0 };
    let reach = (rect.height() / step / 2.0).ceil() as isize + 1;
    let painter = ui
        .painter()
        .with_clip_rect(rect.expand2(egui::vec2(24.0 * unit, 0.0)));

    let chosen_slot = layout.slot(0.0, reach as f32);
    let bar = egui::Rect::from_center_size(
        egui::pos2(chosen_slot.center().x, middle),
        egui::vec2(chosen_slot.width() + 32.0 * unit, step * 1.15),
    );
    let radius = egui::CornerRadius::same(RedesignTokens::RADIUS_LG);
    let chosen = games.get(cabinet.position);
    let chosen_logo = chosen
        .and_then(|&index| app.games.get(index))
        .and_then(|game| logo(ui.ctx(), app, &mut state.artwork_loader, game));
    if !has_bar {
        // Its size alone tells which one it is.
    } else if chosen_logo.is_some() {
        // A logo has its own colours, which the accent could swallow.
        painter.rect(
            bar,
            radius,
            RedesignTokens::BG_RAISED(),
            egui::Stroke::new(3.0 * unit, RedesignTokens::ACCENT()),
            egui::StrokeKind::Inside,
        );
    } else {
        painter.rect_filled(bar, radius, RedesignTokens::ACCENT());
    }
    let mut clicked = None;
    for offset in -reach..=reach {
        let Some(position) = (center.round() as usize).checked_add_signed(offset) else {
            continue;
        };
        let Some(&index) = games.get(position) else {
            continue;
        };
        let Some(game) = app.games.get(index) else {
            continue;
        };
        let distance = position as f32 - center;
        let y = middle + places::spread(distance, step, scale);
        let slot = layout.slot(distance, reach as f32);
        if y < top || y > rect.bottom() {
            continue;
        }
        let near = 1.0 - distance.abs().min(1.0);
        let fade = (1.0 - distance.abs() / (reach as f32)).clamp(0.12, 1.0);
        let grown = 1.0 + (scale - 1.0) * near;
        let size = (22.0 + 9.0 * near) * unit * grown;
        let on_bar = if !has_bar {
            ink.strong
        } else if chosen_logo.is_some() {
            RedesignTokens::TEXT_BRIGHT()
        } else {
            RedesignTokens::ACCENT_TEXT()
        };
        let color = RedesignTokens::mix(ink.normal.gamma_multiply(fade), on_bar, near);
        let favorite = app.config.favorite_games.contains(&game.name);
        let logo = logo(ui.ctx(), app, &mut state.artwork_loader, game);
        let title = match (&logo, favorite) {
            (Some(_), true) => "★".to_string(),
            (Some(_), false) => String::new(),
            (None, true) => format!("★ {}", short_title(game)),
            (None, false) => short_title(game).to_string(),
        };
        let align = layout.align();
        // Where the title goes, or the star beside a logo.
        let mut text = slot;
        if let Some(logo) = logo {
            let star = if favorite { 40.0 * unit } else { 0.0 };
            let room = egui::vec2(slot.width() - star, step * (0.68 + 0.3 * near) * grown);
            let shape = logo.size_vec2();
            let shape = shape * (room.x / shape.x).min(room.y / shape.y);
            let free = (room.x - shape.x) * align.to_factor();
            let left = if align == egui::Align::Max {
                slot.left() + free
            } else {
                slot.left() + star + free
            };
            let place = egui::Rect::from_min_size(egui::pos2(left, y - shape.y / 2.0), shape);
            paint_picture(&painter, place, &logo, Fit::Contain, 0, fade);
            if align == egui::Align::Center {
                text = egui::Rect::from_x_y_ranges((left - star)..=left, slot.y_range());
            }
        }
        if !title.is_empty() {
            one_line(
                &painter,
                egui::pos2(text.left(), y - size * 0.62),
                text.width(),
                title,
                fonts::bold(size),
                color,
                align,
            );
        }
        let line = egui::Rect::from_center_size(
            egui::pos2(slot.center().x, y),
            egui::vec2(slot.width(), step),
        );
        let response = ui.interact(line, id.with(position), egui::Sense::click());
        if response.clicked() {
            clicked = Some((position, index));
        }
    }
    if cabinet.is_searching() {
        draw_search(&painter, &cabinet.search, rect, unit);
    } else if layout.has_header {
        painter.text(
            egui::pos2(rect.left(), rect.top() + 40.0 * unit),
            egui::Align2::LEFT_TOP,
            &cabinet.lists[cabinet.list].title,
            fonts::bold(26.0 * unit),
            ink.strong,
        );
    }
    if layout.has_header {
        painter.text(
            egui::pos2(rect.right(), rect.top() + 48.0 * unit),
            egui::Align2::RIGHT_TOP,
            trf!(
                "{} of {}",
                format_count(cabinet.position + 1),
                format_count(games.len())
            ),
            fonts::regular(17.0 * unit),
            ink.soft,
        );
    }
    // A click chooses; a click on the chosen one plays it.
    if let Some((position, index)) = clicked {
        if position == cabinet.position {
            action.play = Some(index);
        }
        cabinet.position = position;
    }
}

/// What was typed, in a box in place of the title of the list.
fn draw_search(painter: &egui::Painter, search: &str, rect: egui::Rect, unit: f32) {
    let area = egui::Rect::from_min_size(
        egui::pos2(rect.left(), rect.top() + 32.0 * unit),
        egui::vec2(rect.width() * 0.72, 46.0 * unit),
    );
    painter.rect(
        area,
        egui::CornerRadius::same(RedesignTokens::RADIUS_LG),
        RedesignTokens::BG_RAISED(),
        egui::Stroke::new(2.0 * unit, RedesignTokens::ACCENT()),
        egui::StrokeKind::Inside,
    );
    let inside = area.shrink2(egui::vec2(16.0 * unit, 4.0 * unit));
    let text = painter.layout_no_wrap(
        trf!("Search: {}", search),
        fonts::semibold(22.0 * unit),
        RedesignTokens::TEXT_BRIGHT(),
    );
    let caret = 4.0 * unit;
    // The end of a long text is where the user types.
    let left = inside.left() - (text.size().x + caret - inside.width()).max(0.0);
    let end = left + text.size().x + caret / 2.0;
    let painter = painter.with_clip_rect(inside.intersect(painter.clip_rect()));
    let top = inside.center().y - text.size().y / 2.0;
    painter.galley(egui::pos2(left, top), text, RedesignTokens::TEXT_BRIGHT());
    painter.vline(
        end,
        inside.shrink2(egui::vec2(0.0, 5.0 * unit)).y_range(),
        egui::Stroke::new(2.0 * unit, RedesignTokens::ACCENT()),
    );
}

/// The picture of a game, unless it is behind everything, and what is known
/// about the game.
#[allow(clippy::too_many_arguments)]
fn draw_game(
    ui: &mut egui::Ui,
    app: &MameApp,
    state: &mut RedesignState,
    game: &Game,
    picture: Option<Option<egui::TextureHandle>>,
    layout: &Layout,
    unit: f32,
    ink: Ink,
) {
    let rect = layout.game;
    let mut art = |types: &[ArtworkType]| {
        load_game_artwork(
            ui.ctx(),
            &mut state.artwork_loader,
            game,
            types,
            &app.config,
        )
    };
    let has_logo = art(&[ArtworkType::Wheel]).is_some();
    let painter = ui.painter();
    if let Some(screen) = picture {
        let mut top = rect.top();
        if let Some(marquee) = art(&[ArtworkType::Marquee]) {
            let area = egui::Rect::from_min_size(rect.min, egui::vec2(rect.width(), 130.0 * unit));
            paint_picture(painter, area, &marquee, Fit::Contain, 10, 1.0);
            top = area.bottom() + 18.0 * unit;
        }
        let area = egui::Rect::from_min_max(
            egui::pos2(rect.left(), top),
            egui::pos2(rect.right(), rect.bottom() - layout.facts_height),
        );
        let ratio =
            (screen.as_ref()).map_or(4.0 / 3.0, |screen| places::screen_ratio(screen.size_vec2()));
        let picture = places::contained(area, ratio);
        match &screen {
            Some(screen) => {
                painter.rect_filled(picture, egui::CornerRadius::same(14), egui::Color32::BLACK);
                paint_picture(painter, picture, screen, Fit::Fill, 14, 1.0);
            }
            None => title_card(painter, picture, game),
        }
    }
    if layout.facts_height == 0.0 {
        return;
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
    let facts = rect.bottom() - layout.facts_height + 14.0 * unit;
    line(
        facts,
        // The list tells the name only without a logo.
        if has_logo {
            game.description.clone()
        } else {
            maker_and_year(game)
        },
        fonts::semibold(22.0 * unit),
        ink.normal,
    );
    let stats = app.config.game_stats.get(&game.name);
    let plays = stats.map_or(0, |stats| stats.play_count);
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
        if let Some(time) = stats.and_then(|stats| stats.time_played()) {
            more = format!("{more}, {time}");
        }
    }
    if has_logo {
        let maker = maker_and_year(game);
        more = if more.is_empty() {
            maker
        } else {
            format!("{maker} · {more}")
        };
    }
    line(
        facts + 32.0 * unit,
        more,
        fonts::regular(17.0 * unit),
        ink.soft,
    );
}

fn draw_footer(
    ui: &mut egui::Ui,
    app: &MameApp,
    cabinet: &CabinetState,
    rect: egui::Rect,
    unit: f32,
    ink: Ink,
) {
    let leave = match app.config.preferences.arcade.exit {
        ArcadeExit::Library => tr!("Leave"),
        ArcadeExit::Quit => tr!("Quit"),
        ArcadeExit::Menu => tr!("Menu"),
    };
    let game = cabinet.current().and_then(|index| app.games.get(index));
    let favorite = if game.is_some_and(|game| app.config.favorite_games.contains(&game.name)) {
        tr!("Remove from favorites")
    } else {
        tr!("Add to favorites")
    };
    let favorites = if cabinet.shows_favorites() {
        tr!("All games")
    } else {
        tr!("Show favorites")
    };
    let hints = if cabinet.is_searching() {
        let (play, clear) = if app.gamepad.is_connected() {
            ("A", "B")
        } else {
            (tr!("Enter"), tr!("Esc"))
        };
        vec![(play, tr!("Play")), (clear, tr!("Clear the search"))]
    } else if app.gamepad.is_connected() {
        vec![
            ("A", tr!("Play")),
            ("X", favorite),
            ("Y", favorites),
            ("← →", tr!("Letter")),
            (tr!("LB RB"), tr!("List")),
            ("B", leave),
        ]
    } else {
        vec![
            ("A–Z", tr!("Search")),
            (tr!("Enter"), tr!("Play")),
            (tr!("Space"), favorite),
            ("F2", favorites),
            ("← →", tr!("Letter")),
            (tr!("Tab"), tr!("List")),
            (tr!("Esc"), leave),
        ]
    };
    let painter = ui.painter();
    // Long words on a narrow screen: smaller, rather than cut off.
    let width: f32 = (hints.iter())
        .map(|(key, what)| {
            let size = |text: &str, font| {
                let text = painter.layout_no_wrap(text.to_owned(), font, egui::Color32::WHITE);
                text.size().x
            };
            let key = size(key, fonts::bold(14.0 * unit));
            key + size(what, fonts::regular(15.0 * unit)) + 52.0 * unit
        })
        .sum();
    let unit = unit * (rect.width() / width).min(1.0);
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
            ink.soft,
        );
        x = label.right() + 26.0 * unit;
    }
}

#[cfg(test)]
mod tests {
    use super::super::cabinet_exit::ExitChoice;
    use super::*;
    use crate::testing::game;

    fn letter_list_fixture() -> (Vec<Game>, Vec<usize>) {
        let games = ["1942", "88 Games", "Asteroids", "Astro", "Bagman", "Zaxxon"]
            .iter()
            .map(|title| game(&title.to_lowercase(), title, "", ""))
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

    fn frame(ctx: &egui::Context, app: &MameApp, cabinet: &mut CabinetState, time: f64, key: bool) {
        let event = egui::Event::Key {
            key: egui::Key::F5,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        let input = egui::RawInput {
            time: Some(time),
            events: if key { vec![event] } else { Vec::new() },
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| attract(ctx, app, cabinet));
    }

    /// Type into arcade mode; `<` stands for the key that deletes.
    fn typed(ctx: &egui::Context, app: &MameApp, state: &mut RedesignState, text: &str) {
        let key = |key| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        for letter in text.chars() {
            let events = match letter {
                '<' => vec![key(egui::Key::Backspace)],
                ' ' => vec![key(egui::Key::Space), egui::Event::Text(" ".into())],
                _ => vec![egui::Event::Text(letter.into())],
            };
            press(ctx, app, state, events);
        }
    }

    fn press(
        ctx: &egui::Context,
        app: &MameApp,
        state: &mut RedesignState,
        events: Vec<egui::Event>,
    ) -> LibraryAction {
        let mut action = LibraryAction::default();
        let input = egui::RawInput {
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| keys(ctx, app, state, &mut action));
        action
    }

    fn arcade() -> (egui::Context, MameApp, RedesignState) {
        let mut app = MameApp::for_tests(Default::default());
        (app.games, _) = letter_list_fixture();
        app.games[0].manufacturer = "Astro Games".to_owned();
        let mut state = RedesignState::default();
        build(&app, &mut state.cabinet);
        (egui::Context::default(), app, state)
    }

    #[test]
    fn typing_in_arcade_mode_looks_for_games() {
        let (ctx, app, mut state) = arcade();
        typed(&ctx, &app, &mut state, "ast");
        // Those with it in the title come before that of the maker.
        assert_eq!(state.cabinet.shown(), [2, 3, 0]);
        typed(&ctx, &app, &mut state, "ro g");
        assert_eq!(state.cabinet.search, "astro g");
        assert_eq!(state.cabinet.shown(), [0]);
        typed(&ctx, &app, &mut state, "<<x");
        assert_eq!(state.cabinet.current(), None);
        typed(&ctx, &app, &mut state, "<");
        assert_eq!(state.cabinet.shown(), [3, 0]);

        // The whole list comes back at the game that was found.
        typed(&ctx, &app, &mut state, "<<<<<");
        assert!(!state.cabinet.is_searching());
        assert_eq!(state.cabinet.shown().len(), 6);
        assert_eq!(state.cabinet.current(), Some(3));
        typed(&ctx, &app, &mut state, "ga");
        assert_eq!(state.cabinet.shown(), [1, 0]);
        typed(&ctx, &app, &mut state, "<<b");
        assert_eq!(state.cabinet.shown(), [4]);
        typed(&ctx, &app, &mut state, "<a");
        // "Bagman" only has the letter; the others begin with it.
        assert_eq!(state.cabinet.shown(), [2, 3, 1, 4, 5, 0]);
        typed(&ctx, &app, &mut state, "<zax");
        assert!(state.cabinet.end_search() && !state.cabinet.end_search());
        assert_eq!(state.cabinet.current(), Some(5));
    }

    #[test]
    fn the_space_bar_types_only_in_a_search() {
        let (ctx, app, mut state) = arcade();
        let key = egui::Event::Key {
            key: egui::Key::Space,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        let keyboard = vec![key.clone(), egui::Event::Text(" ".into())];
        let marked = press(&ctx, &app, &mut state, keyboard.clone());
        assert_eq!(marked.toggle_favorite.as_deref(), Some("1942"));
        assert!(!state.cabinet.is_searching());

        typed(&ctx, &app, &mut state, "88");
        let marked = press(&ctx, &app, &mut state, keyboard);
        assert_eq!(marked.toggle_favorite, None);
        assert_eq!(state.cabinet.search, "88 ");
        // A gamepad sends the key without a text.
        let marked = press(&ctx, &app, &mut state, vec![key]);
        assert_eq!(marked.toggle_favorite.as_deref(), Some("88 games"));
    }

    #[test]
    fn texts_over_a_picture_are_light_in_every_theme() {
        let ink = Ink::new(true);
        for color in [ink.strong, ink.normal, ink.soft] {
            assert!(color.to_array().iter().all(|&part| part >= 180));
        }
        let ink = Ink::new(false);
        assert_eq!(ink.strong, RedesignTokens::TEXT_BRIGHT());
        assert_eq!(ink.normal, RedesignTokens::TEXT_PRIMARY());
        assert_eq!(ink.soft, RedesignTokens::TEXT_SECONDARY());
    }

    /// One whole pass of arcade mode.
    fn pass(
        ctx: &egui::Context,
        app: &mut MameApp,
        state: &mut RedesignState,
        time: f64,
        events: Vec<egui::Event>,
    ) -> LibraryAction {
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1600.0, 900.0));
        let input = egui::RawInput {
            time: Some(time),
            screen_rect: Some(screen),
            events,
            ..Default::default()
        };
        let mut action = LibraryAction::default();
        let _ = ctx.run(input, |ctx| action = show(ctx, app, state));
        action
    }

    fn pressed(key: egui::Key) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }
    }

    #[test]
    fn the_menu_keeps_keys_from_the_list() {
        use egui::Key;
        let (ctx, mut app, mut state) = arcade();
        RedesignTokens::install_fonts(&ctx);
        state.cabinet.exit_menu = Some(ExitMenu::new(true));
        for event in [
            pressed(Key::ArrowUp),
            pressed(Key::ArrowDown),
            pressed(Key::Space),
            pressed(Key::F2),
            egui::Event::Text("a".into()),
        ] {
            let action = pass(&ctx, &mut app, &mut state, 1.0, vec![event]);
            assert!(action.exit.is_none() && action.play.is_none());
            assert!(action.toggle_favorite.is_none());
        }
        assert_eq!(state.cabinet.position, 0);
        assert!(!state.cabinet.is_searching() && state.cabinet.exit_menu.is_some());
        let action = pass(&ctx, &mut app, &mut state, 1.0, vec![pressed(Key::Enter)]);
        assert_eq!(action.exit, Some(ExitChoice::Cancel));
        assert!(action.play.is_none() && state.cabinet.exit_menu.is_none());
    }

    #[test]
    fn escape_goes_back_one_step_at_a_time() {
        let (ctx, app, mut state) = arcade();
        typed(&ctx, &app, &mut state, "ast");
        state.cabinet.exit_menu = Some(ExitMenu::new(true));
        assert!(!state.cabinet.escape(1.0) && state.cabinet.exit_menu.is_none());
        assert!(!state.cabinet.escape(1.0) && !state.cabinet.is_searching());
        assert!(state.cabinet.escape(1.0));
    }

    #[test]
    fn the_escape_that_ends_a_game_does_not_leave_arcade_mode() {
        let mut cabinet = CabinetState::default();
        cabinet.follow_games(true, 10.0);
        cabinet.follow_games(false, 90.0);
        assert!(!cabinet.escape(90.1));
        cabinet.follow_games(false, 90.5);
        assert!(cabinet.escape(90.8));
    }

    /// Whatever is chosen, it is drawn, and the chosen game can be clicked.
    #[test]
    fn every_look_is_drawn() {
        use crate::models::{ArcadeListPlace, ArcadeSettings};
        let (ctx, mut app, mut state) = arcade();
        RedesignTokens::install_fonts(&ctx);
        app.config.favorite_games = ["astro"].map(String::from).into();
        state.cabinet.position = 3;
        let mut time = 0.0;
        for &list_place in ArcadeListPlace::ALL {
            for &picture in ArcadePicture::ALL {
                for &highlight in ArcadeHighlight::ALL {
                    for texts in [true, false] {
                        app.config.preferences.arcade = ArcadeSettings {
                            list_place,
                            picture,
                            highlight,
                            show_list: texts,
                            show_facts: texts,
                            show_keys: texts,
                            ..Default::default()
                        };
                        time += 1.0;
                        pass(&ctx, &mut app, &mut state, time, Vec::new());
                        let screen = ctx.screen_rect();
                        let arcade = &app.config.preferences.arcade;
                        let list = places::layout(screen, 1.0, arcade, false, false).list;
                        let pos = list.center() + egui::vec2(0.0, if texts { 20.0 } else { 0.0 });
                        let click = |pressed| egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: egui::Modifiers::NONE,
                        };
                        let events = vec![egui::Event::PointerMoved(pos), click(true)];
                        pass(&ctx, &mut app, &mut state, time + 0.1, events);
                        let action =
                            pass(&ctx, &mut app, &mut state, time + 0.2, vec![click(false)]);
                        assert_eq!(action.play, Some(3), "{list_place:?} {picture:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn one_key_shows_the_favorites_and_all_games_again() {
        let (ctx, mut app, mut state) = arcade();
        assert!(!state.cabinet.switch_favorites());
        app.config.favorite_games = ["astro", "zaxxon"].map(String::from).into();
        refresh(&app, &mut state.cabinet);
        typed(&ctx, &app, &mut state, "zax");
        assert!(state.cabinet.switch_favorites() && state.cabinet.shows_favorites());
        assert_eq!(state.cabinet.shown(), [3, 5]);
        assert_eq!(state.cabinet.current(), Some(5));
        assert!(state.cabinet.switch_favorites() && !state.cabinet.shows_favorites());
        assert_eq!(state.cabinet.shown().len(), 6);
        assert_eq!(state.cabinet.current(), Some(5));

        let pressed = |key, text: Option<&str>| {
            let event = egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            };
            let text = text.map(|text| egui::Event::Text(text.to_owned()));
            let input = egui::RawInput {
                events: std::iter::once(event).chain(text).collect(),
                ..Default::default()
            };
            let mut wanted = false;
            let _ = ctx.run(input, |ctx| wanted = wants_favorites(ctx));
            wanted
        };
        assert!(pressed(egui::Key::F2, None));
        // Y on a gamepad, and the letter on a keyboard.
        assert!(pressed(egui::Key::I, None));
        assert!(!pressed(egui::Key::I, Some("i")));
    }

    #[test]
    fn a_search_outlives_a_rebuild_of_the_lists() {
        let (ctx, app, mut state) = arcade();
        typed(&ctx, &app, &mut state, "ast");
        state.cabinet.position = 1;
        refresh(&app, &mut state.cabinet);
        assert_eq!(state.cabinet.shown(), [2, 3, 0]);
        assert_eq!(state.cabinet.current(), Some(3));
    }

    #[test]
    fn other_games_are_shown_only_when_nobody_touches_it() {
        let ctx = egui::Context::default();
        let mut app = MameApp::for_tests(Default::default());
        (app.games, _) = letter_list_fixture();
        let mut cabinet = CabinetState {
            lists: vec![GameList {
                title: String::new(),
                games: (0..6).collect(),
            }],
            ..Default::default()
        };
        frame(&ctx, &app, &mut cabinet, 0.0, false);
        frame(&ctx, &app, &mut cabinet, 50.0, true);
        frame(&ctx, &app, &mut cabinet, 100.0, false);
        assert_eq!(cabinet.position, 0);
        frame(&ctx, &app, &mut cabinet, 111.0, false);
        let first = cabinet.position;
        assert_ne!(first, 0);
        frame(&ctx, &app, &mut cabinet, 113.0, false);
        assert_eq!(cabinet.position, first);
        frame(&ctx, &app, &mut cabinet, 119.0, false);
        let second = cabinet.position;
        assert_ne!(second, first);

        // The window sleeps during a game: that time does not count.
        app.running_games = 1;
        frame(&ctx, &app, &mut cabinet, 120.0, false);
        app.running_games = 0;
        frame(&ctx, &app, &mut cabinet, 900.0, false);
        assert_eq!(cabinet.position, second);

        app.config.preferences.arcade_attract = false;
        frame(&ctx, &app, &mut cabinet, 2000.0, false);
        assert_eq!(cabinet.position, second);
    }

    #[test]
    fn arcade_mode_lists_one_version_and_can_leave_out_adult_games() {
        let mut app = MameApp::for_tests(Default::default());
        app.games = vec![
            game("sfiii3", "Street Fighter III", "", ""),
            game("sfiii3n", "Street Fighter III (NO CD)", "", ""),
            game("strip", "Mahjong", "", ""),
        ];
        app.games[0].status = RomStatus::ChdMissing;
        app.games[1].is_clone = true;
        app.games[1].parent = Some("sfiii3".to_owned());
        app.games[2].category = "Tabletop / Mahjong * Mature *".to_owned();
        let all = |app: &MameApp| {
            let mut cabinet = CabinetState::default();
            build(app, &mut cabinet);
            cabinet.lists[0].games.clone()
        };
        assert_eq!(all(&app), [2, 1]);
        app.config.preferences.modern_hide_mature = true;
        assert_eq!(all(&app), [1]);
    }

    #[test]
    fn saved_filters_are_lists_of_arcade_mode() {
        let mut app = MameApp::for_tests(Default::default());
        (app.games, _) = letter_list_fixture();
        app.games[2].players = 2;
        for (name, query) in [("Two", "p:2"), ("Empty", "nothing"), ("Blank", "p:")] {
            app.config.saved_filters.push(crate::models::SavedFilter {
                name: name.into(),
                query: query.into(),
            });
        }
        let mut cabinet = CabinetState::default();
        build(&app, &mut cabinet);
        let titles: Vec<_> = cabinet.lists.iter().map(|list| &list.title).collect();
        assert!(titles.iter().any(|title| *title == "Two"), "{titles:?}");
        assert!(
            !titles
                .iter()
                .any(|title| *title == "Empty" || *title == "Blank")
        );
        let two = cabinet.lists.iter().find(|list| list.title == "Two");
        assert_eq!(two.unwrap().games, [2]);
    }
}
