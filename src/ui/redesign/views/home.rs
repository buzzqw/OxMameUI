//! The first page: what was played last, favorites, and a few games of each
//! genre to choose from.

use super::super::fonts;
use super::super::state::{RedesignCollection, RedesignState, TableRow};
use super::super::tokens::RedesignTokens;
use super::super::widgets::{Fit, accent_button, paint_picture, secondary_button, text_link};
use super::detail::{animated_hue, load_game_artwork};
use super::library::LibraryAction;
use super::library_grid::{
    CAPTION, GAP, columns_for, maker_and_year, picture_height, tile, title_card,
};
use crate::app::MameApp;
use crate::models::{Game, RomStatus, TileArt};
use crate::tr;
use crate::ui::panels::artwork_loader::ArtworkType;
use eframe::egui;
use std::collections::HashMap;
use std::hash::{BuildHasher, Hash, Hasher, RandomState};

/// Games kept for each row; a wide window shows more of them.
const PER_ROW: usize = 16;
const GENRE_ROWS: usize = 8;
const TILE: f32 = 190.0;
const MARGIN: f32 = 28.0;
const HERO_HEIGHT: f32 = 320.0;

pub struct HomeState {
    pub stale: bool,
    rows: Vec<HomeRow>,
    /// Games good enough to be suggested.
    candidates: Vec<usize>,
    featured: Option<usize>,
    /// Chosen by "Surprise me", so it wins over the game played last.
    surprise: bool,
    games_len: usize,
    /// Row and column under the keyboard or gamepad.
    pub focus: Option<(usize, usize)>,
    columns: usize,
    scroll_to_focus: bool,
    /// Keeps the suggestions the same until the program is started again.
    seed: u64,
}

impl Default for HomeState {
    fn default() -> Self {
        Self {
            stale: true,
            rows: Vec::new(),
            candidates: Vec::new(),
            featured: None,
            surprise: false,
            games_len: 0,
            focus: None,
            columns: 1,
            scroll_to_focus: false,
            seed: RandomState::new().hash_one(0_u8),
        }
    }
}

struct HomeRow {
    title: String,
    collection: RedesignCollection,
    genre: Option<String>,
    games: Vec<usize>,
}

/// A number below `limit`, good enough to pick a game.
pub fn random_below(limit: usize) -> usize {
    let number = RandomState::new().hash_one(std::time::Instant::now());
    (number % limit.max(1) as u64) as usize
}

fn suggestible(game: &Game) -> bool {
    game.status == RomStatus::Available
        && !game.is_clone
        && game.requires_roms
        && game.is_game()
        && !game.is_mature()
        && game.driver_status != "preliminary"
}

/// Some of these games, always the same ones for a seed.
fn sample(games: &[Game], from: &[usize], seed: u64, count: usize) -> Vec<usize> {
    let mut keyed: Vec<(u64, usize)> = from
        .iter()
        .filter_map(|&index| {
            let game = games.get(index)?;
            let mut hasher = std::hash::DefaultHasher::new();
            seed.hash(&mut hasher);
            game.name.hash(&mut hasher);
            Some((hasher.finish(), index))
        })
        .collect();
    keyed.sort_unstable();
    keyed.truncate(count);
    keyed.into_iter().map(|(_, index)| index).collect()
}

