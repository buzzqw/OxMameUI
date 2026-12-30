//! Disk cache of the last completed MAME metadata + ROM scan.
//!
//! Scanning `mame -listxml` and walking a large ROM collection takes tens of
//! seconds on every launch. The completed result is deterministic for a given
//! MAME executable, category file and set of ROM files, so it is stored on disk
//! and reused only while that fingerprint still matches.

use crate::models::{AppConfig, Game};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::collections::hash_map::DefaultHasher;
use std::fs::{self, File};
use std::hash::{Hash, Hasher};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};
use walkdir::WalkDir;

/// Bump when the cached data layout or scan meaning changes.
const CACHE_SCHEMA: u32 = 5;
const CACHE_FILE: &str = "last-rom-set.json";
const ROM_EXTENSIONS: [&str; 3] = ["zip", "7z", "chd"];

static CACHE_LOCK: Mutex<()> = Mutex::new(());
static CACHE_EPOCH: AtomicU64 = AtomicU64::new(0);
static SAVE_SEQUENCE: AtomicU64 = AtomicU64::new(0);
static LAST_SAVED_SEQUENCE: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Serialize, Deserialize)]
pub struct CachedRomSet {
    schema: u32,
    /// MAME and the category file: what the machines were read from.
    mame_fingerprint: String,
    /// The ROM files: what the status of the machines comes from.
    rom_fingerprint: String,
    pub games: Vec<Game>,
    pub manufacturers: Vec<String>,
    saved_at: u64,
}

fn cache_directory() -> Result<PathBuf> {
    Ok(crate::utils::data_root()
        .context("The data directory could not be determined")?
        .join("oxmameui")
        .join("cache"))
}

fn cache_file_path() -> Result<PathBuf> {
    Ok(cache_directory()?.join(CACHE_FILE))
}

/// What of the last scan still holds.
pub enum CachedScan {
    /// Nothing changed since.
    Complete(CachedRomSet),
    /// Only the ROM files did: the machines need not be read from MAME again.
    RomsChanged(CachedRomSet),
}

/// Load the last scan if it came from the MAME executable and category file
/// that are configured now.
pub fn load(config: &AppConfig) -> Option<CachedScan> {
    let path = cache_file_path().ok()?;
    load_from(config, &path)
}

fn load_from(config: &AppConfig, path: &Path) -> Option<CachedScan> {
    let cached: CachedRomSet = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
    if cached.schema != CACHE_SCHEMA
        || cached.games.is_empty()
        || cached.mame_fingerprint != mame_fingerprint(config)
    {
        return None;
    }
    Some(if cached.rom_fingerprint == rom_fingerprint(config) {
        CachedScan::Complete(cached)
    } else {
        CachedScan::RomsChanged(cached)
    })
}

/// Path and size of the startup cache file, when it exists.
pub fn cache_info() -> Option<(PathBuf, u64)> {
    let path = cache_file_path().ok()?;
    let size = fs::metadata(&path).ok()?.len();
    Some((path, size))
}

/// Remove the cached scan. The current session keeps its loaded data; the next
/// launch performs a full scan.
pub fn clear_cache() -> Result<bool> {
    let path = cache_file_path()?;
    let _guard = CACHE_LOCK.lock().unwrap_or_else(|error| error.into_inner());
    // Invalidate any save that was already in progress so it cannot recreate
    // the cache after it has been cleared.
    CACHE_EPOCH.fetch_add(1, Ordering::SeqCst);
    match fs::remove_file(&path) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error).with_context(|| format!("Could not remove {}", path.display())),
    }
}

/// Serialize and write the completed scan on a background thread so saving the
/// cache never delays showing the library.
pub fn save_after_scan(config: AppConfig, games: Vec<Game>, manufacturers: Vec<String>) {
    let epoch = CACHE_EPOCH.load(Ordering::SeqCst);
    let sequence = SAVE_SEQUENCE.fetch_add(1, Ordering::SeqCst) + 1;
    std::thread::Builder::new()
        .name("rom-cache-save".to_string())
        .spawn(move || {
            if let Err(error) = save_after_scan_now(&config, games, manufacturers, epoch, sequence)
            {
                eprintln!("Could not save the startup cache: {error:#}");
            }
        })
        .ok();
}

fn save_after_scan_now(
    config: &AppConfig,
    games: Vec<Game>,
    manufacturers: Vec<String>,
    epoch: u64,
    sequence: u64,
) -> Result<()> {
    let path = cache_file_path()?;
    save_to_path_inner(config, &path, games, manufacturers, Some((epoch, sequence)))
}

