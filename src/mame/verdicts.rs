//! Keeps what the check of the game files found for the next start.
//!
//! Checking a whole collection takes long. A verdict is kept together with a
//! stamp of all it depends on: MAME, where it looks and the files it reads.
//! It counts only as long as the stamp is the same.

use super::VerificationSearchPaths;
use crate::models::{AppConfig, Game, RomStatus, VerificationStatus};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::ffi::OsString;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Bump when the stamps or the meaning of the verdicts change.
const FORMAT: u32 = 1;

/// How often to save while games are being checked.
const SAVE_EVERY: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Verdict {
    status: VerificationStatus,
    /// Without one it holds for this session only.
    stamp: Option<u64>,
}

type Verdicts = HashMap<String, Verdict>;

#[derive(Serialize, Deserialize)]
struct Saved {
    format: u32,
    verdicts: Verdicts,
}

/// The sets whose files decide on a game, itself first.
pub(super) fn sets_of(game: &Game) -> Vec<String> {
    let mut sets = vec![game.name.clone()];
    let others = game.rom_providers.iter().map(|provider| &provider.set);
    for set in game.parent.iter().chain(others) {
        if !sets.contains(set) {
            sets.push(set.clone());
        }
    }
    sets
}

/// Tells whether anything changed since a game was checked.
pub(super) struct Stamper {
    mame: u64,
    paths: VerificationSearchPaths,
}

impl Stamper {
    pub(super) fn new(config: &AppConfig) -> Option<Self> {
        let mame = config.mame()?;
        let mut hasher = DefaultHasher::new();
        (&mame.path, &mame.version).hash(&mut hasher);
        hash_file(Path::new(&mame.path), &mut hasher);
        Some(Self {
            mame: hasher.finish(),
            paths: VerificationSearchPaths::new(config),
        })
    }

    pub(super) fn args_for(&self, set: &str) -> Vec<OsString> {
        self.paths.for_game(set)
    }

    /// Nothing if it is not known where MAME looks.
    pub(super) fn stamp(&self, sets: &[String]) -> Option<u64> {
        let args = self.args_for(sets.first()?);
        let folders = rom_folders(&args);
        if folders.is_empty() {
            return None;
        }
        let mut hasher = DefaultHasher::new();
        (self.mame, &args, sets).hash(&mut hasher);
        for folder in &folders {
            for set in sets {
                for kind in ["zip", "7z"] {
                    hash_file(&folder.join(format!("{set}.{kind}")), &mut hasher);
                }
                // ROMs without an archive, and CHDs.
                let mut loose: Vec<PathBuf> = (folder.join(set).read_dir().into_iter().flatten())
                    .flatten()
                    .map(|entry| entry.path())
                    .collect();
                loose.sort_unstable();
                loose.len().hash(&mut hasher);
                for file in loose {
                    file.hash(&mut hasher);
                    hash_file(&file, &mut hasher);
                }
            }
        }
        Some(hasher.finish())
    }
}

/// The folders named by the arguments that MAME gets.
fn rom_folders(args: &[OsString]) -> Vec<PathBuf> {
    (args.windows(2))
        .filter(|pair| {
            ["-rompath", "-rp", "-biospath", "-bp"]
                .iter()
                .any(|name| pair[0] == *name)
        })
        .flat_map(|pair| {
            let value = pair[1].to_string_lossy().into_owned();
            let folders = value.split(';').filter(|folder| !folder.is_empty());
            folders.map(PathBuf::from).collect::<Vec<_>>()
        })
        .collect()
}

/// A file that is not there is told from every other.
fn hash_file(path: &Path, hasher: &mut DefaultHasher) {
    let about = path.metadata().ok();
    let about = about.map(|about| (about.len(), about.modified().ok()));
    about.hash(hasher);
}

/// What is read or compared on another thread.
struct Checked {
    /// Those of the last session that still hold.
    saved: Verdicts,
    /// Those of this session that do not hold any more.
    outdated: Verdicts,
}

/// The newest verdict on every game.
#[derive(Default)]
pub(super) struct VerdictKeeper {
    verdicts: Verdicts,
    checking: Option<Receiver<Checked>>,
    /// Those of the last session were read. Saving before would lose them.
    loaded: bool,
    unsaved: bool,
    saving: Option<JoinHandle<()>>,
    saved_at: Option<Instant>,
    /// Another file than the usual one.
    #[cfg(test)]
    pub(super) file: Option<PathBuf>,
}

impl VerdictKeeper {
    pub(super) fn get(&self, set: &str) -> VerificationStatus {
        (self.verdicts.get(set)).map_or_else(Default::default, |verdict| verdict.status)
    }

    pub(super) fn insert(&mut self, set: String, status: VerificationStatus, stamp: Option<u64>) {
        self.unsaved |= stamp.is_some();
        self.verdicts.insert(set, Verdict { status, stamp });
    }