fn rebuild(app: &MameApp, home: &mut HomeState) {
    home.stale = false;
    home.games_len = app.games.len();
    home.candidates.clear();
    let mut genres: HashMap<&str, Vec<usize>> = HashMap::new();
    let mut played: Vec<(&str, usize)> = Vec::new();
    let mut favorites: Vec<usize> = Vec::new();
    for (index, game) in app.games.iter().enumerate() {
        if let Some(last) = app
            .config
            .game_stats
            .get(&game.name)
            .and_then(|stats| stats.last_played.as_deref())
        {
            played.push((last, index));
        }
        if app.config.favorite_games.contains(&game.name) {
            favorites.push(index);
        }
        if suggestible(game)
            && !(app.config.preferences.modern_hide_gambling && game.is_gambling())
            && !(app.config.preferences.modern_hide_pocket && game.is_pocket_game())
        {
            home.candidates.push(index);
            genres.entry(game.genre()).or_default().push(index);
        }
    }
    played.sort_unstable_by(|a, b| b.cmp(a));
    favorites.sort_by_key(|&index| app.games[index].description.to_lowercase());

    if !home.surprise || home.featured.is_none_or(|index| index >= app.games.len()) {
        home.surprise = false;
        home.featured = played
            .first()
            .map(|&(_, index)| index)
            .or_else(|| sample(&app.games, &home.candidates, home.seed, 1).pop());
    }

    let mut rows = Vec::new();
    let mut add = |title: &str, collection, genre: Option<&str>, games: Vec<usize>| {
        if !games.is_empty() {
            rows.push(HomeRow {
                title: title.to_string(),
                collection,
                genre: genre.map(str::to_string),
                games,
            });
        }
    };
    // The latest one already fills the top of the page.
    add(
        tr!("Keep playing"),
        RedesignCollection::Played,
        None,
        played
            .iter()
            .skip(1)
            .take(PER_ROW)
            .map(|&(_, index)| index)
            .collect(),
    );
    favorites.truncate(PER_ROW);
    add(
        tr!("Favorites"),
        RedesignCollection::Favorites,
        None,
        favorites,
    );
    let mut genres: Vec<_> = genres.into_iter().collect();
    genres.sort_unstable_by(|a, b| b.1.len().cmp(&a.1.len()).then(a.0.cmp(b.0)));
    for (genre, games) in genres.into_iter().take(GENRE_ROWS) {
        let some = sample(&app.games, &games, home.seed, PER_ROW);
        if genre.is_empty() {
            add(
                tr!("From your collection"),
                RedesignCollection::Available,
                None,
                some,
            );
        } else {
            add(genre, RedesignCollection::Available, Some(genre), some);
        }
    }
    home.rows = rows;
}

/// Whether there is anything to put on the page.
pub fn has_content(app: &MameApp, state: &mut RedesignState) -> bool {
    if state.home.stale || state.home.games_len != app.games.len() {
        rebuild(app, &mut state.home);
    }
    state.home.featured.is_some()
}

pub fn show(ctx: &egui::Context, app: &mut MameApp, state: &mut RedesignState) -> LibraryAction {
    let mut action = LibraryAction::default();
    state.preview_visible = false;
    egui::CentralPanel::default()
        .frame(egui::Frame::new().fill(RedesignTokens::BG_ROOT()))
        .show(ctx, |ui| {
            if !has_content(app, state) {
                empty(ui, app, state);
                return;
            }
            let scroll = egui::ScrollArea::vertical()
                .id_salt("home")
                .auto_shrink([false, false]);
            scroll.show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                hero(ui, app, state, &mut action);
                let rows = std::mem::take(&mut state.home.rows);
                for (number, row) in rows.iter().enumerate() {
                    game_row(ui, app, state, &mut action, number, row);
                }
                // Something may have asked for a rebuild while they were out.
                if state.home.rows.is_empty() {
                    state.home.rows = rows;
                }
                ui.add_space(24.0);
            });
        });
    super::library::process_pending_open(ctx, state, &mut action);
    action
}

fn empty(ui: &mut egui::Ui, app: &mut MameApp, state: &mut RedesignState) {
    use crate::models::LoadingStage;
    ui.vertical_centered(|ui| {
        ui.add_space(ui.available_height() * 0.3);
        match app.loading_stage {
            LoadingStage::LoadingMame | LoadingStage::ScanningRoms => {
                ui.add(egui::Spinner::new().size(34.0));
                ui.add_space(12.0);
                ui.label(
                    egui::RichText::new(tr!("Looking at your games…"))
                        .font(fonts::semibold(16.0))
                        .color(RedesignTokens::TEXT_SECONDARY()),
                );
            }
            _ => {
                ui.label(
                    egui::RichText::new(tr!("No games ready to play yet"))
                        .font(fonts::bold(22.0))
                        .color(RedesignTokens::TEXT_BRIGHT()),
                );
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(tr!("Tell OxMameUI where MAME and your ROMs are."))
                        .font(fonts::regular(14.0))
                        .color(RedesignTokens::TEXT_MUTED()),
                );
                ui.add_space(14.0);
                if accent_button(ui, tr!("Set up")).clicked() {
                    state.setup_open = true;
                }
                ui.add_space(8.0);
                if text_link(
                    ui,
                    tr!("See every game MAME knows"),
                    fonts::regular(13.0),
                    RedesignTokens::TEXT_SECONDARY(),
                )
                .clicked()
                {
                    state.browse(
                        &mut app.config.preferences,
                        RedesignCollection::AllGames,
                        None,
                    );
                    app.save_config();
                }
            }
        }
    });
}

