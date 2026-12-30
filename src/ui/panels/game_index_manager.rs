//! Game indexing, filtering and searching.

use crate::models::*;
use rayon::prelude::*;
use std::collections::HashSet;
use std::time::Instant;

pub struct GameIndexManager {
    favorites: HashSet<String>,
    filtered_games: Vec<usize>,
    /// Set names that the search leaves out.
    left_out: HashSet<String>,
    has_categories: bool,
    dirty: bool,
    last_romless_exclusion: bool,
    pub last_filter_update: Instant,
}

impl GameIndexManager {
    pub fn new() -> Self {
        Self {
            favorites: HashSet::new(),
            filtered_games: Vec::new(),
            left_out: HashSet::new(),
            has_categories: true,
            dirty: true,
            last_romless_exclusion: true,
            last_filter_update: Instant::now(),
        }
    }

    /// Recompute the listed games unless nothing changed.
    pub fn update_filtered_games_cache(
        &mut self,
        games: &[Game],
        searches: &[GameSearch],
        filters: &FilterSettings,
    ) {
        if !self.dirty && self.last_romless_exclusion == filters.hide_romless_systems {
            return;
        }
        let favorites = &self.favorites;
        let query = GameQuery::parse(&filters.search_text, self.has_categories);
        self.left_out = query.left_out_indexed(games, searches);
        let left_out = &self.left_out;

        self.filtered_games = games
            .par_iter()
            .enumerate()
            .filter(|(index, game)| {
                Self::passes_filters(game, filters, favorites)
                    && query.wants_indexed(game, &search_at(games, searches, *index))
                    && !left_out.contains(&game.name)
            })
            .map(|(index, _)| index)
            .collect();

        self.dirty = false;
        self.last_romless_exclusion = filters.hide_romless_systems;
        self.last_filter_update = Instant::now();
    }

    fn passes_filters(game: &Game, filters: &FilterSettings, favorites: &HashSet<String>) -> bool {
        let availability = &filters.availability_filters;
        if availability.show_available || availability.show_unavailable {
            let available = matches!(game.status, RomStatus::Available);
            if !((availability.show_available && available)
                || (availability.show_unavailable && !available))
            {
                return false;
            }
        }

        let others = &filters.other_filters;
        if (others.show_favorites || others.show_chd_games)
            && !((others.show_favorites && favorites.contains(&game.name))
                || (others.show_chd_games && game.requires_chd))
        {
            return false;
        }

        filters.rom_requirement_matches(game.requires_roms)
            && filters.manufacturer_matches(&game.manufacturer)
            && filters.year_matches(&game.year)
    }

    /// Whether the search says to leave this game out.
    pub fn is_left_out(&self, game: &Game) -> bool {
        self.left_out.contains(&game.name)
    }

    /// Without categories a search for them is left aside.
    pub fn set_has_categories(&mut self, known: bool) {
        self.dirty |= self.has_categories != known;
        self.has_categories = known;
    }

    pub fn get_filtered_games(&self) -> &[usize] {
        &self.filtered_games
    }

    pub fn is_cache_dirty(&self) -> bool {
        self.dirty
    }

    pub fn mark_cache_dirty(&mut self) {
        self.dirty = true;
    }

    pub fn update_favorites(&mut self, favorites: &HashSet<String>) {
        self.favorites.clone_from(favorites);
        self.dirty = true;
    }

