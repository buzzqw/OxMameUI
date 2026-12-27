//! Checks which MAME release best matches the user's arcade ROM collection.
//!
//! For each candidate release the official `mameXXXXlx.zip` data package is
//! downloaded (and cached). The XML gives the required non-BIOS, non-merged ROM
//! CRC32s for every machine. Those checksums are compared with the entries in
//! each ZIP of the configured ROM folders. A release scores better when more
//! sets are complete and more expected ROMs are present.

use crate::mame::download_queue::unique_suffix;
use crate::mame::version_manager;
use crate::models::AppConfig;
use anyhow::{Context, Result, bail};
use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct VersionCompatibility {
    pub version: String,
    /// User ZIPs that exist in this MAME version and expect at least one ROM.
    pub checked_sets: usize,
    pub full_matches: usize,
    pub partial_matches: usize,
    pub matched_roms: usize,
    pub expected_roms: usize,
    pub missing_roms: usize,
    /// User ZIPs not present in this release (or requiring no direct ROMs).
    pub unknown_sets: usize,
    pub match_percent: f32,
}

impl VersionCompatibility {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetIssue {
    pub set: String,
    pub matched: usize,
    pub expected: usize,
    pub missing: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub enum RomCheckProgress {
    Scanning,
    Downloading {
        version: String,
        index: usize,
        total: usize,
        downloaded: u64,
        total_bytes: Option<u64>,
    },
    Parsing {
        version: String,
        index: usize,
        total: usize,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum RomCheckStatus {
    Idle,
    Running,
    Done,
    Failed(String),
}

enum CheckMessage {
    Progress(RomCheckProgress),
    Result(VersionCompatibility, Vec<SetIssue>),
    Finished,
    Failed(String),
}

/// Persistent UI state and background worker for the ROM set check.
pub struct RomSetCheckManager {
    pub status: RomCheckStatus,
    pub progress: Option<RomCheckProgress>,
    pub results: Vec<VersionCompatibility>,
    pub details: HashMap<String, Vec<SetIssue>>,
    pub detail_version: Option<String>,
    pub total_zips: usize,
    pub candidate_count: usize,
    rx: Option<Receiver<CheckMessage>>,
}

impl Default for RomSetCheckManager {
    fn default() -> Self {
        Self::new()
    }
}

impl RomSetCheckManager {
    pub fn new() -> Self {
        Self {
            status: RomCheckStatus::Idle,
            progress: None,
            results: Vec::new(),
            details: HashMap::new(),
            detail_version: None,
            total_zips: 0,
            candidate_count: 8,
            rx: None,
        }
    }

    pub fn is_running(&self) -> bool {
        matches!(self.status, RomCheckStatus::Running)
    }

    pub fn start(
        &mut self,
        config: &AppConfig,
        versions: Vec<String>,
    ) -> std::result::Result<(), String> {
        if self.is_running() {
            return Err(crate::tr!("A ROM set check is already running.").to_string());
        }
        if versions.is_empty() {
            return Err(
                crate::tr!("No MAME versions are available to compare against.").to_string(),
            );
        }
        self.results.clear();
        self.details.clear();
        self.detail_version = None;
        self.total_zips = 0;
        self.progress = Some(RomCheckProgress::Scanning);
        self.status = RomCheckStatus::Running;
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        let config = config.clone();
        let spawned = std::thread::Builder::new()
            .name("romset-version-check".to_string())
            .spawn(move || {
                if let Err(error) = run_check(&config, &versions, &tx) {
                    let _ = tx.send(CheckMessage::Failed(format!("{error:#}")));
                }
            });
        if let Err(error) = spawned {
            self.rx = None;
            self.status =
                RomCheckStatus::Failed(crate::trf!("Could not start the ROM set check: {}", error));
            self.progress = None;
            return Err(crate::trf!("Could not start the ROM set check: {}", error));
        }
        Ok(())
    }

    pub fn poll(&mut self) {
        let Some(rx) = &self.rx else {
            return;
        };
        let mut finished = false;
        loop {
            match rx.try_recv() {
                Ok(CheckMessage::Progress(progress)) => {
                    self.progress = Some(progress);
                }
                Ok(CheckMessage::Result(result, issues)) => {
                    self.details.insert(result.version.clone(), issues);
                    self.results.push(result);
                    sort_results(&mut self.results);
                    if self.detail_version.is_none()
                        || !self
                            .results
                            .iter()
                            .any(|item| Some(&item.version) == self.detail_version.as_ref())
                    {
                        self.detail_version = self.results.first().map(|item| item.version.clone());
                    }
                }
                Ok(CheckMessage::Finished) => {
                    self.status = RomCheckStatus::Done;
                    self.progress = None;
                    finished = true;
                    break;
                }
                Ok(CheckMessage::Failed(error)) => {
                    self.status = RomCheckStatus::Failed(error);
                    self.progress = None;
                    finished = true;
                    break;
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    if self.is_running() {
                        self.status = RomCheckStatus::Failed(
                            crate::tr!("The ROM set check stopped unexpectedly.").to_string(),
                        );
                    }
                    self.progress = None;
                    finished = true;
                    break;
                }
            }
        }
        if finished {
            self.rx = None;
        }
    }
}

/// Best result first: more completely matched sets, then more matched ROMs,
/// then fewer missing ROMs and a higher match percentage.
pub fn sort_results(results: &mut [VersionCompatibility]) {
    results.sort_by(|left, right| {
        right
            .full_matches
            .cmp(&left.full_matches)
            .then_with(|| right.matched_roms.cmp(&left.matched_roms))
            .then_with(|| left.missing_roms.cmp(&right.missing_roms))
            .then_with(|| right.match_percent.total_cmp(&left.match_percent))
            .then_with(|| right.version.cmp(&left.version))
    });
}

fn run_check(
    config: &AppConfig,
    versions: &[String],
    tx: &mpsc::Sender<CheckMessage>,
) -> Result<()> {
    let _ = tx.send(CheckMessage::Progress(RomCheckProgress::Scanning));
    let user_zips = read_user_zips(config)?;
    if user_zips.is_empty() {
        bail!("No ROM .zip files were found in the configured ROM directories");
    }

    let xml_dir = xml_cache_dir()?;
    let index_dir = index_cache_dir()?;
    fs::create_dir_all(&xml_dir)?;
    fs::create_dir_all(&index_dir)?;
    let total = versions.len();

    for (position, version) in versions.iter().enumerate() {
        let version = version.trim().trim_start_matches('0').to_string();
        let version = if version.starts_with('.') {
            format!("0{version}")
        } else {
            version
        };
        let index = load_or_build_index(
            &version,
            &xml_dir,
            &index_dir,
            |downloaded, total_bytes| {
                let _ = tx.send(CheckMessage::Progress(RomCheckProgress::Downloading {
                    version: version.clone(),
                    index: position + 1,
                    total,
                    downloaded,
                    total_bytes,
                }));
            },
            || {
                let _ = tx.send(CheckMessage::Progress(RomCheckProgress::Parsing {
                    version: version.clone(),
                    index: position + 1,
                    total,
                }));
            },
        )
        .with_context(|| format!("Could not prepare MAME {version} data"))?;
        let (compatibility, issues) = score_against_index(&version, &index, &user_zips);
        let _ = tx.send(CheckMessage::Result(compatibility, issues));
    }
    let _ = tx.send(CheckMessage::Finished);
    Ok(())
}

/// Read each `.zip` in the ROM folders and remember the CRC32 stored for each
/// entry. Reading the central directory is fast; no file is decompressed.
pub fn read_user_zips(config: &AppConfig) -> Result<HashMap<String, HashSet<u32>>> {
    let mut directories: Vec<PathBuf> = Vec::new();
    for path in config.rom_paths.iter().chain(config.rom_dirs.iter()) {
        if path.is_dir() && !directories.contains(path) {
            directories.push(path.clone());
        }
    }

    let mut zips: HashMap<String, HashSet<u32>> = HashMap::new();
    for directory in directories {
        let entries = match fs::read_dir(&directory) {
            Ok(entries) => entries,
            Err(_) => continue,
        };
        let mut paths: Vec<PathBuf> = entries
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .collect();
        paths.sort();
        for path in paths {
            if !path.is_file()
                || !path
                    .extension()
                    .and_then(|extension| extension.to_str())
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("zip"))
            {
                continue;
            }
            let Some(name) = path.file_stem().and_then(|stem| stem.to_str()) else {
                continue;
            };
            let key = name.to_lowercase();
            if zips.contains_key(&key) {
                continue;
            }
            let Ok(file) = File::open(&path) else {
                continue;
            };
            let Ok(mut archive) = zip::ZipArchive::new(file) else {
                continue;
            };
            let mut crcs = HashSet::new();
            for index in 0..archive.len() {
                if let Ok(entry) = archive.by_index_raw(index)
                    && !entry.is_dir()
                {
                    crcs.insert(entry.crc32());
                }
            }
            zips.insert(key, crcs);
        }
    }
    Ok(zips)
}

fn score_against_index(
    version: &str,
    index: &HashMap<String, Vec<u32>>,
    user_zips: &HashMap<String, HashSet<u32>>,
) -> (VersionCompatibility, Vec<SetIssue>) {
    let mut checked_sets = 0;
    let mut full_matches = 0;
    let mut partial_matches = 0;
    let mut matched_roms = 0;
    let mut expected_roms = 0;
    let mut issues = Vec::new();

    for (name, actual) in user_zips {
        let Some(expected_values) = index.get(name) else {
            continue;
        };
        let expected: HashSet<u32> = expected_values.iter().copied().collect();
        if expected.is_empty() {
            continue;
        }
        checked_sets += 1;
        expected_roms += expected.len();
        let matched = expected.intersection(actual).count();
        matched_roms += matched;
        if matched == expected.len() {
            full_matches += 1;
        } else {
            if matched > 0 {
                partial_matches += 1;
            }
            issues.push(SetIssue {
                set: name.clone(),
                matched,
                expected: expected.len(),
                missing: expected.len().saturating_sub(matched),
            });
        }
    }
    issues.sort_by(|left, right| {
        right
            .missing
            .cmp(&left.missing)
            .then_with(|| left.set.cmp(&right.set))
    });

    let missing_roms = expected_roms.saturating_sub(matched_roms);
    let match_percent = if expected_roms > 0 {
        matched_roms as f32 * 100.0 / expected_roms as f32
    } else {
        0.0
    };
    (
        VersionCompatibility {
            version: version.to_string(),
            checked_sets,
            full_matches,
            partial_matches,
            matched_roms,
            expected_roms,
            missing_roms,
            unknown_sets: user_zips.len().saturating_sub(checked_sets),
            match_percent,
        },
        issues,
    )
}

fn xml_cache_dir() -> Result<PathBuf> {
    Ok(crate::utils::data_root()
        .context("The data directory could not be determined")?
        .join("oxmameui")
        .join("mame-versions")
        .join("xml"))
}

fn index_cache_dir() -> Result<PathBuf> {
    Ok(crate::utils::data_root()
        .context("The data directory could not be determined")?
        .join("oxmameui")
        .join("mame-versions")
        .join("index"))
}

fn release_tag(version: &str) -> Result<String> {
    let mut parts = version.split('.');
    let major = parts.next();
    let minor = parts.next();
    if major != Some("0") || parts.next().is_some() {
        bail!("Invalid MAME version '{version}'");
    }
    let minor = minor
        .and_then(|part| part.parse::<u32>().ok())
        .with_context(|| format!("Invalid MAME version '{version}'"))?;
    Ok(format!("{minor:04}"))
}

pub fn xml_zip_path_in(directory: &Path, version: &str) -> Result<PathBuf> {
    Ok(directory.join(format!("mame{}lx.zip", release_tag(version)?)))
}

pub fn index_path_in(directory: &Path, version: &str) -> Result<PathBuf> {
    Ok(directory.join(format!("mame{}.romsets.json", release_tag(version)?)))
}

pub fn xml_url(version: &str) -> Result<String> {
    let tag = release_tag(version)?;
    Ok(format!(
        "https://github.com/mamedev/mame/releases/download/mame{tag}/mame{tag}lx.zip"
    ))
}

fn load_or_build_index(
    version: &str,
    xml_dir: &Path,
    index_dir: &Path,
    mut progress: impl FnMut(u64, Option<u64>),
    mut before_parse: impl FnMut(),
) -> Result<HashMap<String, Vec<u32>>> {
    let index_path = index_path_in(index_dir, version)?;
    if let Ok(file) = File::open(&index_path)
        && let Ok(index) =
            serde_json::from_reader::<_, HashMap<String, Vec<u32>>>(BufReader::new(file))
        && !index.is_empty()
    {
        return Ok(index);
    }

    let zip_path = xml_zip_path_in(xml_dir, version)?;
    let valid_cached = File::open(&zip_path)
        .ok()
        .and_then(|file| zip::ZipArchive::new(file).ok())
        .is_some_and(|archive| !archive.is_empty());
    let index = if valid_cached {
        before_parse();
        match parse_xml_index(&zip_path) {
            Ok(index) if !index.is_empty() => index,
            _ => {
                let _ = fs::remove_file(&zip_path);
                download_and_parse_xml(&zip_path, version, &mut progress, &mut before_parse)?
            }
        }
    } else {
        download_and_parse_xml(&zip_path, version, &mut progress, &mut before_parse)?
    };
    if let Some(parent) = index_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let partial = index_path.with_extension(format!("json.part-{}", unique_suffix()));
    let write_result = (|| -> Result<()> {
        let file = File::create(&partial)?;
        let mut writer = BufWriter::new(file);
        serde_json::to_writer(&mut writer, &index)?;
        writer.flush()?;
        writer.get_ref().sync_all()?;
        crate::mame::media_packs::replace_file(&partial, &index_path)?;
        Ok(())
    })();
    if write_result.is_err() {
        let _ = fs::remove_file(&partial);
    }
    Ok(index)
}

fn download_and_parse_xml(
    zip_path: &Path,
    version: &str,
    progress: &mut impl FnMut(u64, Option<u64>),
    before_parse: &mut impl FnMut(),
) -> Result<HashMap<String, Vec<u32>>> {
    if let Some(parent) = zip_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let partial = zip_path.with_extension(format!("zip.part-{}", unique_suffix()));
    let url = xml_url(version)?;
    let total = version_manager::http_content_length(&url);
    progress(0, total);
    if let Err(error) = version_manager::download_file(&url, &partial, total, progress) {
        let _ = fs::remove_file(&partial);
        return Err(error);
    }
    if let Err(error) = crate::mame::media_packs::replace_file(&partial, zip_path) {
        let _ = fs::remove_file(&partial);
        return Err(error);
    }
    before_parse();
    let parsed = parse_xml_index(zip_path)
        .with_context(|| format!("Could not read the MAME {version} XML data"));
    match parsed {
        Ok(index) if !index.is_empty() => Ok(index),
        Ok(_) => {
            let _ = fs::remove_file(zip_path);
            bail!("The MAME {version} XML data contains no ROM definitions");
        }
        Err(error) => {
            let _ = fs::remove_file(zip_path);
            Err(error)
        }
    }
}

/// Parse the official MAME XML data and return the required direct ROM CRC32s
/// for every machine. BIOS ROMs (`bios=`) and parent ROMs (`merge=`) are
/// provided by their own sets, so they are excluded here; nodump and optional
/// entries are not required for a working set.
pub fn parse_xml_index(zip_path: &Path) -> Result<HashMap<String, Vec<u32>>> {
    let file =
        File::open(zip_path).with_context(|| format!("Could not open {}", zip_path.display()))?;
    let mut archive = zip::ZipArchive::new(file)
        .with_context(|| format!("{} is not a valid ZIP archive", zip_path.display()))?;
    let xml_index = (0..archive.len())
        .find(|index| {
            archive.by_index_raw(*index).ok().is_some_and(|entry| {
                !entry.is_dir()
                    && entry.name().ok().is_some_and(|name| {
                        name.rsplit_once('.')
                            .is_some_and(|(_, extension)| extension.eq_ignore_ascii_case("xml"))
                    })
            })
        })
        .ok_or_else(|| anyhow::anyhow!("No XML file inside {}", zip_path.display()))?;
    let xml_file = archive.by_index(xml_index)?;
    let mut reader = Reader::from_reader(BufReader::with_capacity(256 * 1024, xml_file));
    reader.config_mut().trim_text(false);

    let mut index: HashMap<String, Vec<u32>> = HashMap::new();
    let mut current_name: Option<String> = None;
    let mut current_crcs: HashSet<u32> = HashSet::new();
    let mut buffer = Vec::with_capacity(64 * 1024);

    loop {
        let event = reader.read_event_into(&mut buffer)?;
        match event {
            Event::Start(ref element) if element.name().as_ref() == b"machine" => {
                current_name = xml_attr(element, b"name").map(|name| name.to_lowercase());
                current_crcs.clear();
            }
            Event::Empty(ref element) if element.name().as_ref() == b"rom" => {
                if current_name.is_some()
                    && let Some(crc) = expected_rom_crc(element)
                {
                    current_crcs.insert(crc);
                }
            }
            Event::Start(ref element) if element.name().as_ref() == b"rom" => {
                if current_name.is_some()
                    && let Some(crc) = expected_rom_crc(element)
                {
                    current_crcs.insert(crc);
                }
            }
            Event::End(ref element) if element.name().as_ref() == b"machine" => {
                if let Some(name) = current_name.take()
                    && !current_crcs.is_empty()
                {
                    let mut crcs: Vec<u32> = current_crcs.iter().copied().collect();
                    crcs.sort_unstable();
                    index.insert(name, crcs);
                }
                current_crcs.clear();
            }
            Event::Eof => break,
            _ => {}
        }
        buffer.clear();
    }
    Ok(index)
}

fn xml_attr(element: &BytesStart<'_>, key: &[u8]) -> Option<String> {
    element
        .attributes()
        .with_checks(false)
        .filter_map(|attribute| attribute.ok())
        .find(|attribute| attribute.key.as_ref() == key)
        .map(|attribute| String::from_utf8_lossy(attribute.value.as_ref()).into_owned())
}

fn expected_rom_crc(element: &BytesStart<'_>) -> Option<u32> {
    let mut crc = None;
    let mut skipped = false;
    for attribute in element.attributes().with_checks(false) {
        let Ok(attribute) = attribute else {
            continue;
        };
        let key = attribute.key.as_ref();
        let value = attribute.value.as_ref();
        match key {
            b"crc" => {
                crc = std::str::from_utf8(value)
                    .ok()
                    .and_then(|text| u32::from_str_radix(text.trim(), 16).ok());
            }
            b"status" if value.eq_ignore_ascii_case(b"nodump") => skipped = true,
            b"optional" if value.eq_ignore_ascii_case(b"yes") => skipped = true,
            // BIOS ROMs live in the BIOS set (e.g. neogeo.zip); merged ROMs
            // live in the parent set. Neither is expected in this set's zip.
            b"bios" | b"merge" => skipped = true,
            _ => {}
        }
    }
    (!skipped).then_some(crc).flatten()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn scoring_separates_complete_partial_and_unknown_sets() {
        let (index, user) = scoring_fixture();

        let (score, issues) = score_against_index("0.289", &index, &user);

        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].set, "galaga");
        assert_eq!(issues[0].matched, 1);
        assert_eq!(issues[0].expected, 2);
        assert_eq!(issues[0].missing, 1);
        assert_eq!(score.checked_sets, 2);
        assert_eq!(score.full_matches, 1);
        assert_eq!(score.partial_matches, 1);
        assert_eq!(score.matched_roms, 3);
        assert_eq!(score.expected_roms, 4);
        assert_eq!(score.missing_roms, 1);
        assert_eq!(score.unknown_sets, 1);
        assert!((score.match_percent - 75.0).abs() < 0.001);
        assert!(score.full_matches < score.checked_sets);
    }