/// One game across the whole width, lit in its own colour.
fn hero(
    ui: &mut egui::Ui,
    app: &mut MameApp,
    state: &mut RedesignState,
    action: &mut LibraryAction,
) {
    let Some(index) = state.home.featured else {
        return;
    };
    let Some(game) = app.games.get(index) else {
        return;
    };
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, HERO_HEIGHT), egui::Sense::hover());
    let hue = animated_hue(
        ui.ctx(),
        &state.artwork_loader,
        game,
        egui::Id::new("home_hue"),
    );
    RedesignTokens::glow(ui.painter(), rect, RedesignTokens::BG_ROOT(), hue);

    let texture = load_game_artwork(
        ui.ctx(),
        &mut state.artwork_loader,
        game,
        &[ArtworkType::Screenshot, ArtworkType::Title],
        &app.config,
    );
    let mut text_right = rect.right() - MARGIN;
    if width > 700.0 {
        let height = HERO_HEIGHT - 48.0;
        let ratio = texture.as_ref().map_or(4.0 / 3.0, |texture| {
            let size = texture.size_vec2();
            (size.x / size.y.max(1.0)).clamp(0.7, 1.45)
        });
        let picture = egui::Rect::from_min_size(
            egui::pos2(rect.right() - MARGIN - height * ratio, rect.top() + 28.0),
            egui::vec2(height * ratio, height),
        );
        match &texture {
            Some(texture) => {
                paint_picture(ui.painter(), picture, texture, Fit::Fill, 14, 1.0);
            }
            None => title_card(ui.painter(), picture, game),
        }
        text_right = picture.left() - 32.0;
    }

    let area = egui::Rect::from_min_max(
        egui::pos2(rect.left() + MARGIN, rect.top() + 28.0),
        egui::pos2(text_right, rect.bottom() - 20.0),
    );
    let mut ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(area)
            .layout(egui::Layout::top_down(egui::Align::LEFT)),
    );
    let ui = &mut ui;
    ui.spacing_mut().item_spacing = egui::vec2(10.0, 6.0);
    let played = app.config.game_stats.contains_key(&game.name);
    ui.add_space(26.0);
    ui.label(
        egui::RichText::new(if played {
            tr!("Pick up where you left off")
        } else {
            tr!("How about this one?")
        })
        .font(fonts::semibold(14.0))
        .color(RedesignTokens::TEXT_SECONDARY()),
    );
    ui.scope(|ui| {
        ui.set_max_height(100.0);
        let mut job = egui::text::LayoutJob::simple(
            super::library_grid::short_title(game).to_string(),
            fonts::bold(38.0),
            RedesignTokens::TEXT_BRIGHT(),
            area.width(),
        );
        job.wrap.max_rows = 2;
        ui.add(egui::Label::new(job).selectable(false));
    });
    let mut facts = maker_and_year(game);
    if !game.genre().is_empty() {
        facts = format!("{facts}, {}", game.genre().to_lowercase());
    }
    ui.label(
        egui::RichText::new(facts)
            .font(fonts::regular(15.0))
            .color(RedesignTokens::TEXT_SECONDARY()),
    );
    ui.add_space(12.0);
    ui.horizontal(|ui| {
        let play = egui::Button::new(
            egui::RichText::new(tr!("▶  Play"))
                .font(fonts::bold(17.0))
                .color(RedesignTokens::ACCENT_TEXT()),
        )
        .fill(RedesignTokens::ACCENT())
        .stroke(if state.home.focus.is_none() {
            egui::Stroke::new(2.0_f32, RedesignTokens::TEXT_BRIGHT())
        } else {
            egui::Stroke::NONE
        })
        .corner_radius(egui::CornerRadius::same(RedesignTokens::RADIUS_LG))
        .min_size(egui::vec2(132.0, 46.0));
        if ui.add(play).clicked() {
            action.play = Some(index);
        }
        ui.spacing_mut().interact_size.y = 46.0;
        if secondary_button(ui, tr!("Details")).clicked() {
            action.open_detail = Some(index);
        }
        if secondary_button(ui, tr!("🔀  Surprise me"))
            .on_hover_text(tr!("Another game from your collection"))
            .clicked()
            && !state.home.candidates.is_empty()
        {
            let pick = random_below(state.home.candidates.len());
            state.home.featured = Some(state.home.candidates[pick]);
            state.home.surprise = true;
        }
    });
}

