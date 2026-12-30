//! Chooses and downloads standalone MAME releases for OxMameUI.
//!
//! Official MAME only publishes Windows binaries, which are used on Windows. On
//! Linux the most practical per-version binary source is the Arch Linux
//! Archive, which keeps every MAME package. A selected package is downloaded over HTTPS, extracted into
//! OxMameUI's own data folder and wrapped so its data files are found without
//! touching the system installation.

use crate::mame::download_queue::unique_suffix;
use anyhow::{Context, Result, bail};
use regex::Regex;
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::mpsc::{self, Receiver};

/// Whether MAME can be downloaded and installed from here. On Linux the MAME
/// of the distribution is used instead and the wizard shows how to install it.
pub const CAN_INSTALL_MAME: bool = cfg!(windows);

/// Where the downloaded releases come from, as told to the user.
pub const MAME_SOURCE: &str = if cfg!(windows) {
    "the official MAME releases"
} else {
    "the Arch Linux Archive"
};

/// Space a download and an installed copy take, as told to the user.
pub const MAME_SIZES: &str = if cfg!(windows) {
    "A download is about 90 MB; the installed copy takes about 580 MB per version."
} else {
    "A download is about 90–100 MB; the installed copy takes about 460 MB per version."
};

/// Where to get MAME by hand.
pub const MAME_DOWNLOAD_PAGE: &str = "https://www.mamedev.org/release.html";

const ARCHIVE_LISTING: &str = "https://archive.archlinux.org/packages/m/mame/";
const ARCHIVE_BASE: &str = "https://archive.archlinux.org/packages/m/mame/";
const GITHUB_RELEASES: &str = "https://api.github.com/repos/mamedev/mame/releases?per_page=60";
const GITHUB_DOWNLOADS: &str = "https://github.com/mamedev/mame/releases/download/";
const MIN_SUPPORTED_MINOR: u32 = 258;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveKind {
    Zstd,
    Xz,
    /// The official Windows release: a 7-Zip archive that unpacks itself.
    SelfExtracting,
}

#[derive(Debug, Clone)]
pub struct MamePackage {
    pub version: String,
    #[cfg_attr(not(test), allow(dead_code))]
    pub pkgrel: String,
    pub filename: String,
    pub url: String,
    pub kind: ArchiveKind,
    /// SHA-256 published with the release, when there is one.
    pub sha256: Option<String>,
}

#[derive(Debug, Clone)]
pub enum MameManagerStatus {
    Idle,
    LoadingVersions,
    Downloading {
        version: String,
        downloaded: u64,
        total: Option<u64>,
    },
    Extracting {
        version: String,
    },
    Installed {
        version: String,
        path: String,
    },
    Failed(String),
}

enum TaskMessage {
    Downloading {
        version: String,
    },
    Progress {
        version: String,
        downloaded: u64,
        total: Option<u64>,
    },
    Extracting {
        version: String,
    },
    Installed {
        version: String,
        path: String,
    },
    Failed(String),
}

#[derive(Debug, Clone)]
pub struct InstalledMame {
    pub version: String,
    pub path: PathBuf,
    pub size_bytes: u64,
}

/// Background state for the Settings → MAME & ROMs version downloader.
pub struct MameVersionManager {
    pub packages: Vec<MamePackage>,
    pub selected_version: Option<String>,
    pub status: MameManagerStatus,
    pub installed: Vec<InstalledMame>,
    versions_rx: Option<Receiver<std::result::Result<Vec<MamePackage>, String>>>,
    task_rx: Option<Receiver<TaskMessage>>,
    versions_requested: bool,
    installed_result: Option<(String, String)>,
    installed_scanned: bool,
    installed_rx: Option<Receiver<Vec<InstalledMame>>>,
    /// Download the newest release as soon as the list says which one it is.
    latest_wanted: bool,
}

impl Default for MameVersionManager {
    fn default() -> Self {
        Self::new()
    }
}

impl MameVersionManager {
    pub fn new() -> Self {
        Self {
            packages: Vec::new(),
            selected_version: None,
            status: MameManagerStatus::Idle,
            installed: Vec::new(),
            versions_rx: None,
            task_rx: None,
            versions_requested: false,
            installed_result: None,
            installed_scanned: false,
            installed_rx: None,
            latest_wanted: false,
        }
    }

    /// Scan OxMameUI's own version folder once, on a thread of its own, and
    /// keep the list for the UI.
    pub fn ensure_installed_scanned(&mut self) {
        if !self.installed_scanned && self.installed_rx.is_none() {
            self.refresh_installed();
        }
    }

    /// Ask for the installed copies again. The list arrives in `poll`.
    pub fn refresh_installed(&mut self) {
        self.installed_scanned = true;
        let (sender, receiver) = mpsc::channel();
        match std::thread::Builder::new()
            .name("mame-installed-scan".to_owned())
            .spawn(move || {
                let _ = sender.send(installed_versions());
            }) {
            Ok(_) => self.installed_rx = Some(receiver),
            Err(_) => self.installed_scanned = false,
        }
    }

    pub fn is_installed_scanning(&self) -> bool {
        self.installed_rx.is_some()
    }

    pub fn remove_installed(&mut self, version: &str) -> std::result::Result<(), String> {
        let root = install_root().map_err(|error| format!("{error:#}"))?;
        remove_installed_in(&root, version)?;
        self.installed.retain(|item| item.version != version);
        self.refresh_installed();
        Ok(())
    }

    pub fn is_busy(&self) -> bool {
        matches!(
            self.status,
            MameManagerStatus::LoadingVersions
                | MameManagerStatus::Downloading { .. }
                | MameManagerStatus::Extracting { .. }
        )
    }

    /// Fetch the version list the first time the MAME & ROMs page is shown.
    pub fn request_versions_if_needed(&mut self) {
        if self.packages.is_empty() && !self.versions_requested {
            self.request_versions();
        }
    }

