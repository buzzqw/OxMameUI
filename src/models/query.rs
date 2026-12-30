//! What is typed to look for games: words, categories (`c:chess`), players
//! (`p:2`) and what to leave out (`-c:chess`, `-chesspro`).

use super::Game;
use rayon::prelude::*;
use std::borrow::Cow;
use std::collections::HashSet;

/// The texts of a game in lower case, worked out once so that searching and
/// sorting a large library does not create them again for every keystroke.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GameSearch {
    pub title: String,
    pub name: String,
    pub manufacturer: String,
    pub year: String,
    pub category: String,
    pub short_title: String,
    pub squashed_title: String,
    pub squashed_short: String,
}

impl GameSearch {
    pub fn new(game: &Game) -> Self {
        let title = game.description.to_lowercase();
        let short_title = title
            .split(" (")
            .next()
            .unwrap_or_default()
            .trim()
            .to_owned();
        let squashed_title = squash(&title);
        let squashed_short = squash(&short_title);
        Self {
            title,
            name: game.name.to_lowercase(),
            manufacturer: game.manufacturer.to_lowercase(),
            year: game.year.to_lowercase(),
            category: game.category.to_lowercase(),
            short_title,
            squashed_title,
            squashed_short,
        }
    }
}

/// Letters and digits alone, so that "pacman" finds "Pac-Man".
pub fn squash(text: &str) -> String {
    text.chars().filter(|c| c.is_alphanumeric()).collect()
}

/// The prepared texts for a game. When the index has not caught up, as in a
/// few tests that set the list directly, they are made here.
pub fn search_at<'a>(
    games: &[Game],
    searches: &'a [GameSearch],
    index: usize,
) -> Cow<'a, GameSearch> {
    match searches.get(index) {
        Some(search) => Cow::Borrowed(search),
        None => Cow::Owned(games.get(index).map(GameSearch::new).unwrap_or_default()),
    }
}

/// Everything is in lower case.
#[derive(Debug, Default, PartialEq)]
pub struct GameQuery {
    /// All of them have to be in the title, set name, maker or year.
    pub words: Vec<String>,
    /// Words with `*`: all of them have to fit the title or the set name.
    patterns: Vec<String>,
    /// One of them is enough.
    categories: Vec<String>,
    /// Whole names, or patterns with `*`.
    without: Vec<String>,
    without_categories: Vec<String>,
    /// For at least so many players, and for fewer than so many.
    players: Option<u32>,
    fewer_players: Option<u32>,
}

impl GameQuery {
    /// Without a file of categories nothing is known about them, so what is
    /// asked of them is left aside.
    pub fn parse(text: &str, has_categories: bool) -> Self {
        let mut query = Self::default();
        for part in split(&text.to_lowercase()) {
            let (leave_out, part) = match part.strip_prefix('-') {
                Some(rest) => (true, rest),
                None => (false, part.as_str()),
            };
            if let Some(count) = part.strip_prefix("p:") {
                // Nothing yet while the number is still being typed.
                if let Some(count) = count.trim().parse().ok().filter(|count| *count > 0) {
                    let limit = if leave_out {
                        &mut query.fewer_players
                    } else {
                        &mut query.players
                    };
                    *limit = Some(count);
                }
                continue;
            }
            let (list, part) = match part.strip_prefix("c:") {
                Some(_) if !has_categories => continue,
                Some(rest) if leave_out => (&mut query.without_categories, rest),
                Some(rest) => (&mut query.categories, rest),
                None if leave_out => (&mut query.without, part),
                None if part.contains('*') => (&mut query.patterns, part),
                None => (&mut query.words, part),
            };
            let part = part.trim();
            // One that is still being typed says nothing yet.
            if !part.trim_matches('*').is_empty() {
                list.push(part.to_owned());
            }
        }
        for category in (query.categories.iter_mut()).chain(&mut query.without_categories) {
            *category = category.trim_matches('*').to_owned();
        }
        query
    }

    /// Whether the text asks something about categories.
    pub fn names_categories(text: &str) -> bool {
        let query = Self::parse(text, true);
        !(query.categories.is_empty() && query.without_categories.is_empty())
    }

