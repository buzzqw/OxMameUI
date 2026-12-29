//! Game metadata and the status labels derived from it.

use super::tables::settings;
use serde::{Deserialize, Serialize};

/// Genres that identify hardware which is not a playable game.
const NON_GAME_GENRES: &[&str] = &[
    "System",
    "Computer",
    "Computer Graphic Workstation",
    "Game Console",
    "Musical Instrument",
    "Musical Instrument Accessory",
    "Utilities",
    "Calculator",
    "Telephone",
    "Music Player",
    "Player",
    "Printer",
    "Tablet",
    "Watch",
    "Medical Equipment",
    "Non Arcade",
    "Digital Camera",
    "Digital Simulator",
    "Robot",
    "Road Indicator",
    "Radio",
];

/// What a scan stores for a machine that no category file knows.
pub const UNCATEGORISED: &str = "Misc.";

/// catver.ini also files under "Misc." what fits nowhere else: mostly devices
/// and instruments, but these kinds are games.
const MISC_GAMES: &[&str] = &[
    "Catch",
    "Coin Pusher",
    "Dartboard",
    "Dog Sitter",
    "Electronic Board Game",
    "Electronic Game",
    "Fishing",
    GAMBLING_BOARD,
    "Hot-air Balloon",
    "Jump and Bounce",
    "Mini-Games",
    "Multiplay",
    "Order",
    "Pachinko",
    "Response Time",
    "Shoot",
    "Similar Bowling Game",
    "Spank",
    "Stress Meter",
    "Unknown",
    "Unknown Arcade Game",
    "Versus",
];

const GAMBLING_BOARD: &str = "Gambling Board";

/// Category prefixes that denote non-game hardware inside broader genres.
const NON_GAME_PREFIXES: &[&str] = &[
    "Electromechanical / Change Money",
    "Electromechanical / Utilities",
    "Handheld / Barcode Scanner",
    "Handheld / Child Computer",
    "Handheld / E-Book Reading",
    "Handheld / Educational Computer",
    "Handheld / Electronic World Map",
    "Handheld / Home Videogame Console",
    "Handheld / Music Programmer",
    "Handheld / Pocket Device",
    "Handheld / Smartwatch",
];

/// Another set that holds ROMs a set needs: its parent, a BIOS or a device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RomProvider {
    pub set: String,
    /// CRC32 of the needed ROMs, to find them in a file of another name.
    pub crcs: Vec<u32>,
}

settings! {
    /// A set that MAME knows, with what was found out about its files.
    Game {
        /// MAME's short name, which is also that of the file.
        name: String = String::new(),
        description: String = String::new(),
        manufacturer: String = String::new(),
        year: String = String::new(),
        /// The genre, as `catver.ini` has it.
        category: String = String::new(),
        controls: String = String::new(),
        /// How many can play, or 0 if MAME does not say.
        players: u32 = 0,
        /// The source file of MAME it is in, and how well it works there.
        driver: String = String::new(),
        driver_status: String = String::new(),

        parent: Option<String> = None,
        is_clone: bool = false,
        is_device: bool = false,
        is_bios: bool = false,

        /// Whether it needs files at all, its own or those of other sets.
        requires_roms: bool = true,
        /// Not if other sets have every ROM of it, so that it works without a
        /// file of its own.
        has_own_roms: bool = true,
        requires_chd: bool = false,
        chd_name: Option<String> = None,

        status: RomStatus = RomStatus::Unknown,
        verification_status: Option<VerificationStatus> = None,
        =>
        rom_providers: Vec<RomProvider>;
        missing_providers: Vec<String>;
    }
}

/// What the last scan found of the files of a game.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum RomStatus {
    #[default]
    Unknown,
    Available,
    Incorrect,
    Missing,
    ChdRequired,
    ChdMissing,
    /// The files are there, but MAME does not run the game well.
    Preliminary,
    NotWorking,
}

/// What MAME said when it checked the files of a game.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum VerificationStatus {
    #[default]
    NotVerified,
    Verified,
    Warning,
    Failed,
    NotFound,
}

impl Game {
    /// First component of the catver.ini category, such as "Fighter".
    pub fn genre(&self) -> &str {
        main_genre(&self.category)
    }

    /// Second component of the category, without the mature mark.
    fn subgenre(&self) -> Option<&str> {
        let (_, rest) = self.category.split_once('/')?;
        let end = rest.find(['/', '*']).unwrap_or(rest.len());
        Some(rest[..end].trim())
    }