fn game_row(
    ui: &mut egui::Ui,
    app: &mut MameApp,
    state: &mut RedesignState,
    action: &mut LibraryAction,
    number: usize,
    row: &HomeRow,
) {
    ui.add_space(18.0);
    ui.horizontal(|ui| {
        ui.add_space(MARGIN);
        ui.label(
            egui::RichText::new(&row.title)
                .font(fonts::bold(18.0))
                .color(RedesignTokens::TEXT_BRIGHT()),
        );
        ui.add_space(8.0);
        if text_link(
            ui,
            tr!("See all"),
            fonts::semibold(13.0),
            RedesignTokens::TEXT_MUTED(),
        )
        .clicked()
        {
            state.browse(
                &mut app.config.preferences,
                row.collection,
                row.genre.clone(),
            );
            app.save_config();
        }
    });
    ui.add_space(8.0);
    let (columns, width) = columns_for(ui.available_width() - 2.0 * MARGIN, TILE);
    state.home.columns = columns;
    let height = picture_height(width, TileArt::Screen) + CAPTION;
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), height),
        egui::Sense::hover(),
    );
    if state.home.scroll_to_focus && state.home.focus.is_some_and(|(row, _)| row == number) {
        state.home.scroll_to_focus = false;
        ui.scroll_to_rect(rect.expand2(egui::vec2(0.0, 50.0)), None);
    }
    // Rows below the window cost nothing, their pictures included.
    if !ui.is_rect_visible(rect) {
        return;
    }
    ui.push_id(number, |ui| {
        for (column, &index) in row.games.iter().take(columns).enumerate() {
            let min = egui::pos2(
                rect.left() + MARGIN + column as f32 * (width + GAP),
                rect.top(),
            );
            let entry = TableRow::Parent {
                index,
                clone_count: 0,
            };
            tile(
                ui,
                app,
                state,
                action,
                &entry,
                egui::Rect::from_min_size(min, egui::vec2(width, height)),
                TileArt::Screen,
                state.home.focus == Some((number, column)),
            );
        }
    });
}

