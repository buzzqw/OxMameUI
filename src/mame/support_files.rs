//! Version-aware downloader for MAME support files (cheats, hiscore, history,
//! catver, command, gameinit, mameinfo).
//!
//! Each download is best-effort and independent: a missing source for one file
//! does not prevent the others from being installed and wired into the config.

use crate::mame::download_queue::{DownloadProgress, DownloadQueue, DownloadState, unique_suffix};
use crate::mame::{media_packs, version_manager};
use anyhow::{Context, Result, bail};
use std::fs::{self, File};
use std::io::{BufWriter, Read, Write};
use std::path::{Path, PathBuf};

const PROGETTO: &str = "https://www.progettosnaps.net";

/// Largest support file taken out of a downloaded archive.
const LARGEST_SUPPORT_ENTRY: u64 = 512 * 1024 * 1024;
const ANTOPISA: &str = "https://raw.githubusercontent.com/AntoPISA/MAME_SupportFiles/main";
const MAMEINFO_LIST: &str = "https://api.github.com/repos/MASHinfo/mameinfo/contents/download";
const MAMEINFO_FILES: &str = "https://raw.githubusercontent.com/MASHinfo/mameinfo/main/download";
/// Copies of Pugsy's cheat collection, whose own site refuses programs, with
/// their size. The first two are the same file; the last is an older one.
const CHEAT_PACKS: [(&str, u64, Option<&str>); 3] = [
    (
        "https://raw.githubusercontent.com/buzzqw/OxMameUI/v1.0.14/tests/cheat.7z",
        3_931_509,
        Some("fa979a25c0c9db737a75b60f4ee2ab698bf8d8c2bc1fc44a7362467ed941e7df"),
    ),
    (
        "https://media.githubusercontent.com/media/Manic-EMU/ManicEMU/13e9cffe7b69d7f4b16bef175badbb63df9aad47/System.core/Libretro/system/mame/cheat/cheat.7z",
        3_931_509,
        Some("fa979a25c0c9db737a75b60f4ee2ab698bf8d8c2bc1fc44a7362467ed941e7df"),
    ),
    (
        "https://media.githubusercontent.com/media/douglaslassance/mame-setup/72ab5002f7718baedd45952196facbd28fa691de/cheat/cheat.7z",
        3_732_950,
        None,
    ),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SupportFileKind {
    CatVer,
    History,
    Cheats,
    Hiscore,
    GameInit,
    Command,
    MameInfo,
}

impl SupportFileKind {
    pub const ALL: [Self; 7] = [
        Self::CatVer,
        Self::History,
        Self::Cheats,
        Self::Hiscore,
        Self::GameInit,
        Self::Command,
        Self::MameInfo,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::CatVer => "catver.ini",
            Self::History => "history.xml",
            Self::Cheats => "cheats",
            Self::Hiscore => "hiscore.dat",
            Self::GameInit => "gameinit.dat",
            Self::Command => "command.dat",
            Self::MameInfo => "mameinfo.dat",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::CatVer => "catver.ini",
            Self::History => "history.xml",
            Self::Cheats => crate::tr!("Cheats"),
            Self::Hiscore => "hiscore.dat",
            Self::GameInit => "gameinit.dat",
            Self::Command => "command.dat",
            Self::MameInfo => "mameinfo.dat",
        }
    }
}

/// Support files being fetched, each on its own.
#[derive(Default)]
pub struct SupportFilesManager {
    queue: DownloadQueue<SupportFileKind>,
}

impl SupportFilesManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_running(&self) -> bool {
        self.queue.is_running()
    }

    pub fn state(&self, kind: SupportFileKind) -> Option<&DownloadState> {
        self.queue.state(kind)
    }

    /// Add files to the downloads. Those already under way are left alone.
    pub fn start(
        &mut self,
        version: &str,
        kinds: impl IntoIterator<Item = SupportFileKind>,
    ) -> std::result::Result<(), String> {
        let version = parse_minor(version)
            .map(|minor| format!("0.{minor}"))
            .ok_or_else(|| {
                crate::tr!(
                    "Select a valid MAME executable first so the matching files can be chosen."
                )
                .to_string()
            })?;
        for kind in kinds {
            let version = version.clone();
            self.queue.add(kind, move |report| {
                download_kind(kind, &version, |step, downloaded, total_bytes| {
                    report(DownloadProgress {
                        step,
                        downloaded,
                        total_bytes,
                    });
                })
            });
        }
        Ok(())
    }

    /// Finished files, returned once so their paths can be configured.
    pub fn poll(&mut self) -> Vec<(SupportFileKind, PathBuf, String)> {
        self.queue.poll()
    }
}