    /// Whether the player aims a gun. MAME tells only some of these games to
    /// have a light gun: the gun of others is an analog stick for it.
    pub fn is_gun_game(&self) -> bool {
        self.category.to_lowercase().split(['/', '*']).any(|part| {
            let part = part.trim();
            part == "gun" || part.contains("light gun") || part.contains("lightgun")
        })
    }

    /// False for the parts MAME lists beside the machines: chips, boards and
    /// BIOS sets, which cannot be played.
    pub fn is_machine(&self) -> bool {
        !self.is_device && !self.is_bios
    }

    /// True for playable games; machines whose category has no genre yet are
    /// retained so metadata does not disappear before catver.ini is available.
    pub fn is_game(&self) -> bool {
        if !self.is_machine() {
            return false;
        }
        let genre = self.genre();
        if genre == UNCATEGORISED {
            return self
                .subgenre()
                .is_none_or(|subgenre| MISC_GAMES.contains(&subgenre));
        }
        !NON_GAME_GENRES.contains(&genre)
            && !NON_GAME_PREFIXES
                .iter()
                .any(|prefix| self.category.starts_with(prefix))
    }

    /// Slot, casino and betting machines, which can be hidden separately.
    pub fn is_gambling(&self) -> bool {
        matches!(self.genre(), "Slot Machine" | "Gambling" | "Casino")
            || self.category.starts_with("Electromechanical / Reels")
            || self.subgenre() == Some(GAMBLING_BOARD)
    }

    /// Pocket games with a fixed picture or lamps, such as Game & Watch and
    /// those of Tiger. Consoles with cartridges are not among them.
    pub fn is_pocket_game(&self) -> bool {
        matches!(
            (self.genre(), self.subgenre()),
            (
                "Handheld",
                Some("Electronic Game" | "Electronic LCD Game" | "Pocket Electronic Game")
            ) | ("Watch", Some("LCD Game"))
        )
    }

    /// catver.ini flags adult content inside the category name.
    pub fn is_mature(&self) -> bool {
        self.category.contains("* Mature *")
    }

    /// Record the most recent verification result.
    pub fn update_verification_status(&mut self, status: VerificationStatus) {
        self.verification_status = Some(status);
    }
}

/// Of the games `wanted` lets through, one for each: the main set or, when it is
/// not among them, the version that suits most players.
pub fn one_of_each(games: &[Game], wanted: impl Fn(&Game) -> bool) -> Vec<usize> {
    let mut chosen: std::collections::HashMap<&str, usize> = Default::default();
    for (index, game) in games.iter().enumerate().filter(|(_, game)| wanted(game)) {
        let family = game.parent.as_deref().filter(|_| game.is_clone);
        let best = chosen.entry(family.unwrap_or(&game.name)).or_insert(index);
        if suits_less(game) < suits_less(&games[*best]) {
            *best = index;
        }
    }
    let mut chosen: Vec<usize> = chosen.into_values().collect();
    chosen.sort_unstable();
    chosen
}

/// Orders the versions of a game: the main set, then official ones before
/// copies, those in English before others and newer ones before older ones,
/// whose names MAME makes longer.
fn suits_less(game: &Game) -> (bool, bool, u8, usize, &str) {
    let maker = game.manufacturer.to_lowercase();
    let title = game.description.to_lowercase();
    let is_copy = ["bootleg", "hack"]
        .iter()
        .any(|word| maker.contains(word) || title.contains(word));
    let details = title.split_once('(').map_or("", |(_, details)| details);
    let names = |places: &[&str]| {
        (details.split(|letter: char| !letter.is_alphanumeric())).any(|word| places.contains(&word))
    };
    let region = if names(&["world", "usa", "us", "euro", "europe", "export"]) {
        0
    } else if names(&["japan", "korea", "china", "taiwan"]) {
        2
    } else {
        1
    };
    (game.is_clone, is_copy, region, game.name.len(), &game.name)
}

fn main_genre(category: &str) -> &str {
    let trimmed = category.trim();
    let without_ttl = trimmed.strip_prefix("TTL * ").unwrap_or(trimmed);
    let end = without_ttl.find(['/', '*']).unwrap_or(without_ttl.len());
    without_ttl[..end].trim()
}

impl VerificationStatus {
    pub fn description(&self) -> &'static str {
        match self {
            Self::Verified => crate::tr!("Verified"),
            Self::Failed => crate::tr!("Failed"),
            Self::Warning => crate::tr!("Warning"),
            Self::NotFound => crate::tr!("Not Found"),
            Self::NotVerified => crate::tr!("Not Verified"),
        }
    }
}

#[cfg(test)]
mod genre_tests {
    use super::{Game, RomStatus, main_genre, one_of_each};

