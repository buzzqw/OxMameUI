//! Looks which games have their files in the ROM folders.

use crate::models::{Game, RomStatus};
use std::collections::HashSet;
use std::fs::File;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

/// A CHD lies in a folder with the name of its game, and some collections have
/// a folder for each kind of game above.
const DEEPEST: usize = 3;

/// The files that were found, by their name in small letters without ending.
#[derive(Default)]
struct Found {
    archives: std::collections::HashMap<String, PathBuf>,
    disks: HashSet<String>,
    /// Folders can hold the ROMs of a set without an archive.
    folders: HashSet<String>,
}

impl Found {
    /// Go through `folders`. `seen` is told how many files there were so far.
    fn in_folders(folders: &[PathBuf], mut seen: impl FnMut(usize)) -> Self {
        let mut found = Self::default();
        let mut files = 0;
        for folder in folders {
            let inside = WalkDir::new(folder)
                .min_depth(1)
                .max_depth(DEEPEST)
                .follow_links(true);
            for entry in inside.into_iter().flatten() {
                if entry.file_type().is_file() {
                    files += 1;
                    seen(files);
                    found.add_file(entry.into_path());
                } else if let Some(name) = entry.file_name().to_str() {
                    found.folders.insert(name.to_lowercase());
                }
            }
        }
        found
    }

    fn add_file(&mut self, path: PathBuf) {
        let part = |part: Option<&std::ffi::OsStr>| Some(part?.to_str()?.to_lowercase());
        let (Some(name), Some(kind)) = (part(path.file_stem()), part(path.extension())) else {
            return;
        };
        match kind.as_str() {
            "zip" | "7z" => {
                // The folders with ROMs come before those with CHDs.
                self.archives.entry(name).or_insert(path);
            }
            "chd" => {
                self.disks.insert(name);
            }
            _ => {}
        }
    }

    fn has_set(&self, set: &str) -> bool {
        let set = set.to_lowercase();
        self.archives.contains_key(&set) || self.folders.contains(&set)
    }

    /// The other sets that `game` needs and that are not there. Some
    /// collections put their ROMs in the archive of the game or of its parent,
    /// which MAME accepts.
    fn missing_sets(&self, game: &Game) -> Vec<String> {
        let (there, mut missing): (Vec<_>, Vec<_>) =
            (game.rom_providers.iter()).partition(|provider| self.has_set(&provider.set));
        if missing.is_empty() {
            return Vec::new();
        }
        let mut held = HashSet::new();
        for set in std::iter::once(&game.name).chain(there.iter().map(|provider| &provider.set)) {
            if let Some(archive) = self.archives.get(&set.to_lowercase()) {
                // If it cannot be looked into, such as a 7z, the game is given
                // the benefit of the doubt.
                let Some(crcs) = zip_crcs(archive) else {
                    return Vec::new();
                };
                held.extend(crcs);
            }
        }
        let is_held = |crcs: &[u32]| !crcs.is_empty() && crcs.iter().all(|crc| held.contains(crc));
        missing.retain(|provider| !is_held(&provider.crcs));
        missing
            .iter()
            .map(|provider| provider.set.clone())
            .collect()
    }

    /// Note in `game` what is there of it.
    fn judge(&self, game: &mut Game) {
        // Without ROMs of its own it needs no archive, only the other sets.
        let is_there = self.archives.contains_key(&game.name.to_lowercase())
            || (game.requires_roms && !game.has_own_roms);
        game.missing_providers = if is_there {
            self.missing_sets(game)
        } else {
            Vec::new()
        };
        game.status = match &game.chd_name {
            _ if !is_there || !game.missing_providers.is_empty() => RomStatus::Missing,
            _ if !game.requires_chd => RomStatus::Available,
            Some(disk) if self.disks.contains(&disk.to_lowercase()) => RomStatus::Available,
            Some(_) => RomStatus::ChdMissing,
            None => RomStatus::ChdRequired,
        };
    }
}

/// CRC32 of the files in a zip, if it is one.
fn zip_crcs(path: &Path) -> Option<Vec<u32>> {
    let mut archive = zip::ZipArchive::new(File::open(path).ok()?).ok()?;
    let count = archive.len();
    (0..count)
        .map(|index| Some(archive.by_index_raw(index).ok()?.crc32()))
        .collect()
}