    pub fn reset(&mut self) {
        self.favorites.clear();
        self.filtered_games.clear();
        self.left_out.clear();
        self.dirty = true;
        self.last_filter_update = Instant::now();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(name: &str, title: &str, maker: &str, year: &str) -> Game {
        Game {
            name: name.into(),
            description: title.into(),
            manufacturer: maker.into(),
            year: year.into(),
            driver: "test".into(),
            driver_status: "good".into(),
            status: RomStatus::Available,
            parent: None,
            category: "Test".into(),
            is_clone: false,
            is_device: false,
            is_bios: false,
            controls: String::new(),
            players: 0,
            requires_roms: true,
            has_own_roms: true,
            rom_providers: Vec::new(),
            missing_providers: Vec::new(),
            requires_chd: false,
            chd_name: None,
            verification_status: None,
        }
    }

    fn library() -> Vec<Game> {
        let mut games = vec![
            game("pacman", "Pac-Man", "Namco", "1980"),
            game("ddonpach", "DoDonPachi", "Cave", "1997"),
            game("esprade", "ESP Ra.De.", "Cave", "1998"),
            game("pong", "Pong", "Atari", "1972"),
            game("area51", "Area 51", "Atari", "1995"),
        ];
        games[3].requires_roms = false;
        games[4].requires_chd = true;
        games[4].status = RomStatus::Missing;
        games
    }

    fn prepared(games: &[Game]) -> Vec<GameSearch> {
        games.iter().map(GameSearch::new).collect()
    }

    fn filters() -> FilterSettings {
        FilterSettings {
            hide_romless_systems: false,
            ..FilterSettings::default()
        }
    }

    fn searching(text: &str) -> FilterSettings {
        FilterSettings {
            search_text: text.into(),
            ..filters()
        }
    }

    fn listed(filters: &FilterSettings) -> Vec<usize> {
        let games = library();
        let mut manager = GameIndexManager::new();
        manager.update_favorites(&HashSet::from(["pacman".to_string()]));
        manager.update_filtered_games_cache(&games, &prepared(&games), filters);
        manager.get_filtered_games().to_vec()
    }

    #[test]
    fn every_word_may_match_any_field() {
        for (text, expected) in [
            ("PAC-man", vec![0]),
            ("cave", vec![1, 2]),
            ("cave 1997", vec![1]),
            ("  1997   cave ", vec![1]),
            ("ddonpach", vec![1]),
            ("cave 1980", vec![]),
            ("", vec![0, 1, 2, 3, 4]),
        ] {
            assert_eq!(listed(&searching(text)), expected, "{text:?}");
        }
    }

    #[test]
    fn a_search_stays_within_the_other_filters() {
        let mut wanted = searching("cave");
        wanted.year_from = "1998".into();
        wanted.year_to = "1998".into();
        assert_eq!(listed(&wanted), [2]);

        let mut wanted = searching("19");
        wanted.selected_manufacturers.insert("Atari".into());
        assert_eq!(listed(&wanted), [3, 4]);
        wanted.availability_filters.show_available = false;
        assert_eq!(listed(&wanted), [4]);
    }

    #[test]
    fn favorites_and_chd_games_cannot_bring_back_romless_systems() {
        let mut wanted = filters();
        wanted.other_filters.show_favorites = true;
        assert_eq!(listed(&wanted), [0]);
        wanted.other_filters.show_chd_games = true;
        assert_eq!(listed(&wanted), [0, 4]);

        let hidden = FilterSettings::default();
        assert_eq!(listed(&hidden), [0, 1, 2, 4]);
    }

    #[test]
    fn a_change_is_seen_once_marked_and_the_romless_switch_at_once() {
        let games = library();
        let mut manager = GameIndexManager::new();
        manager.update_favorites(&HashSet::new());
        manager.update_filtered_games_cache(&games, &prepared(&games), &filters());
        assert!(!manager.is_cache_dirty());

        manager.update_filtered_games_cache(&games, &prepared(&games), &searching("cave"));
        assert_eq!(manager.get_filtered_games().len(), 5);
        manager.mark_cache_dirty();
        manager.update_filtered_games_cache(&games, &prepared(&games), &searching("cave"));
        assert_eq!(manager.get_filtered_games(), [1, 2]);

        manager.mark_cache_dirty();
        manager.update_filtered_games_cache(&games, &prepared(&games), &searching("pong"));
        assert_eq!(manager.get_filtered_games(), [3]);
        let mut hidden = searching("pong");
        hidden.hide_romless_systems = true;
        manager.update_filtered_games_cache(&games, &prepared(&games), &hidden);
        assert!(manager.get_filtered_games().is_empty());
    }

    #[test]
    fn a_new_favorite_is_listed_after_the_update() {
        let games = library();
        let mut manager = GameIndexManager::new();
        manager.update_favorites(&HashSet::new());
        let mut wanted = filters();
        wanted.other_filters.show_favorites = true;
        manager.update_filtered_games_cache(&games, &prepared(&games), &wanted);
        assert!(manager.get_filtered_games().is_empty());
        manager.update_favorites(&HashSet::from(["esprade".to_string()]));
        manager.update_filtered_games_cache(&games, &prepared(&games), &wanted);
        assert_eq!(manager.get_filtered_games(), [2]);
    }
}