    fn file(&self) -> Option<PathBuf> {
        #[cfg(test)]
        if self.file.is_some() {
            return self.file.clone();
        }
        let folder = crate::utils::data_root()?.join("oxmameui");
        Some(folder.join("verified-roms.json"))
    }

    /// Drop, in the background, what does not hold any more for these games.
    /// The first time, take over what was saved.
    pub(super) fn recheck(&mut self, config: &AppConfig, games: &[Game]) {
        let Some(stamper) = Stamper::new(config).filter(|_| !games.is_empty()) else {
            return;
        };
        let own: Verdicts = (self.verdicts.iter())
            .filter(|(_, verdict)| verdict.stamp.is_some())
            .map(|(set, verdict)| (set.clone(), *verdict))
            .collect();
        let file = self.file().filter(|_| !self.loaded);
        if own.is_empty() && file.is_none() {
            return;
        }
        let sets: HashMap<String, Vec<String>> = (games.iter())
            .filter(|game| {
                (game.requires_roms && game.status != RomStatus::Missing)
                    || own.contains_key(&game.name)
            })
            .map(|game| (game.name.clone(), sets_of(game)))
            .collect();
        let (sender, receiver) = mpsc::channel();
        self.checking = Some(receiver);
        std::thread::spawn(move || {
            let holds = |set: &String, verdict: &Verdict| {
                verdict.stamp.is_some()
                    && sets.get(set).and_then(|sets| stamper.stamp(sets)) == verdict.stamp
            };
            let mut saved = file.map(|file| read(&file)).unwrap_or_default();
            saved.retain(|set, verdict| holds(set, verdict));
            let mut outdated = own;
            outdated.retain(|set, verdict| !holds(set, verdict));
            // Nobody listens any more if other games were loaded meanwhile.
            let _ = sender.send(Checked { saved, outdated });
        });
    }

    /// Take over what `recheck` found. Returns whether a verdict changed.
    pub(super) fn follow(&mut self) -> bool {
        let Some(checking) = &self.checking else {
            return false;
        };
        let checked = match checking.try_recv() {
            Ok(checked) => checked,
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => {
                self.checking = None;
                return false;
            }
        };
        self.checking = None;
        self.loaded = true;
        let mut changed = false;
        for (set, verdict) in checked.outdated {
            // It may have been checked again meanwhile.
            if self.verdicts.get(&set) == Some(&verdict) {
                self.verdicts.remove(&set);
                self.unsaved = true;
                changed = true;
            }
        }
        for (set, verdict) in checked.saved {
            self.verdicts.entry(set).or_insert(verdict);
            changed = true;
        }
        changed
    }

    /// Whether there is something to look after in the next frames.
    pub(super) fn is_busy(&self) -> bool {
        self.checking.is_some() || (self.loaded && self.unsaved)
    }

    /// Save in the background: at once, or now and then while more is coming.
    pub(super) fn save_when_due(&mut self, more_is_coming: bool) {
        let is_early = || (self.saved_at).is_some_and(|saved_at| saved_at.elapsed() < SAVE_EVERY);
        let is_saving = (self.saving.as_ref()).is_some_and(|saving| !saving.is_finished());
        if !self.loaded || !self.unsaved || is_saving || (more_is_coming && is_early()) {
            return;
        }
        self.unsaved = false;
        self.saved_at = Some(Instant::now());
        if let Some(file) = self.file() {
            let verdicts = self.to_save();
            self.saving = Some(std::thread::spawn(move || write(&file, verdicts)));
        }
    }

    /// Save what is left before the program ends.
    pub(super) fn finish(&mut self) {
        if let Some(saving) = self.saving.take() {
            let _ = saving.join();
        }
        if self.loaded
            && std::mem::take(&mut self.unsaved)
            && let Some(file) = self.file()
        {
            write(&file, self.to_save());
        }
    }

    fn to_save(&self) -> Verdicts {
        let mut verdicts = self.verdicts.clone();
        verdicts.retain(|_, verdict| verdict.stamp.is_some());
        verdicts
    }
}

fn read(file: &Path) -> Verdicts {
    let Ok(text) = std::fs::read(file) else {
        return Verdicts::new();
    };
    match serde_json::from_slice::<Saved>(&text) {
        Ok(saved) if saved.format == FORMAT => saved.verdicts,
        // The games have to be checked again, which harms nothing.
        _ => Verdicts::new(),
    }
}