    /// Whether the game is what was asked for, apart from what to leave out.
    #[cfg(test)]
    pub fn wants(&self, game: &Game) -> bool {
        self.wants_indexed(game, &GameSearch::new(game))
    }

    /// The same without what to leave out, with the texts already in lower case.
    pub fn wants_indexed(&self, game: &Game, search: &GameSearch) -> bool {
        if !self.wants_kind_indexed(game, search) {
            return false;
        }
        if self.words.is_empty() {
            return true;
        }
        let fields = [
            search.title.as_str(),
            search.name.as_str(),
            search.manufacturer.as_str(),
            search.year.as_str(),
        ];
        (self.words.iter()).all(|word| fields.iter().any(|field| field.contains(word)))
    }

    /// The same without the plain words.
    pub fn wants_kind_indexed(&self, game: &Game, search: &GameSearch) -> bool {
        (self.categories.is_empty()
            || self
                .categories
                .iter()
                .any(|category| search.category.contains(category)))
            && (self.patterns.iter()).all(|pattern| is_named_indexed(pattern, search))
            && self.players.is_none_or(|count| game.players >= count)
            && (self.fewer_players).is_none_or(|count| (1..count).contains(&game.players))
    }

    /// The set names of the games to leave out. The versions of a game that is
    /// named go with it.
    #[cfg(test)]
    pub fn left_out(&self, games: &[Game]) -> HashSet<String> {
        let searches: Vec<GameSearch> = games.iter().map(GameSearch::new).collect();
        self.left_out_indexed(games, &searches)
    }

    /// The same with the prepared texts.
    pub fn left_out_indexed(&self, games: &[Game], searches: &[GameSearch]) -> HashSet<String> {
        if self.without.is_empty() && self.without_categories.is_empty() {
            return HashSet::new();
        }
        let (patterns, names): (Vec<_>, Vec<_>) =
            (self.without.iter()).partition(|name| name.contains('*'));
        let named: HashSet<&str> = games
            .par_iter()
            .enumerate()
            .filter(|(index, _)| {
                let search = search_at(games, searches, *index);
                names.iter().any(|name| is_named_indexed(name, &search))
            })
            .map(|(_, game)| game.name.as_str())
            .collect();
        games
            .par_iter()
            .enumerate()
            .filter(|(index, game)| {
                let search = search_at(games, searches, *index);
                named.contains(game.name.as_str())
                    || (game.parent.as_deref()).is_some_and(|parent| named.contains(parent))
                    || patterns
                        .iter()
                        .any(|pattern| is_named_indexed(pattern, &search))
                    || (!self.without_categories.is_empty()
                        && self
                            .without_categories
                            .iter()
                            .any(|category| search.category.contains(category)))
            })
            .map(|(_, game)| game.name.clone())
            .collect()
    }
}

/// Cut at spaces, except between quotes.
fn split(text: &str) -> Vec<String> {
    let mut parts = vec![String::new()];
    let mut quoted = false;
    for letter in text.chars() {
        match letter {
            '"' => quoted = !quoted,
            _ if letter.is_whitespace() && !quoted => parts.push(String::new()),
            _ => parts.last_mut().expect("never empty").push(letter),
        }
    }
    parts.retain(|part| !part.is_empty());
    parts
}

/// Whether this is the set name or the title, with or without what stands in
/// brackets after it.
fn is_named_indexed(pattern: &str, search: &GameSearch) -> bool {
    [
        search.name.as_str(),
        search.title.as_str(),
        search.short_title.as_str(),
    ]
    .iter()
    .any(|name| fits(pattern, name))
}