    pub fn request_versions(&mut self) {
        if self.versions_rx.is_some() {
            return;
        }
        self.versions_requested = true;
        self.status = MameManagerStatus::LoadingVersions;
        let (tx, rx) = mpsc::channel();
        self.versions_rx = Some(rx);
        let spawned = std::thread::Builder::new()
            .name("mame-versions-fetch".to_string())
            .spawn(move || {
                let result = fetch_packages().map_err(|error| format!("{error:#}"));
                let _ = tx.send(result);
            });
        if let Err(error) = spawned {
            self.status = MameManagerStatus::Failed(crate::trf!(
                "Could not start the MAME version list download: {}",
                error
            ));
            self.versions_rx = None;
        }
    }

    /// Download and select the newest MAME, for someone who has none yet.
    pub fn download_latest(&mut self) {
        self.latest_wanted = true;
        if self.packages.is_empty() {
            self.request_versions();
        } else {
            self.start_wanted_download();
        }
    }

    fn start_wanted_download(&mut self) {
        if self.versions_rx.is_some() || !std::mem::take(&mut self.latest_wanted) {
            return;
        }
        // Without the list, the newest release this program knows will do.
        let newest =
            (self.packages.first().cloned()).or_else(|| fallback_packages().into_iter().next());
        if let Some(package) = newest
            && let Err(error) = self.start_download(&package.version)
        {
            self.status = MameManagerStatus::Failed(error);
        }
    }

    pub fn is_version_installed(&self, version: &str) -> bool {
        installed_mame_path(version).is_some()
    }

    pub fn start_download(&mut self, version: &str) -> std::result::Result<(), String> {
        if !CAN_INSTALL_MAME {
            return Err(crate::trf!("Get this version from {}", MAME_DOWNLOAD_PAGE));
        }
        if self.is_busy() {
            return Err(crate::tr!("A MAME download is already in progress.").to_string());
        }
        let package = self
            .packages
            .iter()
            .find(|package| package.version == version)
            .cloned()
            .or_else(|| {
                fallback_packages()
                    .into_iter()
                    .find(|package| package.version == version)
            })
            .ok_or_else(|| {
                crate::trf!("MAME {} is not available in the download list.", version)
            })?;

        if let Some(path) = installed_mame_path(&package.version) {
            let path = path.display().to_string();
            self.status = MameManagerStatus::Installed {
                version: package.version.clone(),
                path: path.clone(),
            };
            self.installed_result = Some((package.version, path));
            self.installed_scanned = false;
            return Ok(());
        }

        self.status = MameManagerStatus::Downloading {
            version: package.version.clone(),
            downloaded: 0,
            total: None,
        };
        let (tx, rx) = mpsc::channel();
        self.task_rx = Some(rx);
        let spawned = std::thread::Builder::new()
            .name("mame-version-install".to_string())
            .spawn(move || {
                let version = package.version.clone();
                let _ = tx.send(TaskMessage::Downloading {
                    version: version.clone(),
                });
                let result = download_and_install(
                    &package,
                    |downloaded, total| {
                        let _ = tx.send(TaskMessage::Progress {
                            version: version.clone(),
                            downloaded,
                            total,
                        });
                    },
                    |phase| {
                        if phase == InstallPhase::Extracting {
                            let _ = tx.send(TaskMessage::Extracting {
                                version: version.clone(),
                            });
                        }
                    },
                );
                match result {
                    Ok(path) => {
                        let _ = tx.send(TaskMessage::Installed {
                            version,
                            path: path.display().to_string(),
                        });
                    }
                    Err(error) => {
                        let _ = tx.send(TaskMessage::Failed(format!("{error:#}")));
                    }
                }
            });
        if let Err(error) = spawned {
            self.status = MameManagerStatus::Failed(crate::trf!(
                "Could not start the MAME download: {}",
                error
            ));
            self.task_rx = None;
        }
        Ok(())
    }

