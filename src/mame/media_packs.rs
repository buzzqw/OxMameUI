//! Downloads public MAME artwork packs and installs them in the folders
//! MAME and OxMameUI already read.
//!
//! Only the packs that Progettosnaps publishes as direct downloads are
//! fetched automatically. Each pack is extracted into the loose `<game>.png`
//! / `<game>.ico` layout the artwork loader understands, so the configured
//! path can point straight at a normal MAME folder.

use crate::mame::download_queue::{DownloadProgress, DownloadQueue, DownloadState, unique_suffix};
use crate::mame::version_manager;
use crate::models::AppConfig;
use crate::ui::panels::video_player::ENDINGS as VIDEO_ENDINGS;
use anyhow::{Context, Result, bail};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

const PROGETTO: &str = "https://www.progettosnaps.net";

const SNAP_URLS: &[&str] = &[
    "https://www.progettosnaps.net/snapshots/packs/full_sets/pS_snap_fullset_287.zip",
    "https://www.progettosnaps.net/snapshots/packs/pS_snap_upd_288.zip",
    "https://www.progettosnaps.net/snapshots/packs/pS_snap_upd_289.zip",
];

const TITLE_URLS: &[&str] = &[
    "https://www.progettosnaps.net/snapshots/packs/full_sets/pS_titles_fullset_287.zip",
    "https://www.progettosnaps.net/snapshots/packs/pS_titles_upd_288.zip",
    "https://www.progettosnaps.net/snapshots/packs/pS_titles_upd_289.zip",
];

const ICON_URLS: &[&str] = &[
    "https://www.progettosnaps.net/icons/packs/pS_icons_fullset_258.zip",
    "https://www.progettosnaps.net/icons/packs/pS_icons_upd_258.zip",
    "https://www.progettosnaps.net/icons/packs/pS_icons_upd_269.zip",
    "https://www.progettosnaps.net/icons/packs/pS_icons_upd_289.zip",
];

const FLYERS_ITEM: &str = "flyers_202312";
const FLYERS_METADATA_URL: &str = "https://archive.org/metadata/flyers_202312";
const FLYERS_BASE_URL: &str = "https://archive.org/download/flyers_202312";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MediaPackKind {
    Snap,
    Titles,
    Icons,
    Flyers,
    Cabinets,
    Marquees,
    Wheels,
    Videos,
    Pcb,
}

impl MediaPackKind {
    /// Kinds that have public, direct downloads and can be installed by
    /// OxMameUI in one click.
    pub const AUTO: [Self; 4] = [Self::Snap, Self::Titles, Self::Flyers, Self::Icons];

    /// Kinds accepted by the artwork loader, including the ones that still
    /// need a manual download from their public page.
    pub const ALL: [Self; 9] = [
        Self::Snap,
        Self::Titles,
        Self::Flyers,
        Self::Cabinets,
        Self::Marquees,
        Self::Wheels,
        Self::Videos,
        Self::Pcb,
        Self::Icons,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Snap => crate::tr!("Snapshots (previews)"),
            Self::Titles => crate::tr!("Title screens"),
            Self::Icons => crate::tr!("Icons"),
            Self::Flyers => crate::tr!("Flyers (posters)"),
            Self::Cabinets => crate::tr!("Cabinets"),
            Self::Marquees => crate::tr!("Marquees"),
            Self::Wheels => crate::tr!("Wheel logos"),
            Self::Videos => crate::tr!("Videos"),
            Self::Pcb => crate::tr!("PCB"),
        }
    }

    pub fn folder_name(self) -> &'static str {
        match self {
            Self::Snap => "snap",
            Self::Titles => "titles",
            Self::Icons => "icons",
            Self::Flyers => "flyers",
            Self::Cabinets => "cabinets",
            Self::Marquees => "marquees",
            // Not `logo`: there MAME keeps the screens with the logo of the maker.
            Self::Wheels => "wheel",
            Self::Videos => "videosnaps",
            Self::Pcb => "pcb",
        }
    }

    pub fn approx_size(self) -> &'static str {
        match self {
            Self::Snap => "~560 MB",
            Self::Titles => "~420 MB",
            Self::Icons => "~20 MB",
            Self::Flyers => "~0.9 GB (Archive.org 2023)",
            Self::Cabinets | Self::Marquees | Self::Wheels | Self::Videos | Self::Pcb => {
                crate::tr!("manual")
            }
        }
    }

    pub fn urls(self) -> &'static [&'static str] {
        match self {
            Self::Snap => SNAP_URLS,
            Self::Titles => TITLE_URLS,
            Self::Icons => ICON_URLS,
            _ => &[],
        }
    }

    /// Public page for one of the packs without a direct single archive.
    pub fn public_page(self) -> Option<&'static str> {
        match self {
            Self::Snap => Some("https://www.progettosnaps.net/snapshots/"),
            Self::Titles => Some("https://www.progettosnaps.net/snapshots/"),
            Self::Icons => Some("https://www.progettosnaps.net/icons/"),
            Self::Flyers => Some("https://archive.org/details/flyers_202312"),
            Self::Cabinets => Some("https://www.progettosnaps.net/cabinets/"),
            Self::Marquees => Some(PROGETTO),
            Self::Wheels | Self::Videos => None,
            Self::Pcb => Some("https://www.progettosnaps.net/PCB/"),
        }
    }

    pub fn is_auto(self) -> bool {
        !self.urls().is_empty() || self == Self::Flyers
    }

    pub fn note(self) -> &'static str {
        match self {
            Self::Snap => crate::tr!("Progettosnaps full set 0.287 + updates 0.288, 0.289"),
            Self::Titles => crate::tr!("Progettosnaps full set 0.287 + updates 0.288, 0.289"),
            Self::Icons => {
                crate::tr!("Progettosnaps icons full set 0.258 + updates 0.258, 0.269, 0.289")
            }
            Self::Flyers => crate::tr!(
                "Public Archive.org Flyers collection (2023): PNG files are downloaded and saved as <game>.png."
            ),
            Self::Cabinets => crate::tr!(
                "Full sets are on the Progettosnaps cabinets page (MediaFire parts); update 0.289 is also there."
            ),
            Self::Marquees => crate::tr!(
                "No public full pack is currently offered; use a MAME EXTRAs marquees.zip in this folder if you have one."
            ),
            Self::Wheels => crate::tr!(
                "The logo of each game without a background, shown in the list of arcade mode. Use the wheel folder of another front-end: pacman.png for pacman.zip."
            ),
            Self::Videos => crate::tr!(
                "A short video of each game, played instead of its snapshot: pacman.mp4 for pacman.zip. Needs ffmpeg or mpv."
            ),
            Self::Pcb => crate::tr!(
                "Full sets are on the Progettosnaps PCB page (MediaFire parts); update 0.289 is also there."
            ),
        }
    }
}

