//! The genre of each game, from a file that the user has.
//!
//! There are two kinds. In `catver.ini` a section called "Category" has lines
//! like `pacman=Maze / Collect`. In the `category.ini` of the MAME extras each
//! genre is a section, with the names of its games below.

use std::collections::HashMap;
use std::path::Path;

pub struct Categories {
    /// By the name of the game in small letters.
    genres: HashMap<String, String>,
}

/// What the lines of a section are.
enum Section<'a> {
    /// `game=genre`
    Assignments,
    /// Games of this genre, one on each line.
    Games(&'a str),
    /// Settings of other programs.
    Other,
}

impl<'a> Section<'a> {
    fn called(name: &'a str) -> Self {
        match name.to_ascii_lowercase().as_str() {
            "category" => Self::Assignments,
            "folder_settings" | "root_folder" => Self::Other,
            _ => Self::Games(name),
        }
    }
}

impl Categories {
    pub fn read(file: &Path) -> std::io::Result<Self> {
        // Some of these files have single letters in an old encoding.
        let bytes = std::fs::read(file)?;
        Ok(Self::parse(&String::from_utf8_lossy(&bytes)))
    }

    fn parse(text: &str) -> Self {
        let mut assigned = HashMap::new();
        let mut listed = HashMap::new();
        let mut section = Section::Other;
        // Windows editors mark the start of the file.
        for line in text.trim_start_matches('\u{feff}').lines().map(str::trim) {
            if line.is_empty() || line.starts_with([';', '#']) {
                continue;
            }
            let name = line
                .strip_prefix('[')
                .and_then(|rest| rest.strip_suffix(']'));
            if let Some(name) = name {
                section = Section::called(name.trim());
                continue;
            }
            match (&section, line.split_once('=')) {
                (Section::Assignments, Some((game, genre))) => {
                    let (game, genre) = (game.trim(), genre.trim());
                    if !game.is_empty() && !genre.is_empty() {
                        assigned.insert(game.to_lowercase(), genre.to_owned());
                    }
                }
                (Section::Games(genre), None) => {
                    listed
                        .entry(line.to_lowercase())
                        .or_insert_with(|| (*genre).to_owned());
                }
                _ => {}
            }
        }
        // What is said of a single game counts more.
        listed.extend(assigned);
        Self { genres: listed }
    }

    /// The genre of a game. Files often leave out clones, which are like their
    /// parent.
    pub fn genre_of(&self, game: &str, parent: Option<&str>) -> Option<&str> {
        [Some(game), parent]
            .into_iter()
            .flatten()
            .find_map(|name| self.genres.get(&name.to_lowercase()))
            .map(String::as_str)
    }

    /// How many games have a genre.
    pub fn len(&self) -> usize {
        self.genres.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn genres(text: &str) -> Vec<(String, String)> {
        let mut genres: Vec<_> = Categories::parse(text).genres.into_iter().collect();
        genres.sort();
        genres
    }

    fn pairs(expected: &[(&str, &str)]) -> Vec<(String, String)> {
        let owned = |(game, genre): &(&str, &str)| ((*game).to_owned(), (*genre).to_owned());
        expected.iter().map(owned).collect()
    }

    #[test]
    fn both_kinds_of_files_are_understood() {
        let catver = "\u{feff}[FOLDER_SETTINGS]\r\nRootFolderIcon mame\r\n\r\n[category]\r\n\
            ;; a comment = no game\r\ngalaga=Shooter / Gallery\r\n PacMan = Maze / Collect \r\n\
            =Nobody\r\nnothing=\r\nnot an assignment\r\n";
        let expected = [
            ("galaga", "Shooter / Gallery"),
            ("pacman", "Maze / Collect"),
        ];
        assert_eq!(genres(catver), pairs(&expected));

        let folders = "before any section\n[Root_Folder]\nSubFolderIcon folder\n\
            [Maze / Collect]\nPacMan\nicon=maze\n# a comment\n[Shooter / Gallery]\ngalaga\npacman\n";
        assert_eq!(genres(folders), pairs(&expected));
    }

    #[test]
    fn a_genre_given_to_one_game_counts_more_than_a_list() {
        let text = "[Maze]\npacman\nmspacman\n[Category]\npacman=Maze / Collect\n\
            [VerAdded]\npacman=0.37b\n";
        let expected = [("mspacman", "Maze"), ("pacman", "Maze / Collect")];
        assert_eq!(genres(text), pairs(&expected));
    }

    #[test]
    fn a_clone_without_a_genre_has_that_of_its_parent() {
        let categories = Categories::parse("[Category]\nsf2=Fighter\nsf2ce=Fighter / Versus\n");
        assert_eq!(
            categories.genre_of("SF2CE", Some("sf2")),
            Some("Fighter / Versus")
        );
        assert_eq!(categories.genre_of("sf2eb", Some("sf2")), Some("Fighter"));
        assert_eq!(categories.genre_of("sf2eb", None), None);
        assert_eq!(categories.len(), 2);
    }

    #[test]
    fn letters_in_an_old_encoding_do_no_harm() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("category.ini");
        assert!(Categories::read(&file).is_err());
        std::fs::write(&file, b"[Caf\xe9]\nbarista\n[Maze]\npacman\n").unwrap();
        let categories = Categories::read(&file).unwrap();
        assert_eq!(categories.genre_of("pacman", None), Some("Maze"));
        assert_eq!(categories.len(), 2);
    }

    #[test]
    #[ignore = "set OXMAMEUI_TEST_EXTRAS to a MAME EXTRAs folder"]
    fn the_file_of_the_extras_knows_most_games() {
        let extras = std::env::var_os("OXMAMEUI_TEST_EXTRAS").expect("set OXMAMEUI_TEST_EXTRAS");
        let file = Path::new(&extras).join("folders/category.ini");
        let categories = Categories::read(&file).unwrap();
        assert!(categories.len() > 40_000, "{}", categories.len());
        assert_eq!(categories.genre_of("sf2", None), Some("Fighter / Versus"));
    }
}
