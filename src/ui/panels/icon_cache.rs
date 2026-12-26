//! The small icons in front of the games, read when a game comes into view.

use crate::models::AppConfig;
use crate::utils::zip_pack::PackedFolder;
use eframe::egui;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

/// Icons that nobody looked at for this long are given up.
const KEPT_UNSEEN: Duration = Duration::from_secs(300);
/// How often to look for such icons.
const TIDY_EVERY: Duration = Duration::from_secs(60);

enum Icon {
    Reading,
    /// There is none for this game, or it cannot be read.
    Absent,
    Ready(egui::TextureHandle),
}

struct Entry {
    icon: Icon,
    seen: Instant,
}

/// Where the icons come from. Another folder or size needs other icons.
#[derive(PartialEq)]
struct Source {
    folder: PathBuf,
    size: u32,
}

/// An icon that was read: the game it is for, and the picture if there is one.
type Answer = (String, Option<egui::ColorImage>);

#[derive(Default)]
pub struct IconCache {
    entries: HashMap<String, Entry>,
    reading: usize,
    /// Replaced when the icons are thrown away, so that answers for the old
    /// ones have nowhere to go.
    answers: Option<(mpsc::Sender<Answer>, mpsc::Receiver<Answer>)>,
    source: Option<Source>,
    pack: Option<Arc<PackedFolder>>,
    tidied: Option<Instant>,
}

impl IconCache {
    /// The icon of a game that is on screen, if it is there already. If not, it
    /// is read; when too many are, the game asks again at the next frame.
    pub fn get(
        &mut self,
        ctx: &egui::Context,
        config: &AppConfig,
        game: &str,
    ) -> Option<egui::TextureHandle> {
        let folder = config.icons_path.as_ref()?;
        if !config.show_rom_icons {
            return None;
        }
        let size = config.icon_size;
        if (self.source.as_ref()).is_none_or(|old| old.folder != *folder || old.size != size) {
            self.clear_cache();
            let folder = folder.clone();
            self.source = Some(Source { folder, size });
        }
        if let Some(entry) = self.entries.get_mut(game) {
            entry.seen = Instant::now();
            return match &entry.icon {
                Icon::Ready(texture) => Some(texture.clone()),
                Icon::Reading | Icon::Absent => None,
            };
        }
        if config.preferences.performance.enable_lazy_icons && self.reading < readers() {
            self.read(ctx, folder, game, size);
        }
        None
    }

    fn read(&mut self, ctx: &egui::Context, folder: &std::path::Path, game: &str, size: u32) {
        let pack = self
            .pack
            .get_or_insert_with(|| Arc::new(PackedFolder::new(folder.to_owned(), "icons")));
        let pack = Arc::clone(pack);
        let answer = self.answers.get_or_insert_with(mpsc::channel).0.clone();
        let (ctx, name) = (ctx.clone(), game.to_owned());
        let reader = std::thread::Builder::new().name("icon".to_owned());
        let started = reader.spawn(move || {
            let picture = pack
                .read(&format!("{name}.ico"))
                .and_then(|bytes| decode(&bytes, size));
            if answer.send((name, picture)).is_ok() {
                ctx.request_repaint();
            }
        });
        // Without a thread the game asks again.
        if started.is_ok() {
            self.reading += 1;
            self.set(game.to_owned(), Icon::Reading);
        }
    }

    fn set(&mut self, game: String, icon: Icon) {
        let seen = Instant::now();
        self.entries.insert(game, Entry { icon, seen });
    }

    /// Take the icons that were read since the last frame, and now and then
    /// give up those that are not needed any more.
    pub fn update(&mut self, ctx: &egui::Context, config: &AppConfig) {
        let arrived: Vec<Answer> = (self.answers.iter())
            .flat_map(|(_, answers)| answers.try_iter())
            .collect();
        for (game, picture) in arrived {
            self.reading -= 1;
            let icon = picture.map_or(Icon::Absent, |picture| {
                let name = format!("icon of {game}");
                Icon::Ready(ctx.load_texture(name, picture, egui::TextureOptions::LINEAR))
            });
            self.set(game, icon);
        }
        let now = Instant::now();
        if now - *self.tidied.get_or_insert(now) >= TIDY_EVERY {
            self.tidied = Some(now);
            self.tidy(now, config.max_cached_icons);
        }
    }

    /// Give up what was not seen for long, then the longest unseen icons until
    /// there are no more than `most`.
    fn tidy(&mut self, now: Instant, most: usize) {
        self.entries.retain(|_, entry| {
            matches!(entry.icon, Icon::Reading) || now - entry.seen < KEPT_UNSEEN
        });
        let mut ready: Vec<(Instant, String)> = (self.entries.iter())
            .filter(|(_, entry)| matches!(entry.icon, Icon::Ready(_)))
            .map(|(game, entry)| (entry.seen, game.clone()))
            .collect();
        ready.sort();
        let too_many = ready.len().saturating_sub(most);
        for (_, game) in ready.drain(..too_many) {
            self.entries.remove(&game);
        }
    }

    /// Forget all icons, as the files may have changed.
    pub fn clear_cache(&mut self) {
        *self = Self::default();
    }
}

