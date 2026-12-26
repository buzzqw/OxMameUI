//! Files for many games kept either loose in a folder or together in one zip.
//!
//! The MAME EXTRAs distribute each kind of artwork as a single archive, such
//! as `snap.zip` with a `<game>.png` for every machine. Reading one image must
//! not mean opening a multi-gigabyte archive again, so a pack is opened once
//! and then answers lookups by name.
//!
//! Everything here touches the disk and belongs on a background thread: on a
//! busy drive, opening a pack can take seconds.

use std::ffi::OsString;
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock, PoisonError};
use zip::ZipArchive;

/// Largest entry read from a pack. Artwork is a few megabytes at most; the
/// limit keeps a damaged or hostile archive from exhausting memory.
const ENTRY_SIZE_CAP: u64 = 64 * 1024 * 1024;

/// Reserve at most this much up front for an entry whose declared size could
/// be hostile; the buffer still grows to the real size up to the cap.
const INITIAL_READ_CAPACITY: u64 = 1024 * 1024;

fn is_safe_entry_name(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && !name
            .bytes()
            .any(|byte| matches!(byte, b'/' | b'\\' | b'\0'))
}

fn read_capped_file(path: &Path) -> Option<Vec<u8>> {
    let file = File::open(path).ok()?;
    let metadata = file.metadata().ok()?;
    if !metadata.is_file() || metadata.len() > ENTRY_SIZE_CAP {
        return None;
    }
    let mut bytes = Vec::with_capacity(metadata.len().min(INITIAL_READ_CAPACITY) as usize);
    file.take(ENTRY_SIZE_CAP + 1).read_to_end(&mut bytes).ok()?;
    (bytes.len() as u64 <= ENTRY_SIZE_CAP).then_some(bytes)
}

/// One zip archive that is read entry by entry and never extracted.
pub struct ZipPack {
    entries: Mutex<ZipArchive<BufReader<File>>>,
}

impl ZipPack {
    pub fn open(path: &Path) -> zip::result::ZipResult<Self> {
        let archive = ZipArchive::new(BufReader::new(File::open(path)?))?;
        Ok(Self {
            entries: Mutex::new(archive),
        })
    }

    /// The contents of the entry named exactly `name`, if there is one.
    pub fn read(&self, name: &str) -> Option<Vec<u8>> {
        let mut entries = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
        let position = entries.index_for_name(name)?;
        let entry = entries.by_index(position).ok()?;
        let declared_size = entry.size();
        if declared_size > ENTRY_SIZE_CAP {
            return None;
        }
        // The declared size is not trusted: the read itself is capped.
        let mut bytes = Vec::with_capacity(declared_size.min(INITIAL_READ_CAPACITY) as usize);
        entry
            .take(ENTRY_SIZE_CAP + 1)
            .read_to_end(&mut bytes)
            .ok()?;
        (bytes.len() as u64 <= ENTRY_SIZE_CAP).then_some(bytes)
    }
}

/// An archive found for a location and opened for reading.
struct OpenedArchive {
    path: PathBuf,
    pack: ZipPack,
}

/// A configured location for one kind of file: a folder of loose files, a
/// pack, or a folder that holds the pack.
///
/// Three ways of pointing at a pack are accepted, with `snap` standing for the
/// pack's conventional name:
/// - the archive itself, `.../snap.zip`;
/// - the folder the archive is in, `.../EXTRAs`, which holds `snap.zip`;
/// - the folder it would be extracted to, `.../snap`, beside `snap.zip`.
pub struct PackedFolder {
    location: PathBuf,
    archive_stem: &'static str,
    cache: OnceLock<Option<OpenedArchive>>,
}

impl PackedFolder {
    /// `pack_name` is the conventional name of the pack without `.zip`.
    pub fn new(path: PathBuf, pack_name: &'static str) -> Self {
        Self {
            location: path,
            archive_stem: pack_name,
            cache: OnceLock::new(),
        }
    }