fn parse_minor(version: &str) -> Option<u32> {
    let token = version
        .split_whitespace()
        .find(|part| part.starts_with("0."))
        .unwrap_or(version);
    let (major, rest) = token.split_once('.')?;
    if major != "0" {
        return None;
    }
    rest.split('.').next()?.parse().ok()
}

fn minor_number(version: &str) -> Option<u32> {
    parse_minor(version)
}

fn tag_number(version: &str) -> Option<String> {
    minor_number(version).map(|minor| format!("{minor:04}"))
}

pub fn support_directory(version: &str) -> Result<PathBuf> {
    let minor = minor_number(version).context("Invalid MAME version")?;
    Ok(crate::utils::data_root()
        .context("The data directory could not be determined")?
        .join("oxmameui")
        .join("support")
        .join(minor.to_string()))
}

fn download_kind(
    kind: SupportFileKind,
    version: &str,
    mut progress: impl FnMut(String, u64, Option<u64>),
) -> Result<(PathBuf, String)> {
    let directory = support_directory(version)?;
    fs::create_dir_all(&directory)?;
    match kind {
        SupportFileKind::CatVer => {
            let destination = directory.join("catver.ini");
            let minor = minor_number(version).context("Invalid MAME version")?;
            let attempts = [
                format!("{PROGETTO}/catver/packs/pS_CatVer_{minor}.zip"),
                format!("{PROGETTO}/support/packs/pS_SupportFiles_{minor}.zip"),
                format!("{PROGETTO}/support/packs/_old/pS_SupportFiles_{minor}.zip"),
            ];
            let mut last_error = None;
            for url in attempts {
                match download_zip_entry(
                    &url,
                    |name| entry_named(name, "catver.ini"),
                    &destination,
                    &mut progress,
                    crate::tr!("Downloading CatVer"),
                ) {
                    Ok(()) => {
                        return Ok((
                            destination,
                            crate::tr!("Version-matched CatVer pack").to_string(),
                        ));
                    }
                    Err(error) => last_error = Some(error),
                }
            }
            download_raw(
                &format!("{ANTOPISA}/catver.ini/catver.ini"),
                &destination,
                &mut progress,
                crate::tr!("Downloading CatVer"),
            )?;
            let _ = last_error;
            Ok((
                destination,
                crate::tr!("Latest CatVer from the MAME Support Files repository").to_string(),
            ))
        }
        SupportFileKind::History => {
            let destination = directory.join("history.xml");
            let minor = minor_number(version).context("Invalid MAME version")?;
            let url = format!("https://www.arcade-history.com/dats/history{minor}.zip");
            download_zip_entry(
                &url,
                |name| entry_named(name, "history.xml"),
                &destination,
                &mut progress,
                crate::tr!("Downloading history.xml"),
            )?;
            Ok((destination, crate::trf!("Gaming History {} pack", minor)))
        }
        SupportFileKind::Cheats => {
            // MAME reads the packed collection. Not in the old `cheats` folder:
            // the loose files there would come before it.
            let destination = directory.join("cheat");
            download_cheats(&CHEAT_PACKS, &destination, &mut progress)?;
            Ok((
                destination,
                crate::tr!("Pugsy's cheat collection").to_string(),
            ))
        }
        SupportFileKind::Hiscore => {
            let destination = directory.join("hiscore.dat");
            let tag = tag_number(version).context("Invalid MAME version")?;
            let url = format!(
                "https://raw.githubusercontent.com/mamedev/mame/mame{tag}/plugins/hiscore/hiscore.dat"
            );
            download_raw(
                &url,
                &destination,
                &mut progress,
                crate::tr!("Downloading hiscore.dat"),
            )?;
            Ok((
                destination,
                crate::trf!("Official MAME {} hiscore.dat", version),
            ))
        }
        SupportFileKind::GameInit => {
            let destination = directory.join("gameinit.dat");
            let minor = minor_number(version).context("Invalid MAME version")?;
            let url = format!("{PROGETTO}/support/packs/pS_SupportFiles_{minor}.zip");
            let mut progress_for_pack = |step: String, bytes, total| {
                progress(step, bytes, total);
            };
            if download_zip_entry(
                &url,
                |name| entry_named(name, "gameinit.dat"),
                &destination,
                &mut progress_for_pack,
                crate::tr!("Downloading gameinit.dat"),
            )
            .is_ok()
            {
                return Ok((
                    destination,
                    crate::trf!("Support pack {} gameinit.dat", minor),
                ));
            }
            download_raw(
                &format!("{ANTOPISA}/gameinit.dat/gameinit.dat"),
                &destination,
                &mut progress,
                crate::tr!("Downloading gameinit.dat"),
            )?;
            Ok((
                destination,
                crate::tr!("Latest gameinit.dat from MAME Support Files").to_string(),
            ))
        }
        SupportFileKind::Command => {
            let destination = directory.join("command.dat");
            download_raw(
                &format!("{ANTOPISA}/command.dat/command.dat"),
                &destination,
                &mut progress,
                crate::tr!("Downloading command.dat"),
            )?;
            Ok((
                destination,
                crate::tr!("Latest command.dat from MAME Support Files").to_string(),
            ))
        }
        SupportFileKind::MameInfo => {
            let destination = directory.join("mameinfo.dat");
            let minor = minor_number(version).context("Invalid MAME version")?;
            let error = match download_mameinfo(minor, &destination, &mut progress) {
                Ok(pack) => {
                    return Ok((destination, crate::trf!("mameinfo.dat for MAME 0.{}", pack)));
                }
                Err(error) => error,
            };
            download_zip_entry(
                &format!("{PROGETTO}/support/packs/pS_SupportFiles_{minor}.zip"),
                |name| entry_named(name, "mameinfo.dat"),
                &destination,
                &mut progress,
                crate::tr!("Downloading mameinfo.dat"),
            )
            .map_err(|_| error)?;
            Ok((
                destination,
                crate::trf!("Support pack {} mameinfo.dat", minor),
            ))
        }
    }
}