    fn write_xml_archive(path: &Path, xml: &str) {
        let mut writer = zip::ZipWriter::new(File::create(path).unwrap());
        writer
            .start_file("mame9999.xml", zip::write::SimpleFileOptions::default())
            .unwrap();
        writer.write_all(xml.as_bytes()).unwrap();
        writer.finish().unwrap();
    }

    fn scoring_fixture() -> (HashMap<String, Vec<u32>>, HashMap<String, HashSet<u32>>) {
        let mut index = HashMap::new();
        index.insert("pacman".to_string(), vec![1, 2]);
        index.insert("galaga".to_string(), vec![3, 4]);
        index.insert("ddonpach".to_string(), vec![5]);

        let mut user = HashMap::new();
        user.insert("pacman".to_string(), HashSet::from([1, 2]));
        user.insert("galaga".to_string(), HashSet::from([3, 99]));
        user.insert("unknown".to_string(), HashSet::from([1]));
        (index, user)
    }

    fn compatibility(
        version: &str,
        full_matches: usize,
        matched_roms: usize,
    ) -> VersionCompatibility {
        VersionCompatibility {
            version: version.into(),
            checked_sets: 10,
            full_matches,
            partial_matches: 0,
            matched_roms,
            expected_roms: 100,
            missing_roms: 100 - matched_roms,
            unknown_sets: 0,
            match_percent: matched_roms as f32,
        }
    }