/// The folder OxMameUI should write a kind of artwork to. An explicit folder
/// already configured by the user wins; otherwise the MAME root is inferred
/// from the configured `roms` folder, falling back to OxMameUI's data folder.
pub fn target_for(kind: MediaPackKind, config: &AppConfig) -> PathBuf {
    let configured = configured_path(kind, config);
    if let Some(path) = configured {
        // A configured archive is already a pack. Put loose files beside it.
        if is_archive_path(path) {
            if let Some(parent) = path.parent() {
                return parent.join(kind.folder_name());
            }
        } else if path.is_dir() || path.extension().is_none() {
            return path.clone();
        }
    }
    media_root(config).join(kind.folder_name())
}

fn configured_path(kind: MediaPackKind, config: &AppConfig) -> Option<&PathBuf> {
    match kind {
        MediaPackKind::Snap => config.snap_path.as_ref(),
        MediaPackKind::Titles => config.title_path.as_ref(),
        MediaPackKind::Icons => config.icons_path.as_ref(),
        MediaPackKind::Flyers => config.flyer_path.as_ref(),
        MediaPackKind::Cabinets => config.cabinet_path.as_ref(),
        MediaPackKind::Marquees => config.marquee_path.as_ref(),
        MediaPackKind::Wheels => config.wheel_path.as_ref(),
        MediaPackKind::Videos => config.video_path.as_ref(),
        MediaPackKind::Pcb => config.pcb_path.as_ref(),
    }
}

/// The path the artwork loader actually looks at for this kind.
pub fn current_location(kind: MediaPackKind, config: &AppConfig) -> PathBuf {
    configured_path(kind, config)
        .cloned()
        .unwrap_or_else(|| target_for(kind, config))
}

/// Count images already available in the configured location for `kind`.
/// Runs on a background thread: a full snapshot folder has tens of thousands
/// of entries and must not be walked from the UI thread.
pub fn count_available(kind: MediaPackKind, config: &AppConfig) -> usize {
    let location = current_location(kind, config);
    if location.is_file() {
        return count_zip_images(&location);
    }
    if !location.is_dir() {
        return 0;
    }
    let is_wanted = |path: &Path| {
        if kind == MediaPackKind::Videos {
            has_ending(path, &VIDEO_ENDINGS)
        } else {
            image_extension(path)
        }
    };
    let mut count = 0usize;
    for entry in walkdir::WalkDir::new(&location)
        .min_depth(1)
        .max_depth(2)
        .into_iter()
        .filter_map(|entry| entry.ok())
    {
        if entry.file_type().is_file() && is_wanted(entry.path()) {
            let name = entry.file_name().to_string_lossy();
            if !name.starts_with(".oxmameui-") {
                count += 1;
            }
        }
    }
    if count == 0 {
        let nested_pack = location.join(format!("{}.zip", kind.folder_name()));
        if nested_pack.is_file() {
            count = count_zip_images(&nested_pack);
        }
    }
    count
}

fn count_zip_images(path: &Path) -> usize {
    let Ok(file) = File::open(path) else {
        return 0;
    };
    let Ok(mut archive) = zip::ZipArchive::new(file) else {
        return 0;
    };
    let mut count = 0usize;
    for index in 0..archive.len() {
        if let Ok(entry) = archive.by_index_raw(index)
            && !entry.is_dir()
            && let Ok(name) = entry.name()
            && image_extension(Path::new(name.as_ref()))
        {
            count += 1;
        }
    }
    count
}

fn is_archive_path(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            extension.eq_ignore_ascii_case("zip") || extension.eq_ignore_ascii_case("7z")
        })
}

/// Best-effort MAME home folder used for default artwork directories.
pub fn media_root(config: &AppConfig) -> PathBuf {
    if let Some(home) = &config.home_path
        && !home.as_os_str().is_empty()
    {
        return home.clone();
    }
    for dir in config.rom_paths.iter().chain(config.rom_dirs.iter()) {
        if dir
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.eq_ignore_ascii_case("roms"))
            && let Some(parent) = dir.parent()
            && !parent.as_os_str().is_empty()
        {
            return parent.to_path_buf();
        }
    }
    if let Some(artwork) = &config.artwork_path
        && artwork
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.eq_ignore_ascii_case("artwork"))
        && let Some(parent) = artwork.parent()
        && !parent.as_os_str().is_empty()
    {
        return parent.to_path_buf();
    }
    crate::utils::data_root()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("oxmameui")
        .join("media")
}