    /// Poll background work. Returns `(version, executable_path)` once when a
    /// version has just been installed or was already present locally.
    pub fn poll(&mut self) -> Option<(String, String)> {
        if let Some(rx) = &self.installed_rx {
            match rx.try_recv() {
                Ok(installed) => {
                    self.installed = installed;
                    self.installed_rx = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.installed_rx = None;
                }
            }
        }
        if let Some(rx) = &self.versions_rx {
            match rx.try_recv() {
                Ok(Ok(packages)) => {
                    if packages.is_empty() {
                        self.status = MameManagerStatus::Failed(
                            crate::tr!("No MAME versions were found.").to_string(),
                        );
                    } else {
                        self.packages = packages;
                        self.selected_version = self
                            .selected_version
                            .take()
                            .filter(|selected| {
                                self.packages
                                    .iter()
                                    .any(|package| &package.version == selected)
                            })
                            .or_else(|| {
                                self.packages.first().map(|package| package.version.clone())
                            });
                        if matches!(self.status, MameManagerStatus::LoadingVersions) {
                            self.status = MameManagerStatus::Idle;
                        }
                    }
                    self.versions_rx = None;
                }
                Ok(Err(error)) => {
                    self.status = MameManagerStatus::Failed(error);
                    self.versions_rx = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.status = MameManagerStatus::Failed(
                        crate::tr!("The version list could not be loaded.").to_string(),
                    );
                    self.versions_rx = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
            self.start_wanted_download();
        }

        if let Some(rx) = &self.task_rx {
            loop {
                match rx.try_recv() {
                    Ok(message) => match message {
                        TaskMessage::Downloading { version } => {
                            self.status = MameManagerStatus::Downloading {
                                version,
                                downloaded: 0,
                                total: None,
                            };
                        }
                        TaskMessage::Progress {
                            version,
                            downloaded,
                            total,
                        } => {
                            self.status = MameManagerStatus::Downloading {
                                version,
                                downloaded,
                                total,
                            };
                        }
                        TaskMessage::Extracting { version } => {
                            self.status = MameManagerStatus::Extracting { version };
                        }
                        TaskMessage::Installed { version, path } => {
                            self.status = MameManagerStatus::Installed {
                                version: version.clone(),
                                path: path.clone(),
                            };
                            self.installed_result = Some((version, path));
                            self.installed_scanned = false;
                            self.task_rx = None;
                            break;
                        }
                        TaskMessage::Failed(error) => {
                            self.status = MameManagerStatus::Failed(error);
                            self.task_rx = None;
                            break;
                        }
                    },
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        if self.is_busy() {
                            self.status = MameManagerStatus::Failed(
                                crate::tr!("The MAME download stopped unexpectedly.").to_string(),
                            );
                        }
                        self.task_rx = None;
                        break;
                    }
                }
            }
        }

        self.installed_result.take()
    }
}

fn install_root() -> Result<PathBuf> {
    Ok(crate::utils::data_root()
        .context("The data directory could not be determined")?
        .join("oxmameui")
        .join("mame"))
}

fn installed_mame_path(version: &str) -> Option<PathBuf> {
    let root = install_root().ok()?;
    installed_mame_path_in(&root, version)
}

fn installed_mame_path_in(root: &Path, version: &str) -> Option<PathBuf> {
    if !is_valid_version(version) {
        return None;
    }
    let folder = root.join(version);
    [folder.join("bin").join("mame"), folder.join("mame.exe")]
        .into_iter()
        .find(|path| path.is_file())
}

/// The data folders of a Windows MAME downloaded by OxMameUI, which are beside
/// the program. The Linux copies name theirs in their own start script.
pub(crate) fn downloaded_windows_folder(executable: &Path) -> Option<&Path> {
    let folder = executable.parent()?;
    let ours = folder.parent()? == install_root().ok()?;
    (ours && executable.file_name()? == "mame.exe").then_some(folder)
}

fn is_valid_version(version: &str) -> bool {
    let Some((major, minor)) = version.split_once('.') else {
        return false;
    };
    major == "0"
        && !minor.is_empty()
        && !minor.contains('.')
        && minor.bytes().all(|byte| byte.is_ascii_digit())
}

fn is_safe_filename(name: &str) -> bool {
    !name.is_empty() && name != "." && name != ".." && !name.contains(['/', '\\', '\0'])
}

fn remove_installed_in(root: &Path, version: &str) -> std::result::Result<(), String> {
    if !is_valid_version(version) {
        return Err(crate::trf!("Invalid MAME version '{}'.", version));
    }
    let target = root.join(version);
    let is_dir = fs::symlink_metadata(&target)
        .map(|metadata| metadata.file_type().is_dir())
        .unwrap_or(false);
    if !is_dir {
        return Err(crate::trf!(
            "MAME {} is not installed in OxMameUI's folder.",
            version
        ));
    }
    std::fs::remove_dir_all(&target)
        .map_err(|error| crate::trf!("Could not remove {}: {}", target.display(), error))
}

/// All standalone MAME copies downloaded by OxMameUI, newest first.
pub fn installed_versions() -> Vec<InstalledMame> {
    let Ok(root) = install_root() else {
        return Vec::new();
    };
    let Ok(entries) = fs::read_dir(&root) else {
        return Vec::new();
    };
    let mut versions = Vec::new();
    for entry in entries.filter_map(|entry| entry.ok()) {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if !file_type.is_dir() {
            continue;
        }
        let Some(version) = entry.file_name().to_str().map(str::to_string) else {
            continue;
        };
        if !is_valid_version(&version) {
            continue;
        }
        let Some(path) = installed_mame_path_in(&root, &version) else {
            continue;
        };
        let size_bytes = directory_size(&entry.path());
        versions.push(InstalledMame {
            version,
            path,
            size_bytes,
        });
    }
    versions.sort_by_key(|item| std::cmp::Reverse(version_key(&item.version)));
    versions
}

fn directory_size(path: &Path) -> u64 {
    let Ok(entries) = fs::read_dir(path) else {
        return 0;
    };
    let mut total = 0u64;
    for entry in entries.filter_map(|entry| entry.ok()) {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_dir() {
            total = total.saturating_add(directory_size(&entry.path()));
        } else if file_type.is_file() {
            total = total.saturating_add(entry.metadata().map(|meta| meta.len()).unwrap_or(0));
        }
    }
    total
}

/// The releases that can be installed on this computer, newest first.
pub(crate) fn fetch_packages() -> Result<Vec<MamePackage>> {
    if !cfg!(windows) {
        return fetch_arch_packages();
    }
    let json = run_text_command("curl", &["-fsSL", "--max-time", "30", GITHUB_RELEASES])
        .context("Could not fetch the list of MAME releases")?;
    parse_github_releases(&json, cfg!(target_arch = "aarch64"))
}

/// File names of the official Windows release, the preferred one first. The
/// 64-bit one was renamed with 0.281, when the ARM one appeared.
fn windows_filenames(minor: u32, arm: bool) -> Vec<String> {
    let mut names = Vec::new();
    if arm {
        names.push(format!("mame0{minor}b_arm64.exe"));
    }
    names.push(format!("mame0{minor}b_x64.exe"));
    names.push(format!("mame0{minor}b_64bit.exe"));
    names
}

fn windows_package(minor: u32, filename: String, sha256: Option<String>) -> MamePackage {
    MamePackage {
        version: format!("0.{minor}"),
        pkgrel: String::new(),
        url: format!("{GITHUB_DOWNLOADS}mame0{minor}/{filename}"),
        filename,
        kind: ArchiveKind::SelfExtracting,
        sha256,
    }
}

fn parse_github_releases(json: &str, arm: bool) -> Result<Vec<MamePackage>> {
    #[derive(serde::Deserialize)]
    struct Release {
        tag_name: String,
        #[serde(default)]
        prerelease: bool,
        #[serde(default)]
        assets: Vec<Asset>,
    }
    #[derive(serde::Deserialize)]
    struct Asset {
        name: String,
        #[serde(default)]
        digest: Option<String>,
    }
    let releases: Vec<Release> =
        serde_json::from_str(json).context("The list of MAME releases could not be read")?;
    let mut packages: Vec<MamePackage> = releases
        .iter()
        .filter(|release| !release.prerelease)
        .filter_map(|release| {
            let minor: u32 = release.tag_name.strip_prefix("mame0")?.parse().ok()?;
            let filename = windows_filenames(minor, arm)
                .into_iter()
                .find(|name| release.assets.iter().any(|asset| asset.name == *name))?;
            let sha256 = release
                .assets
                .iter()
                .find(|asset| asset.name == filename)
                .and_then(|asset| asset.digest.as_deref())
                .and_then(crate::utils::hash::normalize);
            (minor >= MIN_SUPPORTED_MINOR).then(|| windows_package(minor, filename, sha256))
        })
        .collect();
    packages.sort_by_key(|package| std::cmp::Reverse(version_key(&package.version)));
    Ok(packages)
}

/// Fetch and parse the Arch Linux Archive listing. Returns stable releases from
/// 0.258 (the first zstd package) to the newest available, newest first.
pub fn fetch_arch_packages() -> Result<Vec<MamePackage>> {
    let html = run_text_command("curl", &["-fsSL", "--max-time", "30", ARCHIVE_LISTING])
        .context("Could not fetch the MAME version list from the Arch Linux Archive")?;
    let packages = parse_arch_listing(&html)?;
    if packages.is_empty() {
        bail!("The archive listing did not contain any MAME packages");
    }
    Ok(packages)
}

fn parse_arch_listing(html: &str) -> Result<Vec<MamePackage>> {
    let pattern =
        Regex::new(r#"href="(mame-([0-9]+\.[0-9]+)-([0-9]+)-x86_64\.pkg\.tar\.(zst|xz))""#)?;
    let mut best: HashMap<String, (u32, MamePackage)> = HashMap::new();
    for captures in pattern.captures_iter(html) {
        let filename = captures[1].to_string();
        let version = captures[2].to_string();
        if !is_valid_version(&version) {
            continue;
        }
        let Ok(pkgrel) = captures[3].parse::<u32>() else {
            continue;
        };
        let Some(minor) = version_minor(&version) else {
            continue;
        };
        if minor < MIN_SUPPORTED_MINOR {
            continue;
        }
        let kind = if &captures[4] == "zst" {
            ArchiveKind::Zstd
        } else {
            ArchiveKind::Xz
        };
        let package = MamePackage {
            url: format!("{ARCHIVE_BASE}{filename}"),
            version: version.clone(),
            pkgrel: pkgrel.to_string(),
            filename,
            kind,
            sha256: None,
        };
        let kind_rank = |kind: ArchiveKind| match kind {
            ArchiveKind::Zstd => 1,
            ArchiveKind::Xz | ArchiveKind::SelfExtracting => 0,
        };
        match best.get(&version) {
            Some((old_pkgrel, old_package))
                if (*old_pkgrel, kind_rank(old_package.kind)) >= (pkgrel, kind_rank(kind)) => {}
            _ => {
                best.insert(version, (pkgrel, package));
            }
        }
    }
    let mut packages: Vec<MamePackage> = best.into_values().map(|(_, package)| package).collect();
    packages.sort_by_key(|package| std::cmp::Reverse(version_key(&package.version)));
    Ok(packages)
}

fn version_minor(version: &str) -> Option<u32> {
    version.split('.').nth(1)?.parse().ok()
}

fn version_key(version: &str) -> (u32, u32) {
    let mut parts = version.split('.');
    let major = parts.next().and_then(|p| p.parse().ok()).unwrap_or(0);
    let minor = parts.next().and_then(|p| p.parse().ok()).unwrap_or(0);
    (major, minor)
}

/// Used when the network listing cannot be fetched; these packages stay
/// available permanently.
pub fn fallback_packages() -> Vec<MamePackage> {
    const KNOWN: [(&str, &str); 32] = [
        ("0.289", "1"),
        ("0.288", "1"),
        ("0.287", "2"),
        ("0.286", "2"),
        ("0.285", "2"),
        ("0.284", "2"),
        ("0.283", "1"),
        ("0.282", "1"),
        ("0.281", "1"),
        ("0.280", "1"),
        ("0.279", "1"),
        ("0.278", "1"),
        ("0.277", "1"),
        ("0.276", "1"),
        ("0.275", "1"),
        ("0.274", "2"),
        ("0.273", "1"),
        ("0.272", "1"),
        ("0.271", "1"),
        ("0.270", "2"),
        ("0.269", "1"),
        ("0.268", "1"),
        ("0.267", "1"),
        ("0.266", "1"),
        ("0.265", "1"),
        ("0.264", "1"),
        ("0.263", "1"),
        ("0.262", "1"),
        ("0.261", "1"),
        ("0.260", "2"),
        ("0.259", "2"),
        ("0.258", "1"),
    ];
    KNOWN
        .iter()
        .map(|(version, pkgrel)| {
            if cfg!(windows) {
                let minor = version_minor(version).unwrap_or_default();
                let suffix = if minor >= 281 { "x64" } else { "64bit" };
                return windows_package(minor, format!("mame0{minor}b_{suffix}.exe"), None);
            }
            let filename = format!("mame-{version}-{pkgrel}-x86_64.pkg.tar.zst");
            MamePackage {
                version: (*version).to_string(),
                pkgrel: (*pkgrel).to_string(),
                url: format!("{ARCHIVE_BASE}{filename}"),
                filename,
                kind: ArchiveKind::Zstd,
                sha256: None,
            }
        })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InstallPhase {
    Extracting,
}

fn download_and_install(
    package: &MamePackage,
    mut progress: impl FnMut(u64, Option<u64>),
    mut phase: impl FnMut(InstallPhase),
) -> Result<PathBuf> {
    let root = install_root()?;
    download_and_install_into(package, &root, &mut progress, &mut phase)
}

fn download_and_install_into(
    package: &MamePackage,
    root: &Path,
    progress: &mut impl FnMut(u64, Option<u64>),
    phase: &mut impl FnMut(InstallPhase),
) -> Result<PathBuf> {
    if !is_valid_version(&package.version) {
        bail!("Invalid MAME version '{}'", package.version);
    }
    if !is_safe_filename(&package.filename) {
        bail!("Invalid MAME package filename '{}'", package.filename);
    }
    let downloads = root.join(".downloads");
    fs::create_dir_all(&downloads)
        .with_context(|| format!("Could not create {}", downloads.display()))?;
    let archive = downloads.join(&package.filename);
    // The suffix stays last: Windows only runs a file that ends in `.exe`.
    let partial = downloads.join(format!("part-{}-{}", unique_suffix(), package.filename));
    let _ = fs::remove_file(&partial);

    let total = http_content_length(&package.url);
    if let Err(error) = download_file_verified(
        &package.url,
        &partial,
        total,
        package.sha256.as_deref(),
        progress,
    ) {
        let _ = fs::remove_file(&partial);
        return Err(error);
    }

    phase(InstallPhase::Extracting);
    let target = root.join(&package.version);
    let stage = root.join(format!(".{}.stage-{}", package.version, unique_suffix()));
    let _ = fs::remove_dir_all(&stage);
    let result = (|| -> Result<PathBuf> {
        fs::create_dir_all(&stage)?;
        extract_package(&partial, &stage, package.kind)?;
        let for_windows = package.kind == ArchiveKind::SelfExtracting;
        let (program, launcher) = if for_windows {
            ("mame.exe", Path::new("mame.exe"))
        } else {
            ("usr/lib/mame/mame", Path::new("bin/mame"))
        };
        let program_path = stage.join(program);
        if !program_path.is_file() {
            bail!("The downloaded package does not contain {program}");
        }
        if !for_windows {
            fs::create_dir_all(stage.join("bin"))?;
            write_wrapper(&stage.join(launcher))?;
        }
        check_it_starts(&program_path, &package.version)?;

        let backup = root.join(format!(".{}.old-{}", package.version, unique_suffix()));
        let had_target = fs::symlink_metadata(&target).is_ok();
        if had_target {
            fs::rename(&target, &backup)
                .with_context(|| format!("Could not replace {}", target.display()))?;
        }
        if let Err(error) = fs::rename(&stage, &target) {
            if had_target {
                let _ = fs::rename(&backup, &target);
            }
            return Err(error)
                .with_context(|| format!("Could not install into {}", target.display()));
        }
        if had_target {
            remove_path(&backup);
        }
        let installed = target.join(launcher);
        if !installed.is_file() {
            bail!("The installed MAME is missing");
        }
        Ok(installed)
    })();
    if result.is_err() {
        let _ = fs::remove_dir_all(&stage);
    }
    let _ = fs::remove_file(&partial);
    let _ = fs::remove_file(&archive);
    result
}

/// A MAME built for another system may lack libraries here. Say so now, not at
/// the first game.
fn check_it_starts(program: &Path, version: &str) -> Result<()> {
    let output = crate::utils::process::command(program)
        .arg("-version")
        .stdin(Stdio::null())
        .output();
    let reason = match output {
        Ok(output) if output.status.success() => return Ok(()),
        Ok(output) => String::from_utf8_lossy(&output.stderr)
            .lines()
            .map(str::trim)
            .find(|line| !line.is_empty())
            .map(|line| {
                line.rsplit_once(&format!("{}: ", program.display()))
                    .map_or(line, |(_, rest)| rest)
                    .to_owned()
            })
            .unwrap_or_else(|| output.status.to_string()),
        Err(error) => error.to_string(),
    };
    let advice = if cfg!(windows) {
        crate::tr!("Try another version.")
    } else {
        crate::tr!(
            "Install the “mame” package of your Linux distribution instead, then press “Look again”."
        )
    };
    bail!(
        "{}",
        crate::trf!(
            "MAME {} does not run on this computer. {} ({})",
            version,
            advice,
            reason
        )
    )
}

fn remove_path(path: &Path) {
    if let Ok(metadata) = fs::symlink_metadata(path) {
        if metadata.file_type().is_dir() {
            let _ = fs::remove_dir_all(path);
        } else {
            let _ = fs::remove_file(path);
        }
    }
}

fn write_wrapper(path: &Path) -> Result<()> {
    let script = "#!/bin/sh\n\
root=$(CDPATH= cd -- \"$(dirname -- \"$0\")/..\" && pwd) || exit 1\n\
exec \"$root/usr/lib/mame/mame\" \\\n\
  -artpath \"$root/usr/lib/mame/artwork\" \\\n\
  -bgfx_path \"$root/usr/lib/mame/bgfx\" \\\n\
  -ctrlrpath \"$root/usr/lib/mame/ctrlr\" \\\n\
  -hashpath \"$root/usr/lib/mame/hash\" \\\n\
  -languagepath \"$root/usr/lib/mame/language\" \\\n\
  -pluginspath \"$root/usr/lib/mame/plugins\" \\\n\
  \"$@\"\n";
    fs::write(path, script).with_context(|| format!("Could not write {}", path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o755))?;
    }
    Ok(())
}

/// Unpack the official Windows release. The `tar` of recent Windows reads it;
/// the older ones do not know 7-Zip, so the file is asked to unpack itself.
fn extract_windows_release(archive: &Path, destination: &Path) -> Result<()> {
    let unpacked = |command: &mut std::process::Command| {
        let status = command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        status.is_ok_and(|status| status.success()) && destination.join("mame.exe").is_file()
    };
    let program = if cfg!(windows) { "tar" } else { "bsdtar" };
    if unpacked(
        crate::utils::process::command(program)
            .arg("-xf")
            .arg(archive)
            .arg("-C")
            .arg(destination),
    ) {
        return Ok(());
    }
    let mut target = std::ffi::OsString::from("-o");
    target.push(destination);
    if cfg!(windows)
        && unpacked(
            crate::utils::process::command(archive)
                .arg("-y")
                .arg(target),
        )
    {
        return Ok(());
    }
    bail!("Could not unpack {}", archive.display())
}

fn extract_package(archive: &Path, destination: &Path, kind: ArchiveKind) -> Result<()> {
    let archive_arg = archive.as_os_str();
    let destination_arg = destination.as_os_str();
    let mut attempts: Vec<(&str, Vec<&std::ffi::OsStr>)> = Vec::new();
    match kind {
        ArchiveKind::SelfExtracting => return extract_windows_release(archive, destination),
        ArchiveKind::Zstd => {
            attempts.push((
                "tar",
                vec![
                    std::ffi::OsStr::new("--zstd"),
                    std::ffi::OsStr::new("-xf"),
                    archive_arg,
                    std::ffi::OsStr::new("--no-same-owner"),
                    std::ffi::OsStr::new("--no-same-permissions"),
                    std::ffi::OsStr::new("-C"),
                    destination_arg,
                ],
            ));
        }
        ArchiveKind::Xz => {
            attempts.push((
                "tar",
                vec![
                    std::ffi::OsStr::new("-xJf"),
                    archive_arg,
                    std::ffi::OsStr::new("--no-same-owner"),
                    std::ffi::OsStr::new("--no-same-permissions"),
                    std::ffi::OsStr::new("-C"),
                    destination_arg,
                ],
            ));
        }
    }
    attempts.push((
        "bsdtar",
        vec![
            std::ffi::OsStr::new("--no-same-owner"),
            std::ffi::OsStr::new("-xf"),
            archive_arg,
            std::ffi::OsStr::new("-C"),
            destination_arg,
        ],
    ));

    let mut last_error = String::new();
    for (program, args) in attempts {
        match crate::utils::process::command(program).args(args).status() {
            Ok(status) if status.success() => return Ok(()),
            Ok(status) => last_error = format!("{program} exited with {status}"),
            Err(error) => last_error = format!("{program}: {error}"),
        }
    }
    bail!("Could not extract {}: {last_error}", archive.display())
}

pub(crate) fn http_content_length(url: &str) -> Option<u64> {
    let output = crate::utils::process::command("curl")
        .args(["-fsIL", "--max-time", "30", "--", url])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    parse_content_length(&String::from_utf8_lossy(&output.stdout))
}

fn parse_content_length(text: &str) -> Option<u64> {
    let lines: Vec<&str> = text.lines().collect();
    let start = lines
        .iter()
        .rposition(|line| line.starts_with("HTTP/"))
        .map_or(0, |index| index + 1);
    lines[start..].iter().find_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.trim()
            .eq_ignore_ascii_case("content-length")
            .then(|| value.trim().parse::<u64>().ok())
            .flatten()
    })
}