fn save_to_path_inner(
    config: &AppConfig,
    path: &Path,
    games: Vec<Game>,
    manufacturers: Vec<String>,
    write_token: Option<(u64, u64)>,
) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("Could not create {}", parent.display()))?;
    }
    let cached = CachedRomSet {
        schema: CACHE_SCHEMA,
        mame_fingerprint: mame_fingerprint(config),
        rom_fingerprint: rom_fingerprint(config),
        games,
        manufacturers,
        saved_at: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |duration| duration.as_secs()),
    };
    let mut temporary_name = path.file_name().unwrap_or_default().to_os_string();
    temporary_name.push(format!(".tmp-{}", super::download_queue::unique_suffix()));
    let temporary = path.with_file_name(temporary_name);
    let write_result = (|| -> Result<()> {
        let file = File::create(&temporary)?;
        let mut writer = BufWriter::new(file);
        serde_json::to_writer(&mut writer, &cached)?;
        writer.flush()?;
        writer.get_ref().sync_all()?;
        Ok(())
    })();
    if let Err(error) = write_result {
        let _ = fs::remove_file(&temporary);
        return Err(error);
    }
    let _guard = CACHE_LOCK.lock().unwrap_or_else(|error| error.into_inner());
    if let Some((epoch, sequence)) = write_token {
        if CACHE_EPOCH.load(Ordering::SeqCst) != epoch {
            let _ = fs::remove_file(&temporary);
            return Ok(());
        }
        if sequence <= LAST_SAVED_SEQUENCE.load(Ordering::SeqCst) {
            let _ = fs::remove_file(&temporary);
            return Ok(());
        }
    }
    let rename_result = super::media_packs::replace_file(&temporary, path);
    if rename_result.is_err() {
        let _ = fs::remove_file(&temporary);
    } else if let Some((_, sequence)) = write_token {
        LAST_SAVED_SEQUENCE.fetch_max(sequence, Ordering::SeqCst);
    }
    rename_result
}

/// Hash what the machines are read from: MAME and the category file.
pub fn mame_fingerprint(config: &AppConfig) -> String {
    let mut hasher = DefaultHasher::new();
    CACHE_SCHEMA.hash(&mut hasher);

    if let Some(mame) = config.mame_executables.get(config.selected_mame_index) {
        "mame".hash(&mut hasher);
        mame.path.hash(&mut hasher);
        mame.version.hash(&mut hasher);
        hash_file_metadata(&mame.path, &mut hasher);
    }

    "catver".hash(&mut hasher);
    if let Some(path) = &config.catver_ini_path {
        path.hash(&mut hasher);
        hash_file_metadata_path(path, &mut hasher);
    }

    format!("{:016x}", hasher.finish())
}

/// Hash the files in the ROM folders. Directory metadata alone is not enough:
/// replacing a zip inside a folder does not always change its timestamp.
fn rom_fingerprint(config: &AppConfig) -> String {
    let mut hasher = DefaultHasher::new();
    let mut seen_dirs: HashSet<&Path> = HashSet::new();
    for dir in config.game_folders().chain(&config.rom_dirs) {
        if !seen_dirs.insert(dir.as_path()) {
            continue;
        }
        "romdir".hash(&mut hasher);
        dir.hash(&mut hasher);
        if !dir.is_dir() {
            continue;
        }
        // Files matter for their metadata; folders matter too, since a set can
        // be a folder of loose ROMs named after it, with no archive at all.
        let mut entries: Vec<(PathBuf, bool)> = WalkDir::new(dir)
            .min_depth(1)
            .max_depth(3)
            .follow_links(true)
            .into_iter()
            .filter_map(|entry| entry.ok())
            .filter_map(|entry| {
                let is_file = entry.file_type().is_file();
                let path = entry.into_path();
                if is_file {
                    is_rom_file(&path).then_some((path, false))
                } else {
                    Some((path, true))
                }
            })
            .collect();
        entries.sort();
        for (path, is_folder) in entries {
            is_folder.hash(&mut hasher);
            path.hash(&mut hasher);
            if !is_folder {
                hash_file_metadata_path(&path, &mut hasher);
            }
        }
    }

    format!("{:016x}", hasher.finish())
}

fn is_rom_file(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            ROM_EXTENSIONS
                .iter()
                .any(|candidate| candidate.eq_ignore_ascii_case(extension))
        })
}

fn hash_file_metadata(path: &str, hasher: &mut DefaultHasher) {
    hash_file_metadata_path(Path::new(path), hasher);
}