    #[test]
    fn xml_index_skips_bios_merged_optional_and_nodump_roms() {
        let dir = tempfile::tempdir().unwrap();
        let zip = dir.path().join("data.zip");
        write_xml_archive(
            &zip,
            r#"<?xml version="1.0"?>
            <mame>
              <machine name="Game">
                <rom name="a" size="1" crc="00000001"/>
                <rom name="b" size="1" crc="00000002" optional="yes"/>
                <rom name="c" size="1" crc="00000003" status="nodump"/>
                <rom name="d" size="1" crc="00000004" merge="parent"/>
                <rom name="e" size="1" crc="00000005" bios="euro"/>
                <rom name="f" size="1" crc="00000006"/>
              </machine>
              <machine name="empty"><rom name="g" size="1" crc="00000007" optional="yes"/></machine>
            </mame>"#,
        );

        let index = parse_xml_index(&zip).unwrap();

        assert_eq!(index.len(), 1);
        assert_eq!(index.get("game").unwrap(), &vec![1, 6]);
        assert!(!index.contains_key("empty"));
    }

    #[test]
    fn xml_index_accepts_uppercase_extension_and_skips_xml_directories() {
        let dir = tempfile::tempdir().unwrap();
        let zip = dir.path().join("data.zip");
        let mut writer = zip::ZipWriter::new(File::create(&zip).unwrap());
        writer
            .start_file("folder.xml/", zip::write::SimpleFileOptions::default())
            .unwrap();
        writer
            .start_file("mame9999.XML", zip::write::SimpleFileOptions::default())
            .unwrap();
        writer
            .write_all(br#"<mame><machine name="Pacman"><rom crc="0000000a"/></machine></mame>"#)
            .unwrap();
        writer.finish().unwrap();

        let index = parse_xml_index(&zip).unwrap();

        assert_eq!(index.get("pacman").unwrap(), &vec![10]);
    }

    #[test]
    fn xml_index_reports_missing_or_malformed_xml() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("missing.zip");
        let mut writer = zip::ZipWriter::new(File::create(&missing).unwrap());
        writer
            .start_file("readme.txt", zip::write::SimpleFileOptions::default())
            .unwrap();
        writer.write_all(b"not xml").unwrap();
        writer.finish().unwrap();
        assert!(parse_xml_index(&missing).is_err());

        let malformed = dir.path().join("malformed.zip");
        write_xml_archive(&malformed, "<mame><machine></mame>");
        assert!(parse_xml_index(&malformed).is_err());
    }