/// Arrows move between the big game on top and the rows. Returns whether
/// something changed.
pub fn keys(ctx: &egui::Context, home: &mut HomeState, action: &mut LibraryAction) -> bool {
    use egui::Key;
    let key = ctx.input(|i| {
        if i.modifiers.any() {
            return None;
        }
        [
            Key::ArrowUp,
            Key::ArrowDown,
            Key::ArrowLeft,
            Key::ArrowRight,
            Key::Enter,
            Key::I,
        ]
        .into_iter()
        .find(|key| i.key_pressed(*key))
    });
    let shown = |home: &HomeState, row: usize| -> usize {
        home.rows
            .get(row)
            .map_or(0, |row| row.games.len().min(home.columns))
    };
    // A rebuilt page or a narrower window can leave the focus outside the rows.
    if let Some((row, column)) = home.focus {
        let columns = shown(home, row);
        if columns == 0 || column >= columns {
            home.focus = None;
        }
    }
    let Some(key) = key else {
        return false;
    };
    let target = match home.focus {
        Some((row, column)) => home
            .rows
            .get(row)
            .and_then(|row| row.games.get(column))
            .copied(),
        None => home.featured,
    };
    match (key, home.focus) {
        (Key::Enter, _) => action.play = target,
        (Key::I, _) => action.open_detail = target,
        (Key::ArrowDown, None) if shown(home, 0) > 0 => home.focus = Some((0, 0)),
        (Key::ArrowDown, Some((row, column))) if row + 1 < home.rows.len() => {
            let next = shown(home, row + 1);
            if next > 0 {
                home.focus = Some((row + 1, column.min(next - 1)));
            }
        }
        (Key::ArrowUp, Some((0, _))) => home.focus = None,
        (Key::ArrowUp, Some((row, column))) => {
            let previous = shown(home, row - 1);
            if previous > 0 {
                home.focus = Some((row - 1, column.min(previous - 1)));
            }
        }
        (Key::ArrowLeft, Some((row, column))) => {
            home.focus = Some((row, column.saturating_sub(1)));
        }
        (Key::ArrowRight, Some((row, column))) => {
            let last = shown(home, row).saturating_sub(1);
            home.focus = Some((row, (column + 1).min(last)));
        }
        _ => {}
    }
    home.scroll_to_focus = true;
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::game;

    fn catalog(len: usize) -> Vec<Game> {
        (0..len)
            .map(|index| game(&format!("g{index}"), "G", "M", "1990"))
            .collect()
    }

    fn all_indices(len: usize) -> Vec<usize> {
        (0..len).collect()
    }

    #[test]
    fn sampling_is_stable_per_seed_and_varies_across_seeds() {
        let games = catalog(200);
        let all = all_indices(games.len());

        let first = sample(&games, &all, 1, 10);
        assert_eq!(first.len(), 10);
        assert_eq!(sample(&games, &all, 1, 10), first);
        assert_ne!(sample(&games, &all, 2, 10), first);
    }

    #[test]
    fn sampling_rejects_indices_past_the_game_list() {
        let games = catalog(3);
        let picked = sample(&games, &[0, 1, 99, 2], 7, 4);
        assert_eq!(picked.len(), 3);
        assert!(picked.iter().all(|&index| index < games.len()));
    }

    #[test]
    fn stale_home_focus_is_dropped_instead_of_panicking() {
        let ctx = egui::Context::default();
        let mut action = LibraryAction::default();
        let mut home = HomeState {
            rows: vec![HomeRow {
                title: "Favorites".to_string(),
                collection: RedesignCollection::Favorites,
                genre: None,
                games: vec![0],
            }],
            columns: 2,
            focus: Some((4, 3)),
            ..Default::default()
        };
        let press_right = |home: &mut HomeState, action: &mut LibraryAction| {
            let _ = ctx.run(
                egui::RawInput {
                    events: vec![egui::Event::Key {
                        key: egui::Key::ArrowRight,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: egui::Modifiers::NONE,
                    }],
                    ..Default::default()
                },
                |ctx| {
                    keys(ctx, home, action);
                },
            );
        };

        press_right(&mut home, &mut action);
        assert_eq!(home.focus, None);

        home.columns = 0;
        home.focus = Some((0, 0));
        press_right(&mut home, &mut action);
        assert_eq!(home.focus, None);
    }

    #[test]
    fn suggestions_skip_unplayable_mature_and_clone_sets() {
        let good = game("sf2", "Street Fighter II", "Capcom", "1991");
        assert!(suggestible(&good));

        type Mutation = fn(&mut Game);
        let rejected: [(&str, Mutation); 6] = [
            ("missing ROM", |candidate| {
                candidate.status = RomStatus::Missing
            }),
            ("computer system", |candidate| {
                candidate.category = "Computer / Home System".into()
            }),
            ("mature title", |candidate| {
                candidate.category = "Tabletop / Mahjong * Mature *".into()
            }),
            ("preliminary driver", |candidate| {
                candidate.driver_status = "preliminary".into()
            }),
            ("clone", |candidate| candidate.is_clone = true),
            ("game without ROMs", |candidate| {
                candidate.requires_roms = false
            }),
        ];

        for (reason, change) in rejected {
            let mut candidate = good.clone();
            change(&mut candidate);
            assert!(!suggestible(&candidate), "should reject {reason}");
        }
    }
}