/// Counting walks folders with tens of thousands of files, so it is repeated
/// only after a while; a finished download asks for a new count at once.
const INVENTORY_LIFETIME: Duration = Duration::from_secs(60);

/// A folder in the settings.
type Setting = fn(&mut AppConfig) -> &mut Option<PathBuf>;

/// Artwork packs being fetched, each on its own, and a count of what is there.
#[derive(Default)]
pub struct MediaPacksManager {
    queue: DownloadQueue<MediaPackKind>,
    inventory_rx: Option<Receiver<(u64, HashMap<MediaPackKind, usize>)>>,
    inventory: HashMap<MediaPackKind, usize>,
    inventory_stamp: Option<Instant>,
    inventory_generation: u64,
}

impl MediaPacksManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_running(&self) -> bool {
        self.queue.is_running()
    }

    pub fn state(&self, kind: MediaPackKind) -> Option<&DownloadState> {
        self.queue.state(kind)
    }

    pub fn is_inventory_scanning(&self) -> bool {
        self.inventory_rx.is_some()
    }

    /// Number of images currently found for a kind, once the background
    /// inventory has finished at least once.
    pub fn availability(&self, kind: MediaPackKind) -> Option<usize> {
        self.inventory.get(&kind).copied()
    }

    /// Wheel logos and videos in their usual folder, which nobody chose yet.
    /// MAME's own settings do not name these, so they are not read from there.
    pub fn found_unset(&self, config: &AppConfig) -> Vec<(Setting, PathBuf)> {
        let settings: [(MediaPackKind, Setting); 2] = [
            (MediaPackKind::Wheels, |config| &mut config.wheel_path),
            (MediaPackKind::Videos, |config| &mut config.video_path),
        ];
        settings
            .into_iter()
            .filter(|(kind, _)| {
                configured_path(*kind, config).is_none()
                    && self.availability(*kind).is_some_and(|count| count > 0)
            })
            .map(|(kind, setting)| (setting, current_location(kind, config)))
            .collect()
    }

    pub fn invalidate_inventory(&mut self) {
        self.inventory_stamp = None;
        self.inventory_generation = self.inventory_generation.wrapping_add(1);
        // Drop any scan started before the change so its stale result cannot
        // overwrite the next inventory.
        self.inventory_rx = None;
    }

    /// Start a background count of the artwork already in the configured
    /// folders. Repeated calls are cheap and scans are throttled.
    pub fn request_inventory(&mut self, config: &AppConfig) {
        if self.inventory_rx.is_some() {
            return;
        }
        if self
            .inventory_stamp
            .is_some_and(|stamp| stamp.elapsed() < INVENTORY_LIFETIME)
        {
            return;
        }
        let config = config.clone();
        let generation = self.inventory_generation;
        let (tx, rx) = mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("oxmameui-artwork-inventory".to_string())
            .spawn(move || {
                let mut counts = HashMap::new();
                for kind in MediaPackKind::ALL {
                    counts.insert(kind, count_available(kind, &config));
                }
                let _ = tx.send((generation, counts));
            });
        match spawned {
            Ok(_) => self.inventory_rx = Some(rx),
            Err(_) => {
                self.inventory_rx = None;
                self.inventory_stamp = None;
            }
        }
    }

    /// Add packs to the downloads. Those already under way are left alone.
    pub fn start(&mut self, config: &AppConfig, kinds: impl IntoIterator<Item = MediaPackKind>) {
        for kind in kinds.into_iter().filter(|kind| kind.is_auto()) {
            let target = target_for(kind, config);
            self.queue.add(kind, move |report| {
                let (count, note) = download_and_install(
                    kind,
                    &target,
                    |part, parts, step, downloaded, total_bytes| {
                        let step = if parts > 1 {
                            crate::trf!("{} (part {} of {})", step, part, parts)
                        } else {
                            step
                        };
                        report(DownloadProgress {
                            step,
                            downloaded,
                            total_bytes,
                        });
                    },
                )?;
                Ok((target, crate::trf!("{} files — {}", count, note)))
            });
        }
    }

    /// Finished packs, returned once so their folders can be configured.
    pub fn poll(&mut self) -> Vec<(MediaPackKind, PathBuf, String)> {
        let applied = self.queue.poll();
        if let Some(rx) = self.inventory_rx.take() {
            match rx.try_recv() {
                Ok((generation, counts)) => {
                    if generation == self.inventory_generation {
                        self.inventory = counts;
                        self.inventory_stamp = Some(Instant::now());
                    } else {
                        self.inventory_stamp = None;
                    }
                }
                Err(mpsc::TryRecvError::Empty) => self.inventory_rx = Some(rx),
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.inventory_stamp = None;
                }
            }
        }
        applied
    }
}