    #[test]
    fn read_user_zips_collects_entry_crcs_and_deduplicates_names() {
        let dir = tempfile::tempdir().unwrap();
        let first = dir.path().join("first");
        let second = dir.path().join("second");
        fs::create_dir_all(&first).unwrap();
        fs::create_dir_all(&second).unwrap();
        let mut writer = zip::ZipWriter::new(File::create(first.join("Pacman.zip")).unwrap());
        writer
            .start_file("a.bin", zip::write::SimpleFileOptions::default())
            .unwrap();
        writer.write_all(b"abc").unwrap();
        writer
            .start_file("folder/", zip::write::SimpleFileOptions::default())
            .unwrap();
        writer.finish().unwrap();
        write_zip_fixture(&second.join("pacman.zip"), &[("other.bin", b"zzz")]);

        let config = AppConfig {
            rom_paths: vec![first, second],
            ..AppConfig::default()
        };
        let zips = read_user_zips(&config).unwrap();

        assert_eq!(zips.len(), 1);
        let crcs = zips.get("pacman").unwrap();
        assert_eq!(crcs.len(), 1);
        assert!(crcs.contains(&0x3524_41c2));
    }

    fn write_zip_fixture(path: &Path, entries: &[(&str, &[u8])]) {
        let mut writer = zip::ZipWriter::new(File::create(path).unwrap());
        for (name, bytes) in entries {
            writer
                .start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            writer.write_all(bytes).unwrap();
        }
        writer.finish().unwrap();
    }