/// How many icons are read at the same time.
fn readers() -> usize {
    num_cpus::get().clamp(1, 8)
}

fn decode(bytes: &[u8], size: u32) -> Option<egui::ColorImage> {
    let icon = image::load_from_memory_with_format(bytes, image::ImageFormat::Ico).ok()?;
    let mut icon = icon.into_rgba8();
    if icon.dimensions() != (size, size) {
        icon = image::imageops::resize(&icon, size, size, image::imageops::Lanczos3);
    }
    let side = size as usize;
    Some(egui::ColorImage::from_rgba_unmultiplied([side; 2], &icon))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    /// A folder with a pack that has icons for these games.
    fn folder_with(games: &[&str]) -> (tempfile::TempDir, AppConfig) {
        let folder = tempfile::tempdir().unwrap();
        let mut icon = std::io::Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(16, 16, image::Rgba([200, 90, 30, 255]))
            .write_to(&mut icon, image::ImageFormat::Ico)
            .unwrap();
        let file = std::fs::File::create(folder.path().join("icons.zip")).unwrap();
        let mut pack = zip::ZipWriter::new(file);
        for game in games {
            let options = zip::write::SimpleFileOptions::default();
            pack.start_file(format!("{game}.ico"), options).unwrap();
            pack.write_all(icon.get_ref()).unwrap();
        }
        pack.finish().unwrap();
        let config = AppConfig {
            icons_path: Some(folder.path().to_owned()),
            show_rom_icons: true,
            ..AppConfig::default()
        };
        (folder, config)
    }

    fn wait(icons: &mut IconCache, ctx: &egui::Context, config: &AppConfig) {
        let start = Instant::now();
        while icons.reading > 0 {
            assert!(start.elapsed() < Duration::from_secs(30));
            std::thread::sleep(Duration::from_millis(1));
            icons.update(ctx, config);
        }
    }

    #[test]
    fn an_icon_is_read_once_and_has_the_chosen_size() {
        let (_folder, mut config) = folder_with(&["pacman"]);
        let ctx = egui::Context::default();
        let mut icons = IconCache::default();
        for _ in 0..3 {
            assert!(icons.get(&ctx, &config, "pacman").is_none());
        }
        assert_eq!(icons.reading, 1);
        icons.get(&ctx, &config, "galaga");
        wait(&mut icons, &ctx, &config);
        let icon = icons.get(&ctx, &config, "pacman").unwrap();
        assert_eq!(icon.size(), [config.icon_size as usize; 2]);
        // There is no icon, so it is not looked for again.
        assert!(icons.get(&ctx, &config, "galaga").is_none());
        assert_eq!(icons.reading, 0);

        config.icon_size += 8;
        assert!(icons.get(&ctx, &config, "pacman").is_none());
        wait(&mut icons, &ctx, &config);
        let icon = icons.get(&ctx, &config, "pacman").unwrap();
        assert_eq!(icon.size(), [config.icon_size as usize; 2]);

        config.show_rom_icons = false;
        assert!(icons.get(&ctx, &config, "pacman").is_none());
    }

    #[test]
    fn games_wait_when_many_icons_are_being_read() {
        let (_folder, config) = folder_with(&[]);
        let ctx = egui::Context::default();
        let mut icons = IconCache::default();
        for game in 0..100 {
            icons.get(&ctx, &config, &game.to_string());
        }
        assert_eq!(icons.reading, readers());
        assert_eq!(icons.entries.len(), readers());
    }

    #[test]
    fn an_icon_that_comes_after_the_cache_was_cleared_is_not_taken() {
        let (_folder, config) = folder_with(&["pacman"]);
        let ctx = egui::Context::default();
        let mut icons = IconCache::default();
        icons.get(&ctx, &config, "pacman");
        let late = icons.answers.as_ref().unwrap().0.clone();
        icons.clear_cache();
        assert!(late.send(("pacman".to_owned(), None)).is_err());
        icons.update(&ctx, &config);
        assert!(icons.entries.is_empty());
    }

    #[test]
    fn the_icons_seen_last_are_kept() {
        let ctx = egui::Context::default();
        let mut icons = IconCache::default();
        let now = Instant::now() + Duration::from_secs(1000);
        let texture = |name: &str| {
            let picture = egui::ColorImage::filled([1, 1], egui::Color32::RED);
            Icon::Ready(ctx.load_texture(name, picture, egui::TextureOptions::LINEAR))
        };
        for (game, icon, ago) in [
            ("old", texture("old"), 400),
            ("seen before", texture("seen before"), 50),
            ("seen now", texture("seen now"), 5),
            ("absent", Icon::Absent, 100),
            ("slow", Icon::Reading, 900),
        ] {
            let seen = now - Duration::from_secs(ago);
            icons.entries.insert(game.to_owned(), Entry { icon, seen });
        }
        icons.tidy(now, 1);
        let mut left: Vec<_> = icons.entries.keys().map(String::as_str).collect();
        left.sort_unstable();
        assert_eq!(left, ["absent", "seen now", "slow"]);
    }
}