fn download_and_install(
    kind: MediaPackKind,
    target: &Path,
    mut progress: impl FnMut(usize, usize, String, u64, Option<u64>),
) -> Result<(usize, String)> {
    if kind == MediaPackKind::Flyers {
        return download_flyers(target, &mut progress);
    }
    let urls = kind.urls();
    if urls.is_empty() {
        bail!("{} has no direct public download", kind.label());
    }
    fs::create_dir_all(target).with_context(|| format!("Could not create {}", target.display()))?;
    let total = urls.len();
    let mut extracted = 0usize;
    for (index, url) in urls.iter().enumerate() {
        let file_name = url
            .rsplit('/')
            .next()
            .filter(|name| !name.is_empty())
            .unwrap_or("pack.zip");
        let archive = target.join(format!(
            ".oxmameui-download-{}-{index}-{}.zip.part",
            unique_suffix(),
            kind.folder_name()
        ));
        let bytes = version_manager::http_content_length(url);
        let result = (|| -> Result<usize> {
            version_manager::download_file(
                url,
                &archive,
                bytes,
                &mut |downloaded, total_bytes| {
                    progress(
                        index + 1,
                        total,
                        crate::trf!("Downloading {}", file_name),
                        downloaded,
                        total_bytes,
                    );
                },
            )?;
            progress(
                index + 1,
                total,
                crate::trf!("Extracting {}", file_name),
                fs::metadata(&archive).map(|meta| meta.len()).unwrap_or(0),
                bytes,
            );
            extract_images_from_zip(&archive, target)
        })();
        let _ = fs::remove_file(&archive);
        extracted += result?;
    }
    if extracted == 0 {
        bail!(
            "{}",
            crate::trf!(
                "The downloaded artwork pack did not contain any images for {}",
                kind.label()
            )
        );
    }
    Ok((extracted, kind.note().to_string()))
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct FlyerFile {
    archive_name: String,
    file_name: String,
    size: u64,
}

fn parse_flyers_metadata(bytes: &[u8]) -> Result<Vec<FlyerFile>> {
    let metadata: serde_json::Value = serde_json::from_slice(bytes)
        .with_context(|| crate::tr!("Archive.org returned an invalid flyers metadata file"))?;
    let mut files: Vec<FlyerFile> = metadata
        .get("files")
        .and_then(|files| files.as_array())
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let name = entry.get("name")?.as_str()?;
            if !name.to_ascii_lowercase().ends_with(".png") {
                return None;
            }
            if name.starts_with('/')
                || name.starts_with('\\')
                || name.contains('\\')
                || name.contains('\0')
                || name.chars().any(char::is_control)
            {
                return None;
            }
            let mut segments = name.split('/');
            let file_name = segments.next_back()?;
            if file_name.is_empty()
                || file_name == "."
                || file_name == ".."
                || name
                    .split('/')
                    .any(|part| part.is_empty() || part == "." || part == "..")
            {
                return None;
            }
            let size = entry
                .get("size")
                .and_then(|value| {
                    value
                        .as_str()
                        .and_then(|s| s.parse().ok())
                        .or_else(|| value.as_u64())
                })
                .unwrap_or(0);
            Some(FlyerFile {
                archive_name: name.to_string(),
                file_name: file_name.to_string(),
                size,
            })
        })
        .collect();
    files.sort_by(|left, right| {
        left.file_name
            .cmp(&right.file_name)
            .then_with(|| left.archive_name.cmp(&right.archive_name))
    });
    files.dedup_by(|left, right| left.file_name == right.file_name);
    Ok(files)
}

fn encode_archive_path(name: &str) -> String {
    name.split('/')
        .map(url_segment)
        .collect::<Vec<_>>()
        .join("/")
}

fn total_flyer_bytes(files: &[FlyerFile]) -> u64 {
    files
        .iter()
        .fold(0u64, |total, file| total.saturating_add(file.size))
}

fn download_flyers(
    target: &Path,
    progress: &mut impl FnMut(usize, usize, String, u64, Option<u64>),
) -> Result<(usize, String)> {
    fs::create_dir_all(target).with_context(|| format!("Could not create {}", target.display()))?;
    let output = crate::utils::process::command("curl")
        .args([
            "-fsSL",
            "--retry",
            "2",
            "--connect-timeout",
            "20",
            "--max-time",
            "60",
            FLYERS_METADATA_URL,
        ])
        .output()
        .with_context(|| crate::tr!("curl is required to download the Archive.org flyers list"))?;
    if !output.status.success() {
        bail!(
            "Could not read {FLYERS_ITEM} metadata from Archive.org: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    let files = parse_flyers_metadata(&output.stdout)?;
    if files.is_empty() {
        bail!("The Archive.org flyers collection did not list any PNG files");
    }
    let total_bytes = total_flyer_bytes(&files);
    let mut completed_bytes = 0u64;
    let mut installed = 0usize;
    let mut skipped = 0usize;
    for (index, file) in files.iter().enumerate() {
        let encoded = encode_archive_path(&file.archive_name);
        let url = format!("{FLYERS_BASE_URL}/{encoded}");
        let partial = target.join(format!(
            ".oxmameui-flyer-{}-{}.part",
            unique_suffix(),
            index
        ));
        let current = file.size;
        let expected = (current > 0).then_some(current);
        let result =
            version_manager::download_file(&url, &partial, expected, &mut |bytes, total| {
                progress(
                    1,
                    1,
                    format!(
                        "Downloading flyers {}/{} · {}",
                        index + 1,
                        files.len(),
                        file.file_name
                    ),
                    completed_bytes.saturating_add(bytes),
                    Some(total_bytes.max(1)),
                );
                let _ = total;
            });
        if result.is_ok() {
            if let Err(error) = replace_file(&partial, &target.join(&file.file_name)) {
                let _ = fs::remove_file(&partial);
                return Err(error);
            }
            installed += 1;
            completed_bytes = completed_bytes.saturating_add(
                fs::metadata(target.join(&file.file_name))
                    .map(|meta| meta.len())
                    .unwrap_or(current),
            );
        } else {
            let _ = fs::remove_file(&partial);
            skipped += 1;
        }
        progress(
            1,
            1,
            format!("Downloaded flyers {}/{}", index + 1, files.len()),
            completed_bytes,
            Some(total_bytes.max(1)),
        );
    }
    if installed == 0 {
        bail!("No flyers could be downloaded from Archive.org");
    }
    Ok((
        installed,
        format!(
            "Archive.org {FLYERS_ITEM} flyers (2023){}",
            if skipped > 0 {
                format!(", {skipped} skipped")
            } else {
                String::new()
            }
        ),
    ))
}

fn url_segment(value: &str) -> String {
    let mut encoded = String::new();
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                encoded.push(byte as char);
            }
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
}

fn has_ending(path: &Path, endings: &[&str]) -> bool {
    let ending = path.extension().and_then(|ending| ending.to_str());
    ending.is_some_and(|ending| {
        endings
            .iter()
            .any(|known| known.eq_ignore_ascii_case(ending))
    })
}

fn image_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            matches!(
                extension.to_ascii_lowercase().as_str(),
                "png" | "jpg" | "jpeg" | "bmp" | "gif" | "ico"
            )
        })
}