fn write(file: &Path, verdicts: Verdicts) {
    let saved = Saved {
        format: FORMAT,
        verdicts,
    };
    let result = serde_json::to_string(&saved)
        .map_err(std::io::Error::from)
        .and_then(|text| crate::config::file::replace(file, &text));
    if let Err(error) = result {
        eprintln!("The results of the ROM check could not be saved: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{MameExecutable, RomProvider};
    use VerificationStatus::{Failed, NotVerified, Verified};

    struct Place {
        folder: tempfile::TempDir,
        config: AppConfig,
        games: Vec<Game>,
    }

    impl Place {
        /// Two games, of which `mslug` needs `neogeo` too.
        fn new() -> Self {
            let folder = tempfile::tempdir().unwrap();
            for name in ["mame", "mslug.zip", "neogeo.zip", "pacman.zip"] {
                std::fs::write(folder.path().join(name), name).unwrap();
            }
            let config = AppConfig {
                mame_executables: vec![MameExecutable {
                    path: folder.path().join("mame").display().to_string(),
                    ..Default::default()
                }],
                rom_paths: vec![folder.path().to_owned()],
                ..Default::default()
            };
            let mut games = ["mslug", "pacman"].map(|name| crate::testing::game(name, "", "", ""));
            games[0].rom_providers = vec![RomProvider {
                set: "neogeo".to_owned(),
                crcs: Vec::new(),
            }];
            Self {
                folder,
                config,
                games: games.into(),
            }
        }

        fn change(&self, name: &str) {
            std::fs::write(self.folder.path().join(name), "something else").unwrap();
        }

        /// What a program that starts now knows of the two games.
        fn start(&self) -> VerdictKeeper {
            let mut keeper = VerdictKeeper {
                file: Some(self.folder.path().join("saved.json")),
                ..Default::default()
            };
            self.recheck(&mut keeper);
            keeper
        }

        fn recheck(&self, keeper: &mut VerdictKeeper) {
            keeper.recheck(&self.config, &self.games);
            let start = Instant::now();
            while keeper.checking.is_some() {
                keeper.follow();
                assert!(start.elapsed() < Duration::from_secs(10));
                std::thread::sleep(Duration::from_millis(1));
            }
        }

        fn check_both(&self, keeper: &mut VerdictKeeper) {
            let stamper = Stamper::new(&self.config).unwrap();
            for (game, status) in self.games.iter().zip([Verified, Failed]) {
                keeper.insert(game.name.clone(), status, stamper.stamp(&sets_of(game)));
            }
        }
    }

    fn known(keeper: &VerdictKeeper) -> [VerificationStatus; 2] {
        ["mslug", "pacman"].map(|set| keeper.get(set))
    }

    #[test]
    fn verdicts_are_there_at_the_next_start_until_a_file_changes() {
        let mut place = Place::new();
        let mut keeper = place.start();
        assert_eq!(known(&keeper), [NotVerified; 2]);
        place.check_both(&mut keeper);
        keeper.finish();
        assert_eq!(known(&place.start()), [Verified, Failed]);

        place.change("neogeo.zip");
        assert_eq!(known(&place.start()), [NotVerified, Failed]);
        // A better file can also come to stand in another place.
        std::fs::create_dir(place.folder.path().join("pacman")).unwrap();
        place.change("pacman/pacman.6e");
        assert_eq!(known(&place.start()), [NotVerified; 2]);

        let mut keeper = place.start();
        place.check_both(&mut keeper);
        keeper.finish();
        assert_eq!(known(&place.start()), [Verified, Failed]);
        place.config.rom_paths.push("/more".into());
        assert_eq!(known(&place.start()), [NotVerified; 2]);
        place.config.rom_paths.pop();
        place.change("mame");
        assert_eq!(known(&place.start()), [NotVerified; 2]);
    }

    #[test]
    fn a_refresh_drops_what_does_not_hold_any_more() {
        let place = Place::new();
        let mut keeper = place.start();
        place.check_both(&mut keeper);
        keeper.insert("pong".to_owned(), Verified, None);
        place.change("pacman.zip");
        place.recheck(&mut keeper);
        assert_eq!(known(&keeper), [Verified, NotVerified]);
        assert_eq!(keeper.get("pong"), Verified);
        keeper.finish();
        let next = place.start();
        assert_eq!(known(&next), [Verified, NotVerified]);
        assert_eq!(next.get("pong"), NotVerified);
    }

    #[test]
    fn a_check_that_goes_on_is_saved_now_and_then() {
        let place = Place::new();
        let mut keeper = place.start();
        place.check_both(&mut keeper);
        keeper.save_when_due(true);
        assert!(!keeper.is_busy());
        keeper.finish();
        assert_eq!(known(&place.start()), [Verified, Failed]);

        place.check_both(&mut keeper);
        keeper.save_when_due(true);
        assert!(keeper.is_busy(), "saved again too soon");
        keeper.save_when_due(false);
        assert!(!keeper.is_busy());
        keeper.finish();
    }

    #[test]
    fn a_damaged_file_only_means_checking_again() {
        let place = Place::new();
        std::fs::write(place.folder.path().join("saved.json"), "{").unwrap();
        assert_eq!(known(&place.start()), [NotVerified; 2]);
    }

    #[test]
    fn without_a_rom_folder_nothing_is_kept() {
        let mut place = Place::new();
        place.config.rom_paths.clear();
        let stamper = Stamper::new(&place.config).unwrap();
        assert_eq!(stamper.stamp(&sets_of(&place.games[0])), None);
    }
}