    fn categorised(category: &str) -> Game {
        Game {
            category: category.to_owned(),
            ..Game::default()
        }
    }

    #[test]
    fn one_version_stands_for_a_main_set_that_is_not_there() {
        let game = |name: &str, title: &str, parent: Option<&str>, status| Game {
            name: name.to_owned(),
            description: title.to_owned(),
            parent: parent.map(str::to_owned),
            is_clone: parent.is_some(),
            status,
            ..Game::default()
        };
        let (ready, no_disk) = (RomStatus::Available, RomStatus::ChdMissing);
        let third = Some("sfiii3");
        let mut games = [
            game("sf2j", "Street Fighter II (Japan)", Some("sf2"), ready),
            game("sf2", "Street Fighter II (World)", None, ready),
            game("sfiii3", "3rd Strike (Euro)", None, no_disk),
            game("sfiii3nar1", "3rd Strike (Asia 990512)", third, ready),
            game("sfiii3na", "3rd Strike (Asia 990608)", third, ready),
            game("sfiii3n", "3rd Strike (Japan 990608)", third, ready),
            game("sfiii3u", "3rd Strike (USA 990608)", third, no_disk),
        ];
        let listed = |games: &[Game]| one_of_each(games, |game| game.status == ready);
        assert_eq!(listed(&games), [1, 4]);
        games[6].status = ready;
        assert_eq!(listed(&games), [1, 6]);
        games[6].manufacturer = "bootleg".to_owned();
        assert_eq!(listed(&games), [1, 4]);
    }

    #[test]
    fn a_game_saved_without_details_needs_roms() {
        let game: Game = serde_json::from_str(r#"{"name": "pacman"}"#).unwrap();
        assert!(game.requires_roms && game.has_own_roms);
        assert_eq!(game.verification_status, None);
    }

    #[test]
    fn classification_keeps_games_and_filters_non_game_hardware() {
        for playable in [
            "Fighter / Versus",
            "Tabletop / Mahjong",
            "",
            "Slot Machine / Reels",
            "Electromechanical / Pinball",
            "Gambling / Cards",
            "Handheld / Electronic Game",
            "Board Game / Chess Machine",
            // Not in any category file.
            "Misc.",
            "Misc. / Coin Pusher",
            "Misc. / Spank * Mature *",
        ] {
            assert!(categorised(playable).is_game(), "{playable}");
        }
        for hardware in [
            "System / Device",
            "Computer / Home System",
            "Game Console / Home Videogame",
            "Handheld / Home Videogame Console",
            "Misc. / Print Club",
            "Misc. / EPROM Programmer",
        ] {
            assert!(!categorised(hardware).is_game(), "{hardware}");
        }
    }

    #[test]
    fn gambling_and_mature_flags_follow_category_markers() {
        assert!(categorised("Slot Machine / Reels").is_gambling());
        assert!(categorised("Electromechanical / Reels").is_gambling());
        assert!(categorised("Misc. / Gambling Board").is_gambling());
        assert!(categorised("MultiGame / Gambling Board").is_gambling());
        assert!(!categorised("Electromechanical / Pinball").is_gambling());
        assert!(categorised("Tabletop / Mahjong * Mature *").is_mature());
    }

    #[test]
    fn pocket_games_are_not_consoles() {
        for category in ["Handheld / Electronic Game", "Watch / LCD Game"] {
            assert!(categorised(category).is_pocket_game(), "{category}");
        }
        for category in [
            "Handheld / Home Videogame Console",
            "Handheld / Plug n' Play TV Game",
            "Misc. / Electronic Game",
        ] {
            assert!(!categorised(category).is_pocket_game(), "{category}");
        }
    }

    #[test]
    fn gun_games_are_told_by_their_category() {
        for category in [
            "Shooter / Gun",
            "TTL * Shooter / Gun",
            "Shooter / Light Gun",
        ] {
            assert!(categorised(category).is_gun_game(), "{category}");
        }
        assert!(!categorised("Shooter / Flying Vertical").is_gun_game());
        assert!(!categorised("Shooter / Gunboat").is_gun_game());
    }

    #[test]
    fn genre_extraction_strips_ttl_and_detail_suffixes() {
        for (category, expected) in [
            ("Fighter / Versus", "Fighter"),
            ("TTL * Ball & Paddle / Pong", "Ball & Paddle"),
            ("Slot Machine", "Slot Machine"),
            ("Quiz / Japanese * Mature *", "Quiz"),
            ("Puzzle * Mature *", "Puzzle"),
            ("", ""),
        ] {
            assert_eq!(main_genre(category), expected, "{category}");
        }
    }
}