fn flattened_file_name(entry_name: &str) -> Option<&str> {
    let file_name = entry_name
        .trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()?;
    if file_name.is_empty()
        || file_name == "."
        || file_name == ".."
        || file_name.contains('\0')
        || file_name.chars().any(char::is_control)
    {
        return None;
    }
    Some(file_name)
}

/// Extract loose image files from an artwork archive, flattening any folder
/// prefix (`snap/pacman.png` → `<target>/pacman.png`). Progettosnaps full
/// sets keep the images in a nested `.7z`, which is unpacked with the system
/// 7-Zip command.
/// Largest file taken out of an artwork pack, and the most all of them may
/// take together. The packs come from the internet, so a damaged or hostile
/// archive must not be able to fill the disk.
const LARGEST_PACK_ENTRY: u64 = 64 * 1024 * 1024;
const LARGEST_PACK_TOTAL: u64 = 8 * 1024 * 1024 * 1024;

fn extract_images_from_zip(archive: &Path, target: &Path) -> Result<usize> {
    let file =
        File::open(archive).with_context(|| format!("Could not open {}", archive.display()))?;
    let mut zip = zip::ZipArchive::new(file)
        .with_context(|| format!("{} is not a valid ZIP archive", archive.display()))?;
    let mut count = 0usize;
    let mut total_bytes = 0u64;
    for index in 0..zip.len() {
        let mut entry = zip.by_index(index)?;
        if entry.is_dir() {
            continue;
        }
        if entry.size() > LARGEST_PACK_ENTRY {
            bail!(
                "{} contains a file larger than {} MB",
                archive.display(),
                LARGEST_PACK_ENTRY / (1024 * 1024)
            );
        }
        let entry_name = entry.name().unwrap_or_default().to_string();
        let Some(file_name) = flattened_file_name(&entry_name).map(str::to_string) else {
            continue;
        };
        let path = Path::new(&file_name);
        if path
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| extension.eq_ignore_ascii_case("7z"))
        {
            let nested = target.join(format!(".oxmameui-nested-{}-{index}.7z", unique_suffix()));
            let write_result = (|| -> Result<()> {
                let mut output = File::create(&nested)?;
                total_bytes = total_bytes.saturating_add(copy_capped(
                    &mut entry,
                    &mut output,
                    LARGEST_PACK_ENTRY,
                )?);
                output.flush()?;
                if total_bytes > LARGEST_PACK_TOTAL {
                    bail!("The downloaded pack is larger than expected");
                }
                Ok(())
            })();
            if let Err(error) = write_result {
                let _ = fs::remove_file(&nested);
                return Err(error);
            }
            let result = extract_7z_images(&nested, target);
            let _ = fs::remove_file(&nested);
            count += result?;
            continue;
        }
        if !image_extension(path) {
            continue;
        }
        let partial = target.join(format!(
            ".oxmameui-extract-{}-{index}.part",
            unique_suffix()
        ));
        let write_result = (|| -> Result<()> {
            let mut output = File::create(&partial)?;
            total_bytes = total_bytes.saturating_add(copy_capped(
                &mut entry,
                &mut output,
                LARGEST_PACK_ENTRY,
            )?);
            output.flush()?;
            if total_bytes > LARGEST_PACK_TOTAL {
                bail!("The downloaded pack is larger than expected");
            }
            Ok(())
        })();
        if let Err(error) = write_result {
            let _ = fs::remove_file(&partial);
            return Err(error);
        }
        if let Err(error) = replace_file(&partial, &target.join(&file_name)) {
            let _ = fs::remove_file(&partial);
            return Err(error);
        }
        count += 1;
    }
    Ok(count)
}

/// Copy at most `limit` bytes of an archive entry, rejecting a larger one even
/// when its declared size lied.
fn copy_capped(
    reader: &mut impl std::io::Read,
    output: &mut impl Write,
    limit: u64,
) -> Result<u64> {
    let copied = std::io::copy(&mut reader.take(limit.saturating_add(1)), output)?;
    if copied > limit {
        bail!("Archive entry is larger than the allowed size");
    }
    Ok(copied)
}