/// Fetch mameinfo.dat from its author's repository, which keeps a few recent
/// versions. Returns the MAME version of the pack used.
fn download_mameinfo(
    minor: u32,
    destination: &Path,
    progress: &mut impl FnMut(String, u64, Option<u64>),
) -> Result<u32> {
    progress(crate::tr!("Looking for mameinfo.dat").to_string(), 0, None);
    let output = crate::utils::process::command("curl")
        .args(["-fsSL", "--retry", "2", "--max-time", "30", MAMEINFO_LIST])
        .output()
        .context("curl is required to download mameinfo.dat")?;
    if !output.status.success() {
        bail!("The list of mameinfo.dat versions on GitHub could not be read");
    }
    let list: serde_json::Value = serde_json::from_slice(&output.stdout)
        .context("GitHub returned an unreadable list of mameinfo.dat versions")?;
    let names = list
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|entry| entry.get("name")?.as_str());
    let (pack, name) =
        closest_mameinfo(names, minor).context("No mameinfo.dat pack is published right now")?;

    // The ZIP only wraps a 7z that holds the file.
    let folder = destination.with_file_name(format!("mameinfo-{}", unique_suffix()));
    if let Some(parent) = folder.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::create_dir_all(&folder)?;
    let result = (|| -> Result<()> {
        let nested = folder.join("mameinfo.7z");
        download_zip_entry(
            &format!("{MAMEINFO_FILES}/{name}"),
            |entry| entry.to_ascii_lowercase().ends_with(".7z"),
            &nested,
            progress,
            crate::tr!("Downloading mameinfo.dat"),
        )?;
        media_packs::unpack_7z(&nested, &folder)?;
        let extracted = folder.join("mameinfo.dat");
        if !extracted.is_file() {
            bail!("The pack does not contain mameinfo.dat");
        }
        media_packs::replace_file(&extracted, destination)
    })();
    let _ = fs::remove_dir_all(&folder);
    result.map(|()| pack)
}