/// `*` stands for any letters, also none.
fn fits(pattern: &str, text: &str) -> bool {
    let Some((start, rest)) = pattern.split_once('*') else {
        return pattern == text;
    };
    let Some(mut text) = text.strip_prefix(start) else {
        return false;
    };
    let mut middle: Vec<&str> = rest.split('*').collect();
    let end = middle.pop().unwrap_or_default();
    for part in middle {
        let Some(at) = text.find(part) else {
            return false;
        };
        text = &text[at + part.len()..];
    }
    text.ends_with(end)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(name: &str, title: &str, category: &str, parent: Option<&str>) -> Game {
        Game {
            name: name.into(),
            description: title.into(),
            manufacturer: "Capcom".into(),
            year: "1992".into(),
            category: category.into(),
            players: if name == "sf2" { 2 } else { 1 },
            parent: parent.map(Into::into),
            is_clone: parent.is_some(),
            ..Game::default()
        }
    }

    fn games() -> Vec<Game> {
        vec![
            game(
                "chesspro",
                "Chess Pro (World)",
                "Board Game / Chess Machine",
                None,
            ),
            game(
                "chessproj",
                "Shogi Pro (Japan)",
                "Board Game / Chess Machine",
                Some("chesspro"),
            ),
            game(
                "chesspro2",
                "Chess Pro 2",
                "Board Game / Chess Machine",
                None,
            ),
            game("sf2", "Street Fighter II", "Fighter / Versus", None),
            game(
                "1942",
                "1942 (Revision B)",
                "Shooter / Flying Vertical",
                None,
            ),
        ]
    }

    fn found(text: &str) -> Vec<String> {
        listed(text, true)
    }

    fn listed(text: &str, has_categories: bool) -> Vec<String> {
        let (games, query) = (games(), GameQuery::parse(text, has_categories));
        let left_out = query.left_out(&games);
        (games.iter())
            .filter(|game| query.wants(game) && !left_out.contains(&game.name))
            .map(|game| game.name.clone())
            .collect()
    }

    #[test]
    fn plain_words_must_all_be_found() {
        assert_eq!(found("capcom 1992 FIGHTER"), ["sf2"]);
        assert_eq!(found("\"pro 2\""), ["chesspro2"]);
        assert_eq!(found("").len(), 5);
    }

    #[test]
    fn categories_are_chosen_or_left_out() {
        assert_eq!(found("c:chess").len(), 3);
        assert_eq!(found("c:fighter c:shooter"), ["sf2", "1942"]);
        assert_eq!(found("-c:chess"), ["sf2", "1942"]);
        assert_eq!(found("-c:\"board game\" -C:Shooter"), ["sf2"]);
        assert_eq!(found("c:chess -chesspro"), ["chesspro2"]);
    }

    #[test]
    fn players_are_at_least_or_fewer_than_a_number() {
        assert_eq!(found("p:2"), ["sf2"]);
        assert_eq!(found("p:1").len(), 5);
        assert_eq!(found("c:shooter -p:2"), ["1942"]);
        assert_eq!(found("p:2 -p:3"), ["sf2"]);
        assert!(found("p:3").is_empty());
        // Nothing is said of a game whose players are not known.
        let query = GameQuery::parse("-p:2", true);
        assert!(!query.wants(&Game::default()));
    }

    #[test]
    fn a_name_leaves_out_that_game_and_its_versions_only() {
        assert_eq!(found("-chesspro"), ["chesspro2", "sf2", "1942"]);
        assert_eq!(found("-\"chess pro\""), ["chesspro2", "sf2", "1942"]);
        assert_eq!(found("-chessproj").len(), 4);
        assert_eq!(found("-chess").len(), 5);
    }

    #[test]
    fn a_star_stands_for_any_letters() {
        assert_eq!(found("-*chess*"), ["sf2", "1942"]);
        assert_eq!(found("-chess*"), ["sf2", "1942"]);
        assert_eq!(found("street*ii"), ["sf2"]);
        assert!(fits("a*b*c", "a-b-b-c") && !fits("a*b*c", "a-c-b") && !fits("ab*ba", "aba"));
    }

    #[test]
    fn what_is_not_finished_changes_nothing() {
        for text in [
            "p:", "-p:", "p:x", "p:0", "-", "c:", "-c:", "*", "-*", "-\"", "c:\"",
        ] {
            assert_eq!(found(text).len(), 5, "{text}");
        }
    }

    #[test]
    fn categories_count_only_when_they_are_known() {
        assert_eq!(listed("c:chess", false).len(), 5);
        assert_eq!(listed("-c:chess fighter", false), ["sf2"]);
        assert!(GameQuery::names_categories("pac -c:chess"));
        assert!(!GameQuery::names_categories("pac -chess"));
    }
}