pub(super) fn replace_file(source: &Path, destination: &Path) -> Result<()> {
    match fs::rename(source, destination) {
        Ok(()) => Ok(()),
        Err(first_error) => {
            // Windows cannot rename over an existing file. Only fall back to
            // removing the destination when the source is still available.
            if source.is_file() && (destination.is_file() || destination.is_symlink()) {
                fs::remove_file(destination)
                    .with_context(|| format!("Could not replace {}", destination.display()))?;
                return fs::rename(source, destination).with_context(|| {
                    format!(
                        "Could not move {} to {}",
                        source.display(),
                        destination.display()
                    )
                });
            }
            Err(first_error).with_context(|| {
                format!(
                    "Could not move {} to {}",
                    source.display(),
                    destination.display()
                )
            })
        }
    }
}

fn validate_7z_listing(listing: &str) -> Result<()> {
    let mut path: Option<String> = None;
    let mut attributes: Option<String> = None;

    let validate_entry = |path: &str, attributes: Option<&str>| -> Result<()> {
        if path.is_empty()
            || path.starts_with('/')
            || path.starts_with('\\')
            || (path.len() >= 2
                && path.as_bytes()[0].is_ascii_alphabetic()
                && path.as_bytes()[1] == b':')
            || path.contains('\0')
            || path.chars().any(char::is_control)
            || path.split(['/', '\\']).any(|component| component == "..")
        {
            bail!("Archive entry has an unsafe path: {path}");
        }
        if let Some(attributes) = attributes
            && let Some(mode) = attributes.split_whitespace().last()
            && matches!(
                mode.as_bytes().first().copied(),
                Some(b'l' | b'b' | b'c' | b'p' | b's')
            )
        {
            bail!("Archive entry is not a regular file or folder: {path}");
        }
        Ok(())
    };

    for line in listing.lines() {
        if let Some(value) = line.strip_prefix("Path = ") {
            if let Some(previous) = path.take() {
                validate_entry(&previous, attributes.take().as_deref())?;
            }
            path = Some(value.to_string());
            attributes = None;
        } else if let Some(value) = line.strip_prefix("Attributes = ") {
            attributes = Some(value.to_string());
        } else if line.starts_with("Symbolic Link = ") {
            bail!("Archive contains a symbolic link");
        }
    }
    if let Some(previous) = path {
        validate_entry(&previous, attributes.as_deref())?;
    }
    Ok(())
}

/// Whether a 7-Zip is installed, which the snapshot and title packs need.
pub fn can_unpack_7z() -> bool {
    ["7z", "7zz", "7za"].iter().any(|program| {
        crate::utils::process::command(program)
            .stdin(std::process::Stdio::null())
            .output()
            .is_ok()
    })
}