fn hash_file_metadata_path(path: &Path, hasher: &mut DefaultHasher) {
    if let Ok(metadata) = fs::metadata(path) {
        metadata.len().hash(hasher);
        if let Ok(modified) = metadata.modified()
            && let Ok(duration) = modified.duration_since(UNIX_EPOCH)
        {
            duration.as_secs().hash(hasher);
            duration.subsec_nanos().hash(hasher);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::MameExecutable;
    use std::fs;

    fn save_to_path(
        config: &AppConfig,
        path: &Path,
        games: Vec<Game>,
        manufacturers: Vec<String>,
    ) -> Result<()> {
        save_to_path_inner(config, path, games, manufacturers, None)
    }

    fn sample_game(name: &str) -> Game {
        crate::testing::game(name, "Sample", "Test", "1990")
    }

    fn load_fresh(config: &AppConfig, path: &Path) -> Option<CachedRomSet> {
        match load_from(config, path)? {
            CachedScan::Complete(cached) => Some(cached),
            CachedScan::RomsChanged(_) => None,
        }
    }

    fn both_fingerprints(config: &AppConfig) -> (String, String) {
        (mame_fingerprint(config), rom_fingerprint(config))
    }

    #[test]
    fn a_change_of_rom_files_keeps_what_mame_said() {
        let fixture = RomFixture::new();
        let mut config = fixture.config();
        save_fixture(&config, &fixture.cache_file, &["Namco"]);
        fs::write(fixture.roms.join("galaga.zip"), b"two").unwrap();
        assert!(matches!(
            load_from(&config, &fixture.cache_file),
            Some(CachedScan::RomsChanged(cached)) if cached.games[0].name == "pacman"
        ));

        config.catver_ini_path = Some(fixture.roms.join("catver.ini"));
        assert!(load_from(&config, &fixture.cache_file).is_none());
    }

    fn config_for(rom_dir: &Path) -> AppConfig {
        AppConfig {
            rom_paths: vec![rom_dir.to_path_buf()],
            rom_dirs: vec![rom_dir.to_path_buf()],
            ..AppConfig::default()
        }
    }

    fn mame_executable(path: &str, version: &str) -> MameExecutable {
        MameExecutable {
            name: "MAME".into(),
            path: path.into(),
            version: version.into(),
            ..Default::default()
        }
    }

    fn save_fixture(config: &AppConfig, cache_file: &Path, manufacturers: &[&str]) {
        save_to_path(
            config,
            cache_file,
            vec![sample_game("pacman")],
            manufacturers
                .iter()
                .map(|value| (*value).to_string())
                .collect(),
        )
        .unwrap();
    }

    struct RomFixture {
        _dir: tempfile::TempDir,
        roms: PathBuf,
        cache_file: PathBuf,
    }

    impl RomFixture {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let roms = dir.path().join("roms");
            fs::create_dir_all(&roms).unwrap();
            fs::write(roms.join("pacman.zip"), b"one").unwrap();
            let cache_file = dir.path().join("cache.json");
            Self {
                _dir: dir,
                roms,
                cache_file,
            }
        }

        fn config(&self) -> AppConfig {
            config_for(&self.roms)
        }
    }

    #[test]
    fn saved_scan_is_reused_only_while_its_inputs_match() {
        let fixture = RomFixture::new();
        let config = fixture.config();

        save_to_path(
            &config,
            &fixture.cache_file,
            vec![sample_game("pacman")],
            vec!["Namco".into()],
        )
        .unwrap();

        let loaded = load_fresh(&config, &fixture.cache_file).expect("fresh cache");
        assert_eq!(loaded.games.len(), 1);
        assert_eq!(loaded.games[0].name, "pacman");
        assert_eq!(loaded.manufacturers, ["Namco"]);

        // Adding a ROM archive changes the fingerprint and forces a rescan.
        fs::write(fixture.roms.join("galaga.zip"), b"two").unwrap();
        assert!(load_fresh(&config, &fixture.cache_file).is_none());

        // Changing a configured ROM directory also changes the fingerprint.
        let mut changed_dir = config_for(&fixture.roms);
        changed_dir.rom_paths = vec![fixture.roms.parent().unwrap().join("other")];
        assert_ne!(both_fingerprints(&config), both_fingerprints(&changed_dir));

        // Changing the configured MAME binary invalidates a cache saved for
        // the previous binary.
        let mut other_mame = config_for(&fixture.roms);
        other_mame.mame_executables = vec![mame_executable("/other/mame", "0.289")];
        save_to_path(
            &other_mame,
            &fixture.cache_file,
            vec![sample_game("pacman")],
            vec![],
        )
        .unwrap();
        assert!(load_fresh(&other_mame, &fixture.cache_file).is_some());
        other_mame.mame_executables[0].path = "/another/mame".into();
        assert!(load_fresh(&other_mame, &fixture.cache_file).is_none());
    }

    #[test]
    fn folders_with_loose_roms_invalidate_the_scan_cache() {
        let fixture = RomFixture::new();
        let config = fixture.config();
        let before = both_fingerprints(&config);

        // A set may be a folder named after it, with no archive at all.
        fs::create_dir_all(fixture.roms.join("loosegame")).unwrap();
        fs::write(fixture.roms.join("loosegame").join("rom.bin"), b"data").unwrap();
        assert_ne!(before, both_fingerprints(&config));

        // Removing the folder changes the fingerprint too.
        let with_folder = both_fingerprints(&config);
        fs::remove_dir_all(fixture.roms.join("loosegame")).unwrap();
        assert_eq!(before, both_fingerprints(&config));
        assert_ne!(with_folder, before);
    }

    #[test]
    fn corrupt_cache_file_is_ignored() {
        let fixture = RomFixture::new();
        let config = fixture.config();
        fs::write(&fixture.cache_file, b"not json").unwrap();

        assert!(load_fresh(&config, &fixture.cache_file).is_none());
    }

    #[test]
    fn save_fixture_round_trips_manufacturers_and_games() {
        let fixture = RomFixture::new();
        let config = fixture.config();

        save_fixture(&config, &fixture.cache_file, &["Namco", "Taito"]);

        let loaded = load_fresh(&config, &fixture.cache_file).expect("fresh cache");
        assert_eq!(loaded.games[0].name, "pacman");
        assert_eq!(loaded.manufacturers, ["Namco", "Taito"]);
    }

    #[test]
    fn rom_dirs_changes_invalidate_and_duplicate_directories_are_fingerprinted_once() {
        let fixture = RomFixture::new();
        let config = fixture.config();
        let base = both_fingerprints(&config);

        let mut only_rom_paths = config.clone();
        only_rom_paths.rom_dirs.clear();
        assert_eq!(base, both_fingerprints(&only_rom_paths));

        let mut changed_rom_dirs = config.clone();
        changed_rom_dirs.rom_dirs = vec![fixture.roms.parent().unwrap().join("extra")];
        assert_ne!(base, both_fingerprints(&changed_rom_dirs));

        let mut with_disks = config.clone();
        with_disks.extra_rom_dirs = changed_rom_dirs.rom_dirs;
        assert_ne!(base, both_fingerprints(&with_disks));
    }

    #[cfg(unix)]
    #[test]
    fn non_utf8_paths_do_not_collide_in_the_fingerprint() {
        use std::ffi::OsString;
        use std::os::unix::ffi::OsStringExt;

        let first = AppConfig {
            catver_ini_path: Some(PathBuf::from(OsString::from_vec(
                b"/tmp/catver-\xff.ini".to_vec(),
            ))),
            ..AppConfig::default()
        };
        let second = AppConfig {
            catver_ini_path: Some(PathBuf::from(OsString::from_vec(
                b"/tmp/catver-\xfe.ini".to_vec(),
            ))),
            ..AppConfig::default()
        };
        assert_ne!(both_fingerprints(&first), both_fingerprints(&second));
    }

    #[test]
    fn stale_or_cleared_cache_writes_are_suppressed() {
        let fixture = RomFixture::new();
        let config = fixture.config();
        let epoch = CACHE_EPOCH.load(Ordering::SeqCst);
        let first_sequence = SAVE_SEQUENCE.fetch_add(1, Ordering::SeqCst) + 1;
        save_to_path_inner(
            &config,
            &fixture.cache_file,
            vec![sample_game("first")],
            vec![],
            Some((epoch, first_sequence)),
        )
        .unwrap();

        let second_sequence = SAVE_SEQUENCE.fetch_add(1, Ordering::SeqCst) + 1;
        save_to_path_inner(
            &config,
            &fixture.cache_file,
            vec![sample_game("second")],
            vec![],
            Some((epoch, second_sequence)),
        )
        .unwrap();

        // An older save that finishes late must not overwrite a newer one.
        save_to_path_inner(
            &config,
            &fixture.cache_file,
            vec![sample_game("older")],
            vec![],
            Some((epoch, first_sequence)),
        )
        .unwrap();
        let loaded = load_fresh(&config, &fixture.cache_file).unwrap();
        assert_eq!(loaded.games[0].name, "second");

        // A save started before a cache clear must not recreate the file.
        CACHE_EPOCH.fetch_add(1, Ordering::SeqCst);
        let cleared_sequence = SAVE_SEQUENCE.fetch_add(1, Ordering::SeqCst) + 1;
        save_to_path_inner(
            &config,
            &fixture.cache_file,
            vec![sample_game("cleared")],
            vec![],
            Some((epoch, cleared_sequence)),
        )
        .unwrap();
        let loaded = load_fresh(&config, &fixture.cache_file).unwrap();
        assert_eq!(loaded.games[0].name, "second");
        assert!(
            fs::read_dir(fixture.cache_file.parent().unwrap())
                .unwrap()
                .filter_map(Result::ok)
                .all(|entry| !entry.file_name().to_string_lossy().contains(".tmp-"))
        );
    }
}