/// The pack nearest to a MAME version among names like `Mameinfo0289.zip`; of
/// two equally near, the newer.
fn closest_mameinfo<'a>(
    names: impl Iterator<Item = &'a str>,
    minor: u32,
) -> Option<(u32, &'a str)> {
    names
        .filter_map(|name| {
            let version = name.strip_prefix("Mameinfo")?.strip_suffix(".zip")?;
            Some((version.parse().ok()?, name))
        })
        .min_by_key(|(version, _): &(u32, _)| {
            (version.abs_diff(minor), std::cmp::Reverse(*version))
        })
}

/// Match a file entry by its basename regardless of the folder it is stored in
/// inside an archive.
fn entry_named(entry: &str, wanted: &str) -> bool {
    entry
        .rsplit(['/', '\\'])
        .next()
        .is_some_and(|file| file.eq_ignore_ascii_case(wanted))
}

/// Save the first pack that downloads whole as `cheat.7z`, the name MAME wants.
fn download_cheats(
    packs: &[(&str, u64, Option<&str>)],
    folder: &Path,
    progress: &mut impl FnMut(String, u64, Option<u64>),
) -> Result<()> {
    let partial = folder.join(format!("cheat.7z.part-{}", unique_suffix()));
    let mut last_error = None;
    for (url, size, sha256) in packs {
        let result = download_raw(url, &partial, progress, crate::tr!("Downloading cheats"))
            .and_then(|()| check_7z(&partial, *size))
            .and_then(|()| {
                if let Some(expected) = sha256 {
                    crate::utils::hash::verify_sha256(&partial, expected)?;
                }
                Ok(())
            })
            .and_then(|()| media_packs::replace_file(&partial, &folder.join("cheat.7z")));
        match result {
            Ok(()) => return Ok(()),
            Err(error) => last_error = Some(error),
        }
        let _ = fs::remove_file(&partial);
    }
    Err(last_error.context("No cheat pack is known")?)
}

fn check_7z(path: &Path, size: u64) -> Result<()> {
    let mut magic = [0u8; 6];
    let mut file = File::open(path)?;
    if file.metadata()?.len() != size
        || file.read_exact(&mut magic).is_err()
        || magic != *b"7z\xbc\xaf\x27\x1c"
    {
        bail!("The downloaded cheat pack is not the expected file");
    }
    Ok(())
}

fn download_raw(
    url: &str,
    destination: &Path,
    progress: &mut impl FnMut(String, u64, Option<u64>),
    step: &str,
) -> Result<()> {
    if let Some(parent) = destination.parent() {
        fs::create_dir_all(parent)?;
    }
    let partial = destination.with_extension(format!(
        "{}.part-{}",
        destination
            .extension()
            .and_then(|ext| ext.to_str())
            .unwrap_or("download"),
        unique_suffix()
    ));
    let total = version_manager::http_content_length(url);
    let mut callback = |bytes, total_bytes| progress(step.to_string(), bytes, total_bytes);
    if let Err(error) = version_manager::download_file(url, &partial, total, &mut callback) {
        let _ = fs::remove_file(&partial);
        return Err(error);
    }
    if fs::metadata(&partial).map(|meta| meta.len()).unwrap_or(0) == 0 {
        let _ = fs::remove_file(&partial);
        bail!("Downloaded file from {url} was empty");
    }
    if let Err(error) = media_packs::replace_file(&partial, destination) {
        let _ = fs::remove_file(&partial);
        return Err(error);
    }
    Ok(())
}