/// Unpack a whole `.7z` into a folder with the system's 7-Zip.
pub(super) fn unpack_7z(archive: &Path, folder: &Path) -> Result<()> {
    let mut last_error = None;
    for program in ["7z", "7zz", "7za"] {
        let listing = match crate::utils::process::command(program)
            .args(["l", "-slt", "-ba"])
            .arg(archive)
            .output()
        {
            Ok(output) if output.status.success() => {
                String::from_utf8_lossy(&output.stdout).into_owned()
            }
            Ok(output) => {
                last_error = Some(format!(
                    "{program} could not list {}: {}",
                    archive.display(),
                    String::from_utf8_lossy(&output.stderr).trim()
                ));
                continue;
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => {
                last_error = Some(format!("Could not run {program}: {error}"));
                continue;
            }
        };
        validate_7z_listing(&listing)
            .with_context(|| format!("Refusing to extract {}", archive.display()))?;
        let output = crate::utils::process::command(program)
            .args(["x", "-y", "-aoa"])
            .arg(format!("-o{}", folder.display()))
            .arg(archive)
            .output();
        match output {
            Ok(output) if output.status.success() => return Ok(()),
            Ok(output) => {
                last_error = Some(format!(
                    "{program} could not extract {}: {}",
                    archive.display(),
                    String::from_utf8_lossy(&output.stderr).trim()
                ));
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                last_error = Some(format!("Could not run {program}: {error}"));
            }
        }
    }
    match last_error {
        Some(error) => bail!("{error}"),
        None => bail!(
            "7z is required to extract {} (install the 7zip package)",
            archive.display()
        ),
    }
}

fn extract_7z_images(archive: &Path, target: &Path) -> Result<usize> {
    let temp = target.join(format!(
        ".oxmameui-7z-{}-{}",
        unique_suffix(),
        archive
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("pack")
    ));
    let _ = fs::remove_dir_all(&temp);
    fs::create_dir_all(&temp)?;
    let result = (|| -> Result<usize> {
        unpack_7z(archive, &temp)?;
        // Some packs keep their images directly at the archive root, others
        // inside a category folder. Move every image to the target root.
        let mut count = 0usize;
        let mut images = Vec::new();
        for entry in walkdir::WalkDir::new(&temp)
            .into_iter()
            .filter_map(|entry| entry.ok())
        {
            if entry.file_type().is_file() && image_extension(entry.path()) {
                images.push(entry.into_path());
            }
        }
        for image in images {
            let Some(name) = image.file_name() else {
                continue;
            };
            replace_file(&image, &target.join(name))?;
            count += 1;
        }
        Ok(count)
    })();
    let _ = fs::remove_dir_all(&temp);
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::path::Path;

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

    fn config_with_rom_root(roms: impl Into<PathBuf>) -> AppConfig {
        AppConfig {
            rom_paths: vec![roms.into()],
            ..AppConfig::default()
        }
    }

    fn system_sevenzip() -> Option<&'static str> {
        ["7z", "7zz", "7za"].into_iter().find(|program| {
            std::process::Command::new(program)
                .arg("i")
                .output()
                .is_ok()
        })
    }

    #[test]
    fn artwork_targets_prefer_configured_folders_and_fall_back_to_the_mame_root() {
        let mut config = config_with_rom_root("/home/player/mame/roms");
        assert_eq!(
            target_for(MediaPackKind::Snap, &config),
            PathBuf::from("/home/player/mame/snap")
        );

        config.snap_path = Some(PathBuf::from("/data/my-snaps"));
        assert_eq!(
            target_for(MediaPackKind::Snap, &config),
            PathBuf::from("/data/my-snaps")
        );

        config.title_path = Some(PathBuf::from("/data/EXTRAs/titles.zip"));
        assert_eq!(
            target_for(MediaPackKind::Titles, &config),
            PathBuf::from("/data/EXTRAs/titles")
        );
        config.title_path = Some(PathBuf::from("/data/EXTRAs/titles.7z"));
        assert_eq!(
            target_for(MediaPackKind::Titles, &config),
            PathBuf::from("/data/EXTRAs/titles")
        );

        config.icons_path = Some(PathBuf::from("/data/EXTRAs"));
        assert_eq!(
            target_for(MediaPackKind::Icons, &config),
            PathBuf::from("/data/EXTRAs")
        );

        let mut relative_artwork = AppConfig {
            artwork_path: Some(PathBuf::from("artwork")),
            ..AppConfig::default()
        };
        assert!(relative_artwork.home_path.is_none());
        assert!(
            media_root(&relative_artwork)
                .to_string_lossy()
                .ends_with("oxmameui/media")
        );
        relative_artwork.artwork_path = None;
        assert!(
            media_root(&relative_artwork)
                .to_string_lossy()
                .ends_with("oxmameui/media")
        );
    }

    #[test]
    fn inventory_invalidation_discards_in_flight_and_stale_results() {
        let mut manager = MediaPacksManager::new();
        let (tx, rx) = mpsc::channel();
        manager.inventory_generation = 4;
        manager.inventory_rx = Some(rx);

        let mut stale = HashMap::new();
        stale.insert(MediaPackKind::Snap, 7usize);
        tx.send((3, stale)).unwrap();
        manager.poll();
        assert_eq!(manager.availability(MediaPackKind::Snap), None);
        assert!(manager.inventory_stamp.is_none());

        manager.invalidate_inventory();
        assert_eq!(manager.inventory_generation, 5);
        assert!(!manager.is_inventory_scanning());
        assert!(manager.inventory_stamp.is_none());
    }

    #[test]
    fn flyer_metadata_keeps_nested_paths_and_rejects_traversal_or_control_characters() {
        let json = br#"{
            "files": [
                {"name": "flyers/pacman.png", "size": "123"},
                {"name": "flyers/../escape.png", "size": 5},
                {"name": "/absolute.png", "size": 5},
                {"name": "back\\slash.png", "size": 5},
                {"name": "bad\u0000name.png", "size": 5},
                {"name": "readme.txt", "size": 1},
                {"name": "flyers/other.png", "size": 9},
                {"name": "pacman.png", "size": 99}
            ]
        }"#;
        let files = parse_flyers_metadata(json).unwrap();
        assert_eq!(files.len(), 2);
        assert_eq!(files[0].file_name, "other.png");
        assert_eq!(files[0].archive_name, "flyers/other.png");
        assert_eq!(files[0].size, 9);
        assert_eq!(files[1].file_name, "pacman.png");
        assert_eq!(files[1].archive_name, "flyers/pacman.png");
        assert_eq!(files[1].size, 123);
        assert_eq!(
            encode_archive_path("flyers/pacman 1.png"),
            "flyers/pacman%201.png"
        );

        let huge = vec![
            FlyerFile {
                archive_name: "a.png".into(),
                file_name: "a.png".into(),
                size: u64::MAX,
            },
            FlyerFile {
                archive_name: "b.png".into(),
                file_name: "b.png".into(),
                size: 10,
            },
        ];
        assert_eq!(total_flyer_bytes(&huge), u64::MAX);
    }

    #[test]
    fn extracting_artwork_flattens_windows_separators_and_never_escapes_target() {
        let dir = tempfile::tempdir().unwrap();
        let archive = dir.path().join("pack.zip");
        write_zip_fixture(
            &archive,
            &[
                ("..\\windows\\escape.png", b"backslash"),
                ("../unix/escape.png", b"unix"),
                ("..", b"ignored"),
            ],
        );
        let target = dir.path().join("snap");
        fs::create_dir_all(&target).unwrap();

        let count = extract_images_from_zip(&archive, &target).unwrap();

        assert_eq!(count, 2);
        assert_eq!(fs::read(target.join("escape.png")).unwrap(), b"unix");
        assert!(!dir.path().join("windows").exists());
        assert!(!dir.path().join("escape.png").exists());
        assert_eq!(fs::read_dir(&target).unwrap().count(), 1);
    }

    #[test]
    fn replace_file_overwrites_existing_destination_without_leaving_partials() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("source.part");
        let destination = dir.path().join("image.png");
        fs::write(&source, b"new").unwrap();
        fs::write(&destination, b"old").unwrap();

        replace_file(&source, &destination).unwrap();

        assert_eq!(fs::read(&destination).unwrap(), b"new");
        assert!(!source.exists());
        assert!(replace_file(&dir.path().join("missing"), &destination).is_err());
        assert_eq!(fs::read(&destination).unwrap(), b"new");
    }

    #[test]
    fn sevenzip_listing_validation_rejects_traversal_absolute_and_symlink_entries() {
        let safe = "Path = snap/pacman.png\nAttributes = A -rw-r--r--\n\n";
        validate_7z_listing(safe).unwrap();

        assert!(validate_7z_listing("Path = ../escape.png\nAttributes = A -rw-r--r--\n").is_err());
        assert!(validate_7z_listing("Path = /etc/passwd\nAttributes = A -rw-r--r--\n").is_err());
        assert!(validate_7z_listing("Path = C:\\escape.png\nAttributes = A -rw-r--r--\n").is_err());
        assert!(validate_7z_listing("Path = snap/link\nAttributes = A lrwxrwxrwx\n").is_err());
        assert!(validate_7z_listing("Path = snap/file\nSymbolic Link = /etc/passwd\n").is_err());
    }

    #[test]
    fn extracting_artwork_flattens_nested_folders_and_drops_metadata() {
        let dir = tempfile::tempdir().unwrap();
        let archive = dir.path().join("pack.zip");
        write_zip_fixture(
            &archive,
            &[
                ("folders/Year_Snap.ini", b"metadata"),
                ("snap/pacman.png", b"png-bytes"),
                ("snap/nested/galaga.png", b"nested-png"),
            ],
        );
        let target = dir.path().join("snap");
        fs::create_dir_all(&target).unwrap();

        let count = extract_images_from_zip(&archive, &target).unwrap();

        assert_eq!(count, 2);
        assert_eq!(fs::read(target.join("pacman.png")).unwrap(), b"png-bytes");
        assert_eq!(fs::read(target.join("galaga.png")).unwrap(), b"nested-png");
        assert!(!target.join("folders").exists());
        assert_eq!(
            fs::read_dir(&target)
                .unwrap()
                .filter_map(Result::ok)
                .count(),
            2
        );
    }

    #[test]
    fn available_images_are_counted_in_folders_and_nested_pack_archives() {
        let dir = tempfile::tempdir().unwrap();
        let snap = dir.path().join("snap");
        fs::create_dir_all(snap.join("subdir")).unwrap();
        fs::write(snap.join("pacman.png"), b"png").unwrap();
        fs::write(snap.join("galaga.png"), b"png").unwrap();
        fs::write(snap.join("subdir").join("0000.png"), b"png").unwrap();
        fs::write(snap.join("Notes.txt"), b"txt").unwrap();
        let mut config = AppConfig {
            snap_path: Some(snap.clone()),
            ..AppConfig::default()
        };
        assert_eq!(count_available(MediaPackKind::Snap, &config), 3);

        let packs = dir.path().join("EXTRAs");
        fs::create_dir_all(&packs).unwrap();
        write_zip_fixture(
            &packs.join("titles.zip"),
            &[
                ("pacman.png", b"png"),
                ("folder.png/", b""),
                ("readme.txt", b"x"),
            ],
        );
        config.title_path = Some(packs);
        assert_eq!(count_available(MediaPackKind::Titles, &config), 1);
    }

    #[test]
    fn every_automatic_pack_declares_https_sources() {
        for kind in MediaPackKind::AUTO {
            assert!(kind.is_auto(), "{kind:?} should be automatic");
            if kind == MediaPackKind::Flyers {
                assert!(FLYERS_METADATA_URL.starts_with("https://"));
                assert!(FLYERS_BASE_URL.starts_with("https://"));
                continue;
            }
            let urls = kind.urls();
            assert!(!urls.is_empty(), "{kind:?} should expose download URLs");
            for url in urls {
                assert!(url.starts_with("https://"), "not HTTPS: {url}");
                assert!(url.ends_with(".zip"), "not a ZIP archive: {url}");
            }
        }
    }

    #[test]
    fn url_segments_escape_spaces_and_reserved_characters() {
        assert_eq!(url_segment("005.png"), "005.png");
        assert_eq!(url_segment("a b#c.png"), "a%20b%23c.png");
    }

    #[test]
    fn nested_7z_archives_are_unpacked_and_flattened_into_the_target() {
        let Some(sevenzip) = system_sevenzip() else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let payload = dir.path().join("payload");
        fs::create_dir_all(payload.join("snap")).unwrap();
        fs::write(payload.join("snap").join("pacman.png"), b"nested-png").unwrap();
        let nested = dir.path().join("snap.7z");
        let status = std::process::Command::new(sevenzip)
            .current_dir(&payload)
            .args(["a", "-t7z", nested.to_str().unwrap(), "snap/pacman.png"])
            .status()
            .unwrap();
        assert!(status.success());

        let archive = dir.path().join("fullset.zip");
        write_zip_fixture(&archive, &[("snap/snap.7z", &fs::read(&nested).unwrap())]);
        let target = dir.path().join("target");
        fs::create_dir_all(&target).unwrap();

        let count = extract_images_from_zip(&archive, &target).unwrap();

        assert_eq!(count, 1);
        assert_eq!(fs::read(target.join("pacman.png")).unwrap(), b"nested-png");
        assert!(!target.join("snap").exists());
    }
}