    #[test]
    fn sorting_prefers_complete_sets_then_matched_roms_then_fewer_missing() {
        let mut results = vec![
            compatibility("0.289", 5, 90),
            compatibility("0.288", 6, 80),
            compatibility("0.287", 6, 85),
        ];

        sort_results(&mut results);

        assert_eq!(
            results
                .iter()
                .map(|row| row.version.as_str())
                .collect::<Vec<_>>(),
            ["0.287", "0.288", "0.289"]
        );
    }

    #[test]
    fn release_helpers_format_four_digit_tags_urls_and_cache_paths() {
        assert_eq!(release_tag("0.289").unwrap(), "0289");
        assert_eq!(release_tag("0.258").unwrap(), "0258");
        assert!(
            xml_url("0.289")
                .unwrap()
                .ends_with("/mame0289/mame0289lx.zip")
        );
        let directory = Path::new("/cache");
        assert_eq!(
            xml_zip_path_in(directory, "0.289").unwrap(),
            directory.join("mame0289lx.zip")
        );
        assert_eq!(
            index_path_in(directory, "0.289").unwrap(),
            directory.join("mame0289.romsets.json")
        );
        assert!(release_tag("bad").is_err());
        assert!(release_tag("1.289").is_err());
        assert!(release_tag("0.289.1").is_err());
    }
}