fn download_zip_entry(
    url: &str,
    matches: impl Fn(&str) -> bool,
    destination: &Path,
    progress: &mut impl FnMut(String, u64, Option<u64>),
    step: &str,
) -> Result<()> {
    let directory = destination
        .parent()
        .context("Support file has no parent directory")?;
    fs::create_dir_all(directory)?;
    let archive = directory.join(format!("download-{}.zip.part", unique_suffix()));
    let total = version_manager::http_content_length(url);
    let mut callback = |bytes, total_bytes| progress(step.to_string(), bytes, total_bytes);
    if let Err(error) = version_manager::download_file(url, &archive, total, &mut callback) {
        let _ = fs::remove_file(&archive);
        return Err(error);
    }
    let result = extract_entry_from_zip(&archive, destination, matches);
    let _ = fs::remove_file(&archive);
    result
}

fn extract_entry_from_zip(
    archive: &Path,
    destination: &Path,
    matches: impl Fn(&str) -> bool,
) -> Result<()> {
    let file =
        File::open(archive).with_context(|| format!("Could not open {}", archive.display()))?;
    let mut zip = zip::ZipArchive::new(file)
        .with_context(|| format!("{} is not a valid ZIP archive", archive.display()))?;
    let mut found = None;
    for index in 0..zip.len() {
        let entry = zip.by_index(index)?;
        if entry.is_dir() {
            continue;
        }
        let name = entry.name().unwrap_or_default().to_string();
        if matches(&name) {
            found = Some(index);
            break;
        }
    }
    let index = found.ok_or_else(|| {
        anyhow::anyhow!("The requested file was not found in {}", archive.display())
    })?;
    let entry = zip.by_index(index)?;
    if entry.size() > LARGEST_SUPPORT_ENTRY {
        bail!(
            "{} contains a file larger than {} MB",
            archive.display(),
            LARGEST_SUPPORT_ENTRY / (1024 * 1024)
        );
    }
    let partial = destination.with_extension(format!(
        "{}.part-{}",
        destination
            .extension()
            .and_then(|ext| ext.to_str())
            .unwrap_or("download"),
        unique_suffix()
    ));
    let mut output = BufWriter::new(File::create(&partial)?);
    let copy_result = (|| -> Result<()> {
        let copied = std::io::copy(&mut entry.take(LARGEST_SUPPORT_ENTRY + 1), &mut output)?;
        if copied > LARGEST_SUPPORT_ENTRY {
            bail!("Archive entry is larger than the allowed size");
        }
        output.flush()?;
        Ok(())
    })();
    drop(output);
    if let Err(error) = copy_result {
        let _ = fs::remove_file(&partial);
        return Err(error);
    }
    if let Err(error) = media_packs::replace_file(&partial, destination) {
        let _ = fs::remove_file(&partial);
        return Err(error);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn write_catver_pack(path: &Path) {
        let mut writer = zip::ZipWriter::new(File::create(path).unwrap());
        writer
            .start_file(
                "CatVer/catver.ini",
                zip::write::SimpleFileOptions::default(),
            )
            .unwrap();
        writer.write_all(b"[Category]\npacman=Maze").unwrap();
        writer
            .start_file("readme.txt", zip::write::SimpleFileOptions::default())
            .unwrap();
        writer.write_all(b"hello").unwrap();
        writer.finish().unwrap();
    }

    #[test]
    fn version_helpers_parse_full_labels_and_release_tags() {
        assert_eq!(parse_minor("0.289 (mame0289-dirty)"), Some(289));
        assert_eq!(parse_minor("0.288"), Some(288));
        assert_eq!(tag_number("0.258"), Some("0258".to_string()));
        assert_eq!(parse_minor("unknown"), None);
        assert_eq!(parse_minor("1.289"), None);
        assert_eq!(parse_minor("0."), None);
    }

    #[test]
    fn closest_mameinfo_chooses_nearest_pack_and_prefers_newer_on_ties() {
        let names = [
            "Mameinfo + MAMEUI-inifiles-0290GIT (4th Dec).7z",
            "Mameinfo0287.zip",
            "Mameinfo0289.zip",
            "PCB-infos0153.zip",
        ];
        let pick = |minor| closest_mameinfo(names.into_iter(), minor);
        assert_eq!(pick(289), Some((289, "Mameinfo0289.zip")));
        assert_eq!(pick(288), Some((289, "Mameinfo0289.zip")));
        assert_eq!(pick(258), Some((287, "Mameinfo0287.zip")));
        assert_eq!(pick(291), Some((289, "Mameinfo0289.zip")));
        assert_eq!(closest_mameinfo([].into_iter(), 289), None);
    }

    #[test]
    #[ignore = "downloads from GitHub"]
    fn mameinfo_can_be_downloaded() {
        let dir = tempfile::tempdir().unwrap();
        let destination = dir.path().join("mameinfo.dat");
        download_mameinfo(289, &destination, &mut |_, _, _| {}).unwrap();
        assert!(fs::metadata(&destination).unwrap().len() > 1_000_000);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn extracting_a_zip_entry_matches_the_basename_and_keeps_only_that_file() {
        let dir = tempfile::tempdir().unwrap();
        let archive = dir.path().join("pack.zip");
        write_catver_pack(&archive);
        let destination = dir.path().join("catver.ini");

        extract_entry_from_zip(&archive, &destination, |name| {
            entry_named(name, "catver.ini")
        })
        .unwrap();

        assert_eq!(
            fs::read_to_string(&destination).unwrap(),
            "[Category]\npacman=Maze"
        );
        assert!(!dir.path().join("readme.txt").exists());
    }

    #[test]
    fn cheats_come_from_the_first_pack_that_is_whole() {
        let dir = tempfile::tempdir().unwrap();
        let file = |name: &str, content: &[u8]| {
            let path = dir.path().join(name);
            fs::write(&path, content).unwrap();
            format!("file://{}", path.display())
        };
        let page = file("page", b"<html>not found</html>");
        let short = file("short", b"7z\xbc\xaf\x27\x1c");
        let good = file("good", b"7z\xbc\xaf\x27\x1cdata");
        let folder = dir.path().join("cheat");
        let packs = [
            (page.as_str(), 22, None),
            (short.as_str(), 10, None),
            (good.as_str(), 10, None),
        ];

        assert!(download_cheats(&packs[..2], &folder, &mut |_, _, _| {}).is_err());
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 0);

        download_cheats(&packs, &folder, &mut |_, _, _| {}).unwrap();
        assert!(
            fs::read(folder.join("cheat.7z"))
                .unwrap()
                .ends_with(b"data")
        );
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
    }

    #[test]
    #[ignore = "downloads from GitHub"]
    fn cheats_can_be_downloaded_also_without_the_first_address() {
        // The first one answers only while the repository is public.
        for packs in [&CHEAT_PACKS[..], &CHEAT_PACKS[1..2], &CHEAT_PACKS[2..]] {
            let dir = tempfile::tempdir().unwrap();
            download_cheats(packs, dir.path(), &mut |_, _, _| {}).unwrap();
            assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
        }
    }

    #[test]
    fn download_raw_replaces_existing_files_and_cleans_up_failed_or_empty_downloads() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("source.dat");
        fs::write(&source, b"fresh").unwrap();
        let destination = dir.path().join("nested").join("target.dat");
        fs::create_dir_all(destination.parent().unwrap()).unwrap();
        fs::write(&destination, b"old").unwrap();

        let url = format!("file://{}", source.display());
        download_raw(&url, &destination, &mut |_, _, _| {}, "Downloading").unwrap();
        assert_eq!(fs::read(&destination).unwrap(), b"fresh");

        let empty = dir.path().join("empty.dat");
        fs::write(&empty, b"").unwrap();
        let empty_url = format!("file://{}", empty.display());
        let empty_target = dir.path().join("empty-target.dat");
        assert!(download_raw(&empty_url, &empty_target, &mut |_, _, _| {}, "Downloading").is_err());
        assert!(!empty_target.exists());

        let missing_url = format!("file://{}", dir.path().join("missing.dat").display());
        let missing_target = dir.path().join("missing-target.dat");
        assert!(
            download_raw(
                &missing_url,
                &missing_target,
                &mut |_, _, _| {},
                "Downloading"
            )
            .is_err()
        );
        assert!(!missing_target.exists());
        let leftovers: Vec<_> = fs::read_dir(dir.path().join("nested"))
            .unwrap()
            .filter_map(Result::ok)
            .filter(|entry| entry.file_name().to_string_lossy().contains(".part-"))
            .collect();
        assert!(leftovers.is_empty());
    }
}