/// Note in each game what the folders have of it, and sort them by title.
/// `report` is told how far this is, and of how much.
pub fn look_for_files(
    mut games: Vec<Game>,
    folders: &[PathBuf],
    mut report: impl FnMut(usize, usize),
) -> Vec<Game> {
    // Nobody knows how many files there are; about one for each game is usual.
    let all = games.len();
    let found = Found::in_folders(folders, |files| {
        if files.is_multiple_of(100) {
            report(files.min(all), all);
        }
    });
    for (index, game) in games.iter_mut().enumerate() {
        found.judge(game);
        if index.is_multiple_of(1000) {
            report(index, all);
        }
    }
    report(all, all);
    games.sort_by(|a, b| (&a.description, &a.name).cmp(&(&b.description, &b.name)));
    games
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::RomProvider;

    fn game(name: &str) -> Game {
        Game {
            name: name.to_owned(),
            description: name.to_owned(),
            ..Game::default()
        }
    }

    fn with_disk(name: &str, disk: Option<&str>) -> Game {
        Game {
            requires_chd: true,
            chd_name: disk.map(str::to_owned),
            ..game(name)
        }
    }

    /// Any bytes have a CRC, so the name of a set serves as its only ROM.
    fn crc(rom: &str) -> u32 {
        let mut crc = !0;
        for byte in rom.bytes() {
            crc ^= u32::from(byte);
            for _ in 0..8 {
                crc = (crc >> 1) ^ (0xedb8_8320 & (crc & 1).wrapping_neg());
            }
        }
        !crc
    }

    fn sharing(name: &str, has_own_roms: bool, sets: &[&str]) -> Game {
        let provider = |set: &&str| RomProvider {
            set: (*set).to_owned(),
            crcs: vec![crc(set)],
        };
        Game {
            has_own_roms,
            rom_providers: sets.iter().map(provider).collect(),
            ..game(name)
        }
    }

    fn write_zip(folder: &Path, name: &str, roms: &[&str]) {
        use std::io::Write;
        let file = File::create(folder.join(name)).unwrap();
        let mut archive = zip::ZipWriter::new(file);
        for rom in roms {
            let options = zip::write::SimpleFileOptions::default();
            archive.start_file(*rom, options).unwrap();
            archive.write_all(rom.as_bytes()).unwrap();
        }
        archive.finish().unwrap();
    }

    fn look(folder: &Path, games: Vec<Game>) -> Vec<Game> {
        look_for_files(games, &["/nowhere".into(), folder.to_owned()], |_, _| {})
    }

    #[test]
    fn a_game_needs_its_archive_and_its_disk() {
        let folder = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(folder.path().join("discs/area51")).unwrap();
        for file in [
            "PacMan.ZIP",
            "galaga.7z",
            "area51.zip",
            "kinst.zip",
            "sfiii.zip",
        ] {
            std::fs::write(folder.path().join(file), "").unwrap();
        }
        for file in [
            "discs/area51/Area51.chd",
            "alone.chd",
            "readme.txt",
            "dkong",
        ] {
            std::fs::write(folder.path().join(file), "").unwrap();
        }
        for (game, status) in [
            (game("pacman"), RomStatus::Available),
            (game("galaga"), RomStatus::Available),
            (game("dkong"), RomStatus::Missing),
            (game("readme"), RomStatus::Missing),
            (with_disk("area51", Some("area51")), RomStatus::Available),
            (with_disk("kinst", Some("kinst")), RomStatus::ChdMissing),
            (with_disk("sfiii", None), RomStatus::ChdRequired),
            (with_disk("alone", Some("alone")), RomStatus::Missing),
        ] {
            let name = game.name.clone();
            assert_eq!(look(folder.path(), vec![game])[0].status, status, "{name}");
        }
    }

    #[test]
    fn roms_of_other_sets_must_be_somewhere() {
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path();
        std::fs::create_dir(folder.join("board")).unwrap();
        std::fs::write(folder.join("packed.7z"), "").unwrap();
        for (archive, roms) in [
            ("parent.zip", vec!["parent", "in parent"]),
            ("chip.zip", vec!["chip"]),
            ("plain.zip", vec!["own"]),
            ("whole.zip", vec!["own", "lost"]),
        ] {
            write_zip(folder, archive, &roms);
        }
        for (name, has_own, sets, missing) in [
            ("plain", true, vec!["parent", "chip", "board"], vec![]),
            ("plain", true, vec!["chip", "lost"], vec!["lost"]),
            ("plain", true, vec!["parent", "in parent"], vec![]),
            ("whole", true, vec!["lost"], vec![]),
            ("packed", true, vec!["lost"], vec![]),
            ("shared", false, vec!["parent", "chip"], vec![]),
            ("shared", false, vec!["parent", "lost"], vec!["lost"]),
        ] {
            let game = look(folder, vec![sharing(name, has_own, &sets)]).remove(0);
            assert_eq!(game.missing_providers, missing, "{name} {sets:?}");
            let is_there = game.status == RomStatus::Available;
            assert_eq!(is_there, missing.is_empty(), "{name} {sets:?}");
        }
        // Of a game that is not there at all, nothing else is said.
        let absent = look(folder, vec![sharing("absent", true, &["lost"])]).remove(0);
        assert_eq!(absent.status, RomStatus::Missing);
        assert!(absent.missing_providers.is_empty());
        // Nothing is known of the ROMs of this set, so they may be missing.
        let mut unknown = sharing("whole", true, &["lost"]);
        unknown.rom_providers[0].crcs.clear();
        assert_eq!(look(folder, vec![unknown])[0].missing_providers, ["lost"]);
    }

    #[test]
    fn games_are_sorted_and_progress_ends_at_all() {
        let folder = tempfile::tempdir().unwrap();
        for file in 0..250 {
            std::fs::write(folder.path().join(format!("{file}.zip")), "").unwrap();
        }
        let mut games: Vec<Game> = (0..120).rev().map(|name| game(&name.to_string())).collect();
        for game in &mut games {
            game.description = "Same".to_owned();
        }
        games[0].description = "First".to_owned();
        let mut reports = Vec::new();
        let folders = [folder.path().to_owned()];
        let games = look_for_files(games, &folders, |done, of| reports.push((done, of)));
        assert_eq!(games[0].name, "119");
        assert!(games[1..].is_sorted_by_key(|game| &game.name));
        assert!(reports.iter().all(|(done, of)| done <= of && *of == 120));
        assert!(reports.len() >= 4);
        assert_eq!(reports.last(), Some(&(120, 120)));
    }
}
