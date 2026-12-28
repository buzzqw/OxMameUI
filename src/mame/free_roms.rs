//! Games whose owners let the MAME project give them away.
//!
//! They may be distributed by the MAME site only, for non-commercial use, so
//! they are always fetched from there, one at a time and at the user's request.
//! Never bundle or mirror them. The interface has to ask for the same consent
//! as the site before it calls [`FreeRomsManager::start`].

use crate::mame::download_queue::{DownloadProgress, DownloadQueue, DownloadState, unique_suffix};
use crate::mame::{media_packs, version_manager};
use anyhow::{Context, Result, bail};
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};

/// The page with all the games and their conditions.
pub const FREE_ROMS_PAGE: &str = "https://www.mamedev.org/roms/";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FreeRom {
    /// Name of the set, of its file and of its page.
    pub set: &'static str,
    pub title: &'static str,
    pub year: &'static str,
}

impl FreeRom {
    /// Games that need no other file and that MAME runs well.
    pub const ALL: [FreeRom; 5] = [
        FreeRom::new("robby", "Robby Roto!", "1981"),
        FreeRom::new("supertnk", "Super Tank", "1981"),
        FreeRom::new("alienar", "Alien Arena", "1985"),
        FreeRom::new("starfire", "Star Fire", "1979"),
        FreeRom::new("looping", "Looping", "1982"),
    ];

    const fn new(set: &'static str, title: &'static str, year: &'static str) -> Self {
        Self { set, title, year }
    }

    fn url(self) -> String {
        format!("{FREE_ROMS_PAGE}{0}/{0}.zip", self.set)
    }

    /// Whether the folder has this game, in either kind of archive.
    pub fn is_in(self, folder: &Path) -> bool {
        ["zip", "7z"]
            .iter()
            .any(|kind| folder.join(format!("{}.{kind}", self.set)).exists())
    }
}

#[derive(Default)]
pub struct FreeRomsManager {
    queue: DownloadQueue<FreeRom>,
}

impl FreeRomsManager {
    pub fn is_running(&self) -> bool {
        self.queue.is_running()
    }

    pub fn state(&self, rom: FreeRom) -> Option<&DownloadState> {
        self.queue.state(rom)
    }

    pub fn start(&mut self, folder: &Path, roms: impl IntoIterator<Item = FreeRom>) {
        for rom in roms {
            let folder = folder.to_path_buf();
            self.queue.add(rom, move |progress| {
                let path = install(rom, &folder, |partial| {
                    let url = rom.url();
                    let total = version_manager::http_content_length(&url);
                    version_manager::download_file(&url, partial, total, &mut |done, total| {
                        progress(DownloadProgress {
                            step: crate::trf!("Downloading {}", rom.title),
                            downloaded: done,
                            total_bytes: total,
                        });
                    })
                })?;
                Ok((path, String::new()))
            });
        }
    }

    pub fn poll(&mut self) -> Vec<(FreeRom, PathBuf)> {
        (self.queue.poll().into_iter())
            .map(|(rom, path, _)| (rom, path))
            .collect()
    }
}

/// Put a game in the folder once it is complete. A file that the user already
/// has is never replaced.
fn install(
    rom: FreeRom,
    folder: &Path,
    download: impl FnOnce(&Path) -> Result<()>,
) -> Result<PathBuf> {
    let destination = folder.join(format!("{}.zip", rom.set));
    if rom.is_in(folder) {
        return Ok(destination);
    }
    fs::create_dir_all(folder).with_context(|| format!("Could not create {}", folder.display()))?;
    let partial = folder.join(format!(".oxmameui-rom-{}.part", unique_suffix()));
    let result = download(&partial)
        .and_then(|()| check_archive(&partial))
        .and_then(|()| {
            if rom.is_in(folder) {
                return Ok(());
            }
            media_packs::replace_file(&partial, &destination)
        });
    let _ = fs::remove_file(&partial);
    result.map(|()| destination)
}

/// Read the whole archive, which also compares its checksums: a site can answer
/// with a web page in place of the file.
fn check_archive(path: &Path) -> Result<()> {
    let read = || -> Result<usize> {
        let mut archive = zip::ZipArchive::new(File::open(path)?)?;
        for index in 0..archive.len() {
            io::copy(&mut archive.by_index(index)?, &mut io::sink())?;
        }
        Ok(archive.len())
    };
    match read() {
        Ok(files) if files > 0 => Ok(()),
        _ => bail!(
            "{}",
            crate::tr!("The MAME site did not send a valid ROM file. Try again later.")
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    const ROM: FreeRom = FreeRom::ALL[0];

    fn write_zip(path: &Path) -> Result<()> {
        let mut zip = zip::ZipWriter::new(File::create(path)?);
        zip.start_file("rom.a1", zip::write::SimpleFileOptions::default())?;
        zip.write_all(b"data")?;
        zip.finish()?;
        Ok(())
    }

    fn files(folder: &Path) -> usize {
        fs::read_dir(folder).unwrap().count()
    }

    #[test]
    fn games_come_from_the_mame_site() {
        assert_eq!(ROM.url(), "https://www.mamedev.org/roms/robby/robby.zip");
    }

    #[test]
    fn a_complete_game_is_installed_under_its_set_name() {
        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path().join("roms");
        let path = install(ROM, &folder, write_zip).unwrap();
        assert_eq!(path, folder.join("robby.zip"));
        assert!(ROM.is_in(&folder));
        assert_eq!(files(&folder), 1);
    }

    #[test]
    fn a_web_page_or_a_failure_leaves_nothing_behind() {
        let temp = tempfile::tempdir().unwrap();
        let page = |path: &Path| Ok(fs::write(path, "<html>Not found</html>")?);
        assert!(install(ROM, temp.path(), page).is_err());
        assert!(install(ROM, temp.path(), |_| bail!("offline")).is_err());
        assert_eq!(files(temp.path()), 0);
    }

    #[test]
    fn a_game_the_user_has_is_kept() {
        for name in ["robby.zip", "robby.7z"] {
            let temp = tempfile::tempdir().unwrap();
            let mine = temp.path().join(name);
            fs::write(&mine, "mine").unwrap();
            install(ROM, temp.path(), |_| panic!("downloaded")).unwrap();
            assert_eq!(fs::read(&mine).unwrap(), b"mine");
            assert_eq!(files(temp.path()), 1);
        }
    }

    #[test]
    fn a_game_copied_during_the_download_is_kept() {
        let temp = tempfile::tempdir().unwrap();
        let mine = temp.path().join("robby.zip");
        install(ROM, temp.path(), |partial| {
            fs::write(&mine, "mine")?;
            write_zip(partial)
        })
        .unwrap();
        assert_eq!(fs::read(&mine).unwrap(), b"mine");
        assert_eq!(files(temp.path()), 1);
    }
}