pub(crate) fn download_file(
    url: &str,
    destination: &Path,
    total: Option<u64>,
    progress: &mut impl FnMut(u64, Option<u64>),
) -> Result<()> {
    download_file_verified(url, destination, total, None, progress)
}

/// Download a file and, when the source published a digest, check that it is
/// the expected one before anyone uses it.
pub(crate) fn download_file_verified(
    url: &str,
    destination: &Path,
    total: Option<u64>,
    sha256: Option<&str>,
    progress: &mut impl FnMut(u64, Option<u64>),
) -> Result<()> {
    let result = download_file_inner(url, destination, total, progress).and_then(|()| {
        if let Some(expected) = sha256 {
            crate::utils::hash::verify_sha256(destination, expected)?;
        }
        Ok(())
    });
    if result.is_err() {
        let _ = fs::remove_file(destination);
    }
    result
}

fn download_file_inner(
    url: &str,
    destination: &Path,
    total: Option<u64>,
    progress: &mut impl FnMut(u64, Option<u64>),
) -> Result<()> {
    let mut child = crate::utils::process::command("curl")
        .args([
            "-fsSL",
            "--retry",
            "2",
            "--connect-timeout",
            "20",
            // Give up on a connection that stays silent for a minute.
            "--speed-limit",
            "1",
            "--speed-time",
            "60",
            "--",
            url,
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .context("curl is required to download MAME releases")?;
    let Some(mut output) = child.stdout.take() else {
        let _ = child.kill();
        let _ = child.wait();
        bail!("Could not read curl output");
    };
    let mut file = match File::create(destination) {
        Ok(file) => file,
        Err(error) => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(error)
                .with_context(|| format!("Could not create {}", destination.display()));
        }
    };
    let mut buffer = vec![0_u8; 64 * 1024];
    let mut downloaded = 0_u64;
    progress(0, total);
    let transfer = (|| -> Result<()> {
        loop {
            let read = output.read(&mut buffer)?;
            if read == 0 {
                break;
            }
            file.write_all(&buffer[..read])?;
            downloaded += read as u64;
            progress(downloaded, total);
        }
        file.flush()?;
        Ok(())
    })();
    if let Err(error) = transfer {
        let _ = child.kill();
        let _ = child.wait();
        return Err(error);
    }
    let status = child.wait()?;
    if !status.success() {
        match status.code() {
            // Name not resolved, no connection, timeout, connection lost.
            Some(5 | 6 | 7 | 28 | 56) => {
                bail!("No connection to the server. Check the Internet connection and try again.")
            }
            _ => bail!("curl failed with exit status {status} while downloading {url}"),
        }
    }
    if let Some(total) = total
        && downloaded != total
    {
        bail!("Download of {url} was incomplete: expected {total} bytes, received {downloaded}");
    }
    Ok(())
}

fn run_text_command(program: &str, args: &[&str]) -> Result<String> {
    let output = crate::utils::process::command(program)
        .args(args)
        .output()
        .with_context(|| format!("Could not run {program}"))?;
    if !output.status.success() {
        bail!("{program} exited with {}", output.status);
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Format bytes for download progress labels.
pub fn format_bytes(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.0} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ARCHIVE_LISTING_FIXTURE: &str = r#"
        <a href="mame-0.257-1-x86_64.pkg.tar.xz">old</a>
        <a href="mame-0.288-1-x86_64.pkg.tar.zst">a</a>
        <a href="mame-0.288-2-x86_64.pkg.tar.zst">b</a>
        <a href="mame-0.289-1-x86_64.pkg.tar.zst">c</a>
        <a href="mame-0.289-1-x86_64.pkg.tar.zst.sig">sig</a>
    "#;

    fn package_versions(packages: &[MamePackage]) -> Vec<&str> {
        packages
            .iter()
            .map(|package| package.version.as_str())
            .collect()
    }

    #[test]
    fn archive_listing_keeps_latest_pkgrel_per_version_newest_first() {
        let packages = parse_arch_listing(ARCHIVE_LISTING_FIXTURE).unwrap();

        assert_eq!(package_versions(&packages), ["0.289", "0.288"]);
        assert_eq!(packages[1].pkgrel, "2");
        assert_eq!(packages[1].kind, ArchiveKind::Zstd);
        assert_eq!(packages[0].kind, ArchiveKind::Zstd);
        assert!(packages[0].url.ends_with("mame-0.289-1-x86_64.pkg.tar.zst"));
    }

    #[test]
    fn archive_listing_parses_xz_archives_as_xz() {
        let packages =
            parse_arch_listing(r#"<a href="mame-0.258-1-x86_64.pkg.tar.xz">old</a>"#).unwrap();
        assert_eq!(packages.len(), 1);
        assert_eq!(packages[0].version, "0.258");
        assert_eq!(packages[0].kind, ArchiveKind::Xz);
    }

    #[test]
    fn archive_listing_ignores_other_major_versions_and_prefers_zstd_on_ties() {
        let packages = parse_arch_listing(
            r#"
            <a href="mame-1.289-1-x86_64.pkg.tar.zst">other</a>
            <a href="mame-0.289-1-x86_64.pkg.tar.xz">xz</a>
            <a href="mame-0.289-1-x86_64.pkg.tar.zst">zst</a>
            "#,
        )
        .unwrap();
        assert_eq!(package_versions(&packages), ["0.289"]);
        assert_eq!(packages[0].kind, ArchiveKind::Zstd);
    }

    #[test]
    fn invalid_versions_and_path_traversal_are_rejected() {
        assert!(is_valid_version("0.289"));
        assert!(is_valid_version("0.258"));
        assert!(!is_valid_version("../0.289"));
        assert!(!is_valid_version("0.289/../../x"));
        assert!(!is_valid_version("1.289"));
        assert!(!is_valid_version("0.289.1"));
        assert!(!is_valid_version("0."));
        assert!(!is_safe_filename("../mame.pkg.tar.zst"));
        assert!(!is_safe_filename("a/b"));
        assert!(!is_safe_filename("a\\b"));
        assert!(is_safe_filename("mame-0.289-1-x86_64.pkg.tar.zst"));

        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("mame");
        let outside = dir.path().join("outside");
        fs::create_dir_all(root.join("0.289").join("bin")).unwrap();
        fs::write(root.join("0.289").join("bin").join("mame"), b"x").unwrap();
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("keep"), b"keep").unwrap();

        assert!(installed_mame_path_in(&root, "../outside").is_none());
        assert!(remove_installed_in(&root, "../outside").is_err());
        assert!(outside.join("keep").is_file());
        assert!(remove_installed_in(&root, "0.289").is_ok());
        assert!(!root.join("0.289").exists());
    }

    #[test]
    fn content_length_parsing_uses_the_final_response_block() {
        let redirected = "HTTP/1.1 302 Found\r\nContent-Length: 999\r\n\r\n\
            HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n";
        assert_eq!(parse_content_length(redirected), None);

        let final_length = "HTTP/1.1 302 Found\r\nContent-Length: 999\r\n\r\n\
            HTTP/1.1 200 OK\r\ncontent-length: 1234\r\n\r\n";
        assert_eq!(parse_content_length(final_length), Some(1234));
    }

    #[test]
    fn download_file_cleans_up_partial_files_and_checks_length() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("source.bin");
        fs::write(&source, b"hello").unwrap();
        let url = format!("file://{}", source.display());
        let destination = dir.path().join("download.part");

        let mut progress = |_, _| {};
        download_file(&url, &destination, Some(5), &mut progress).unwrap();
        assert_eq!(fs::read(&destination).unwrap(), b"hello");

        let mismatch = dir.path().join("mismatch.part");
        let error = download_file(&url, &mismatch, Some(50), &mut progress).unwrap_err();
        assert!(format!("{error:#}").contains("incomplete"));
        assert!(!mismatch.exists());

        let missing_url = format!("file://{}", dir.path().join("missing.bin").display());
        let missing = dir.path().join("missing.part");
        assert!(download_file(&missing_url, &missing, None, &mut progress).is_err());
        assert!(!missing.exists());
    }

    #[test]
    fn a_download_is_checked_against_its_published_digest() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("source.bin");
        fs::write(&source, b"hello").unwrap();
        let url = format!("file://{}", source.display());
        let digest = "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824";

        let good = dir.path().join("good.part");
        download_file_verified(&url, &good, None, Some(digest), &mut |_, _| {}).unwrap();
        assert_eq!(fs::read(&good).unwrap(), b"hello");

        let bad = dir.path().join("bad.part");
        assert!(
            download_file_verified(&url, &bad, None, Some(&"0".repeat(64)), &mut |_, _| {})
                .is_err()
        );
        assert!(!bad.exists());
    }

    #[test]
    fn invalid_packages_are_rejected_before_touching_the_filesystem() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("root");
        let mut package = fallback_packages().remove(0);
        package.version = "../escape".to_string();
        assert!(download_and_install_into(&package, &root, &mut |_, _| {}, &mut |_| {}).is_err());
        assert!(!root.exists());

        let mut package = fallback_packages().remove(0);
        package.filename = "../escape.pkg.tar.zst".to_string();
        assert!(download_and_install_into(&package, &root, &mut |_, _| {}, &mut |_| {}).is_err());
        assert!(!root.exists());
    }

    #[test]
    fn fallback_package_list_is_descending_and_spans_supported_releases() {
        let packages = fallback_packages();

        assert_eq!(packages.first().unwrap().version, "0.289");
        assert_eq!(packages.last().unwrap().version, "0.258");
        assert!(
            packages
                .windows(2)
                .all(|pair| version_key(&pair[0].version) > version_key(&pair[1].version))
        );
    }

    #[test]
    fn wrapper_script_launches_the_local_binary_with_bundled_data_paths() {
        let dir = tempfile::tempdir().unwrap();
        let wrapper = dir.path().join("mame");
        write_wrapper(&wrapper).unwrap();

        let script = fs::read_to_string(&wrapper).unwrap();
        assert!(script.starts_with("#!/bin/sh\n"));
        assert!(script.contains("usr/lib/mame/mame"));
        for flag in [
            "-artpath",
            "-bgfx_path",
            "-ctrlrpath",
            "-hashpath",
            "-languagepath",
            "-pluginspath",
        ] {
            assert!(script.contains(flag), "missing wrapper option {flag}");
        }
        assert!(script.contains("-hashpath \"$root/usr/lib/mame/hash\""));

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_ne!(
                fs::metadata(&wrapper).unwrap().permissions().mode() & 0o111,
                0
            );
        }
    }

    #[test]
    fn official_releases_are_listed_with_the_right_windows_file() {
        let json = r#"[
            {"tag_name":"mame0280","assets":[{"name":"mame0280b_64bit.exe"},{"name":"mame0280s.exe"}]},
            {"tag_name":"mame0289","prerelease":false,"assets":[
                {"name":"mame0289b_arm64.exe"},{"name":"mame0289b_x64.exe"},{"name":"mame0289s.exe"}]},
            {"tag_name":"mame0290","prerelease":true,"assets":[{"name":"mame0290b_x64.exe"}]},
            {"tag_name":"mame0288","assets":[{"name":"mame0288s.exe"}]},
            {"tag_name":"mame0257","assets":[{"name":"mame0257b_64bit.exe"}]},
            {"tag_name":"nightly","assets":[]}
        ]"#;
        let files = |arm| -> Vec<String> {
            let packages = parse_github_releases(json, arm).unwrap();
            assert_eq!(package_versions(&packages), ["0.289", "0.280"]);
            assert!(packages[0].url.contains("/download/mame0289/mame0289b_"));
            packages
                .into_iter()
                .map(|package| package.filename)
                .collect()
        };
        assert_eq!(files(false), ["mame0289b_x64.exe", "mame0280b_64bit.exe"]);
        assert_eq!(files(true), ["mame0289b_arm64.exe", "mame0280b_64bit.exe"]);
        assert!(parse_github_releases("{}", false).is_err());
    }

    /// Install a package made of one small script in place of MAME.
    #[cfg(unix)]
    fn install_script(script: &str) -> (tempfile::TempDir, Result<PathBuf>) {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("package/usr/lib/mame");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("mame"), script).unwrap();
        fs::set_permissions(folder.join("mame"), fs::Permissions::from_mode(0o755)).unwrap();
        let archive = dir.path().join("mame.pkg.tar.xz");
        let packed = crate::utils::process::command("tar")
            .arg("-cJf")
            .arg(&archive)
            .arg("-C")
            .arg(dir.path().join("package"))
            .arg("usr")
            .status()
            .unwrap();
        assert!(packed.success());
        let package = MamePackage {
            version: "0.289".into(),
            pkgrel: "1".into(),
            filename: "mame.pkg.tar.xz".into(),
            url: format!("file://{}", archive.display()),
            kind: ArchiveKind::Xz,
            sha256: None,
        };
        let root = dir.path().join("root");
        let result = download_and_install_into(&package, &root, &mut |_, _| {}, &mut |_| {});
        (dir, result)
    }

    #[test]
    #[cfg(unix)]
    fn a_downloaded_mame_is_kept_only_if_it_starts() {
        let (dir, installed) = install_script("#!/bin/sh\necho 0.289\n");
        let root = dir.path().join("root");
        assert_eq!(installed.unwrap(), root.join("0.289/bin/mame"));

        let (dir, installed) =
            install_script("#!/bin/sh\necho 'libFLAC.so.14: cannot open' >&2\nexit 127\n");
        let message = format!("{:#}", installed.unwrap_err());
        assert!(
            message.contains("does not run on this computer"),
            "{message}"
        );
        assert!(message.contains("libFLAC.so.14"), "{message}");
        let root = dir.path().join("root");
        assert!(installed_mame_path_in(&root, "0.289").is_none());
        let left: Vec<_> = fs::read_dir(&root)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(left, [".downloads"]);
        assert_eq!(fs::read_dir(root.join(".downloads")).unwrap().count(), 0);
    }

    #[test]
    #[ignore = "downloads 90 MB from GitHub"]
    fn official_windows_release_can_be_downloaded_and_unpacked() {
        let dir = tempfile::tempdir_in("target").unwrap();
        let json = run_text_command("curl", &["-fsSL", GITHUB_RELEASES]).unwrap();
        let package = parse_github_releases(&json, false).unwrap().remove(0);
        let archive = dir.path().join(&package.filename);
        let total = http_content_length(&package.url);
        assert!(total.is_some());
        download_file(&package.url, &archive, total, &mut |_, _| {}).unwrap();
        let folder = dir.path().join("out");
        fs::create_dir(&folder).unwrap();
        extract_windows_release(&archive, &folder).unwrap();
        for name in ["mame.exe", "plugins", "bgfx", "hash", "language"] {
            assert!(folder.join(name).exists(), "missing {name}");
        }
    }
}