    /// The pack in use, if this location has one. The first call opens it.
    pub fn pack_path(&self) -> Option<&Path> {
        self.archive().map(|opened| opened.path.as_path())
    }

    /// Read `file_name` from the folder if it is there as a loose file,
    /// otherwise from the pack.
    pub fn read(&self, file_name: &str) -> Option<Vec<u8>> {
        if !is_safe_entry_name(file_name) {
            return None;
        }
        if self.location.is_dir()
            && let Some(bytes) = read_capped_file(&self.location.join(file_name))
        {
            return Some(bytes);
        }
        self.archive()?.pack.read(file_name)
    }

    fn archive(&self) -> Option<&OpenedArchive> {
        self.cache.get_or_init(|| self.open_archive()).as_ref()
    }

    fn open_archive(&self) -> Option<OpenedArchive> {
        let path = self.find_archive()?;
        match ZipPack::open(&path) {
            Ok(pack) => Some(OpenedArchive { path, pack }),
            Err(error) => {
                eprintln!("Could not open {}: {error}", path.display());
                None
            }
        }
    }

    fn find_archive(&self) -> Option<PathBuf> {
        if self.location.is_file() {
            return Some(self.location.clone());
        }
        if self.location.is_dir() {
            if !is_safe_entry_name(self.archive_stem) {
                return None;
            }
            let mut name = OsString::from(self.archive_stem);
            name.push(".zip");
            let nested = self.location.join(name);
            return nested.is_file().then_some(nested);
        }
        let file_name = self.location.file_name()?;
        let parent = self.location.parent().unwrap_or_else(|| Path::new("."));
        let mut sibling_name = file_name.to_os_string();
        sibling_name.push(".zip");
        let sibling = parent.join(sibling_name);
        sibling.is_file().then_some(sibling)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    struct ArchiveFixture {
        temp: tempfile::TempDir,
    }

    impl ArchiveFixture {
        fn new() -> Self {
            Self {
                temp: tempfile::tempdir().unwrap(),
            }
        }

        fn dir(&self) -> &Path {
            self.temp.path()
        }

        fn path(&self, name: &str) -> PathBuf {
            self.dir().join(name)
        }

        fn write_pack(&self, file_name: &str, entries: &[(&str, &[u8])]) -> PathBuf {
            let path = self.path(file_name);
            let mut writer = zip::ZipWriter::new(File::create(&path).unwrap());
            for (name, contents) in entries {
                writer
                    .start_file(*name, zip::write::SimpleFileOptions::default())
                    .unwrap();
                writer.write_all(contents).unwrap();
            }
            writer.finish().unwrap();
            path
        }

        fn write_loose(&self, name: &str, contents: &[u8]) -> PathBuf {
            let path = self.path(name);
            std::fs::write(&path, contents).unwrap();
            path
        }
    }

    #[test]
    fn pack_reads_only_entries_with_the_exact_requested_name() {
        let fixture = ArchiveFixture::new();
        let path = fixture.write_pack(
            "snap.zip",
            &[("pacman.png", b"pacman"), ("mspacman.png", b"mspacman")],
        );
        let pack = ZipPack::open(&path).unwrap();

        for _ in 0..3 {
            assert_eq!(pack.read("pacman.png").as_deref(), Some(&b"pacman"[..]));
            assert_eq!(pack.read("mspacman.png").as_deref(), Some(&b"mspacman"[..]));
        }
        assert_eq!(pack.read("pac.png"), None);
        assert_eq!(pack.read("pacman.jpg"), None);
        assert_eq!(pack.read("pacman.png.extra"), None);
    }

    #[test]
    fn a_pack_is_found_by_its_file_its_folder_or_where_it_was_unpacked() {
        let fixture = ArchiveFixture::new();
        let pack = fixture.write_pack("snap.zip", &[("pacman.png", b"packed")]);
        for place in [pack.clone(), fixture.path(""), fixture.path("snap")] {
            let snaps = PackedFolder::new(place.clone(), "snap");
            assert_eq!(snaps.pack_path(), Some(&*pack), "{place:?}");
            assert_eq!(snaps.read("pacman.png").unwrap(), b"packed");
            assert!(snaps.read("galaga.png").is_none());
        }
        let titles = PackedFolder::new(fixture.path(""), "titles");
        assert!(titles.pack_path().is_none() && titles.read("pacman.png").is_none());
    }

    #[test]
    fn loose_folder_files_take_precedence_over_pack_entries() {
        let fixture = ArchiveFixture::new();
        fixture.write_pack(
            "icons.zip",
            &[("pacman.ico", b"packed"), ("galaga.ico", b"packed")],
        );
        fixture.write_loose("pacman.ico", b"loose");
        fixture.write_loose("only.ico", b"loose-only");

        let folder = PackedFolder::new(fixture.dir().to_path_buf(), "icons");
        assert_eq!(folder.read("pacman.ico").as_deref(), Some(&b"loose"[..]));
        assert_eq!(folder.read("galaga.ico").as_deref(), Some(&b"packed"[..]));
        assert_eq!(folder.read("only.ico").as_deref(), Some(&b"loose-only"[..]));
        assert_eq!(folder.read("missing.ico"), None);
    }

    #[test]
    fn invalid_archive_files_are_treated_as_absent_packs() {
        let fixture = ArchiveFixture::new();
        let path = fixture.write_loose("snap.zip", b"not a zip archive");

        for location in [path, fixture.dir().to_path_buf()] {
            let folder = PackedFolder::new(location, "snap");
            assert_eq!(folder.pack_path(), None);
            assert_eq!(folder.read("pacman.png"), None);
        }
    }

    #[test]
    fn files_outside_the_folder_and_huge_ones_are_not_read() {
        let fixture = ArchiveFixture::new();
        std::fs::create_dir(fixture.path("icons")).unwrap();
        fixture.write_loose("outside.ico", b"private");
        fixture.write_loose("icons/small.ico", b"icon");
        // It takes no space on the disk.
        let huge = File::create(fixture.path("icons/huge.ico")).unwrap();
        huge.set_len(ENTRY_SIZE_CAP + 1).unwrap();

        let icons = PackedFolder::new(fixture.path("icons"), "icons");
        assert_eq!(icons.read("small.ico").unwrap(), b"icon");
        for name in ["huge.ico", "../outside.ico"] {
            assert!(icons.read(name).is_none(), "{name}");
        }
    }

    #[test]
    fn a_nonexistent_location_with_a_trailing_separator_finds_its_sibling_pack() {
        let fixture = ArchiveFixture::new();
        let pack_path = fixture.write_pack("snap.zip", &[("pacman.png", b"packed")]);
        let location = PathBuf::from(format!("{}/snap/", fixture.dir().display()));

        let folder = PackedFolder::new(location, "snap");
        assert_eq!(folder.pack_path(), Some(pack_path.as_path()));
        assert_eq!(folder.read("pacman.png").as_deref(), Some(&b"packed"[..]));
    }

    #[test]
    #[ignore = "set OXMAMEUI_TEST_EXTRAS to a MAME EXTRAs folder"]
    fn extras_packs_open_and_hold_known_games() {
        let extras = std::env::var_os("OXMAMEUI_TEST_EXTRAS").expect("set OXMAMEUI_TEST_EXTRAS");
        let extras = PathBuf::from(extras);
        // Of these flyers.zip is so large that it is in the ZIP64 format.
        for wanted in [
            "flyers/pacman.png",
            "snap/pacman.png",
            "titles/pacman.png",
            "icons/005.ico",
        ] {
            let (pack, file) = wanted.split_once('/').unwrap();
            let pack = PackedFolder::new(extras.clone(), pack);
            let clock = std::time::Instant::now();
            assert!(pack.pack_path().is_some(), "{wanted}");
            let picture = pack.read(file).expect(wanted);
            println!("{wanted}: {} bytes in {:?}", picture.len(), clock.elapsed());
            image::load_from_memory(&picture).expect(wanted);
        }
    }
}
