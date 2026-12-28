//! The pictures of a game: snapshot, title screen, flyer, cabinet and more.
//!
//! One thread reads and decodes them, since opening a large pack can take
//! seconds. The window asks for a picture on every pass in which it shows it,
//! and is woken when the picture is there.

use crate::models::AppConfig;
use crate::utils::zip_pack::PackedFolder;
use eframe::egui::{self, Color32, ColorImage, TextureHandle};
use std::collections::{HashMap, VecDeque};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};

const ENDINGS: [&str; 5] = ["png", "jpg", "jpeg", "bmp", "gif"];

/// Larger pictures are made smaller before they go to the graphics card.
const LONGEST_SIDE: usize = 2048;

/// How much the pictures held may take on the graphics card.
const HELD_BYTES: usize = 256 << 20;

/// A picture in a game's own archive larger than this is no picture.
const LARGEST_FILE: u64 = 64 << 20;

/// A picture not asked for in this many passes is out of view. The pass that
/// is going on may not have come to it yet, so one is too few.
const PASSES_IN_VIEW: u64 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ArtworkType {
    Screenshot,
    Title,
    Marquee,
    Flyer,
    Cabinet,
    Pcb,
    /// The logo of the game itself, cut out.
    Wheel,
}

/// How many types there are.
const TYPES: usize = 7;

impl ArtworkType {
    /// The folder set for each type and the name of its pack in MAME's EXTRAs,
    /// in the order of the types.
    fn places(config: &AppConfig) -> [(&Option<PathBuf>, &'static str); TYPES] {
        [
            (&config.snap_path, "snap"),
            (&config.title_path, "titles"),
            (&config.marquee_path, "marquees"),
            (&config.flyer_path, "flyers"),
            (&config.cabinet_path, "cabinets"),
            (&config.pcb_path, "pcb"),
            (&config.wheel_path, "wheel"),
        ]
    }

    /// The most pixels a picture of this type may be wide or high.
    fn longest_side(self) -> usize {
        match self {
            // Many are on the screen at once, and always small.
            Self::Wheel => 640,
            _ => LONGEST_SIDE,
        }
    }
}

/// Where the pictures of one type are.
struct Place {
    path: PathBuf,
    files: PackedFolder,
}

/// What is known about one picture.
#[derive(Default)]
struct Picture {
    state: PictureState,
    /// Stays when the picture itself is let go.
    color: Option<Color32>,
}

#[derive(Default)]
enum PictureState {
    #[default]
    NotHeld,
    Asked,
    Absent,
    Held(TextureHandle),
}

/// All pictures of one type in one place.
#[derive(Default)]
struct Shelf {
    place: Option<Arc<Place>>,
    by_game: HashMap<String, Picture>,
}

pub struct ArtworkLoader {
    shelves: [Shelf; TYPES],
    /// The pictures held, the oldest first.
    held: VecDeque<(ArtworkType, String)>,
    held_bytes: usize,
    most_bytes: usize,
    reader: Option<Reader>,
}

impl Default for ArtworkLoader {
    fn default() -> Self {
        Self {
            shelves: Default::default(),
            held: VecDeque::new(),
            held_bytes: 0,
            most_bytes: HELD_BYTES,
            reader: None,
        }
    }
}

impl ArtworkLoader {
    /// The picture if it is held. Else it is asked for; `is_loading` tells
    /// whether it can still come.
    pub fn load_artwork(
        &mut self,
        ctx: &egui::Context,
        game: &str,
        kind: ArtworkType,
        config: &AppConfig,
    ) -> Option<TextureHandle> {
        self.follow(config);
        self.take_answers(ctx);
        let pass = ctx.cumulative_pass_nr();
        if let Some(reader) = &self.reader {
            // Also when all is held: whatever still waits is then out of view.
            reader.desk.pass.fetch_max(pass, Ordering::Relaxed);
        }

        let shelf = &mut self.shelves[kind as usize];
        let place = shelf.place.as_ref()?;
        if !shelf.by_game.contains_key(game) {
            shelf.by_game.insert(game.to_owned(), Picture::default());
        }
        let picture = shelf.by_game.get_mut(game)?;
        match &picture.state {
            PictureState::Held(texture) => return Some(texture.clone()),
            PictureState::Absent => return None,
            PictureState::Asked | PictureState::NotHeld => {}
        }
        let is_new = matches!(picture.state, PictureState::NotHeld);
        picture.state = PictureState::Asked;

        let reader = self.reader.get_or_insert_with(|| Reader::start(ctx));
        if is_new {
            let largest = ctx.input(|input| input.max_texture_side);
            reader.desk.pass.fetch_max(pass, Ordering::Relaxed);
            reader.desk.add(Order {
                kind,
                game: game.to_owned(),
                place: Arc::clone(place),
                side: largest.min(kind.longest_side()),
                pass,
            });
        } else {
            reader.desk.renew(kind, game, pass);
        }
        None
    }

    /// Whether a picture is on its way.
    pub fn is_loading(&self, game: &str, kind: ArtworkType) -> bool {
        let picture = self.shelves[kind as usize].by_game.get(game);
        picture.is_some_and(|picture| matches!(picture.state, PictureState::Asked))
    }

    /// The colour that stands out in a picture that was held at some time.
    pub fn color(&self, game: &str, kind: ArtworkType) -> Option<Color32> {
        self.shelves[kind as usize].by_game.get(game)?.color
    }

    /// Look for everything again.
    pub fn clear_cache(&mut self) {
        for index in 0..TYPES {
            self.empty_shelf(index);
        }
    }

    fn empty_shelf(&mut self, index: usize) {
        // What is still being read belongs to the old place and is not taken.
        self.shelves[index] = Shelf::default();
        self.held.retain(|(kind, _)| *kind as usize != index);
        self.held_bytes = self.shelves.iter().map(Shelf::bytes).sum();
        if let Some(reader) = &self.reader {
            let mut orders = reader.desk.lock();
            orders.waiting.retain(|order| order.kind as usize != index);
        }
    }

    /// Start a type anew when the user chose another folder for it.
    fn follow(&mut self, config: &AppConfig) {
        for (index, (path, pack)) in ArtworkType::places(config).into_iter().enumerate() {
            let known = self.shelves[index].place.as_ref().map(|place| &place.path);
            if known == path.as_ref() {
                continue;
            }
            self.empty_shelf(index);
            self.shelves[index].place = path.as_ref().map(|path| {
                Arc::new(Place {
                    path: path.clone(),
                    files: PackedFolder::new(path.clone(), pack),
                })
            });
        }
    }

    fn take_answers(&mut self, ctx: &egui::Context) {
        while let Some(answer) = self
            .reader
            .as_ref()
            .and_then(|reader| reader.answers.try_recv().ok())
        {
            self.take(ctx, answer);
        }
    }

    fn take(&mut self, ctx: &egui::Context, Answer { order, result }: Answer) {
        let shelf = &mut self.shelves[order.kind as usize];
        let current = shelf.place.as_ref();
        if !current.is_some_and(|place| Arc::ptr_eq(place, &order.place)) {
            return;
        }
        let picture = shelf.by_game.entry(order.game.clone()).or_default();
        let decoded = match result {
            Reading::Done(decoded) => decoded,
            Reading::Absent => {
                picture.state = PictureState::Absent;
                return;
            }
            // Asked for again if it comes back into view.
            Reading::Skipped => {
                picture.state = PictureState::NotHeld;
                return;
            }
        };
        let name = format!("{:?} of {}", order.kind, order.game);
        let texture = ctx.load_texture(name, decoded.image, Default::default());
        self.held_bytes += texture.byte_size();
        picture.color = decoded.color;
        picture.state = PictureState::Held(texture);
        self.held.push_back((order.kind, order.game));
        self.let_go_of_the_oldest();
    }

    /// Get below the limit, but always keep the newest picture.
    fn let_go_of_the_oldest(&mut self) {
        while self.held_bytes > self.most_bytes && self.held.len() > 1 {
            let Some((kind, game)) = self.held.pop_front() else {
                return;
            };
            if let Some(picture) = self.shelves[kind as usize].by_game.get_mut(&game) {
                self.held_bytes -= picture.bytes();
                picture.state = PictureState::NotHeld;
            }
        }
    }
}

impl Picture {
    fn bytes(&self) -> usize {
        match &self.state {
            PictureState::Held(texture) => texture.byte_size(),
            _ => 0,
        }
    }
}

impl Shelf {
    fn bytes(&self) -> usize {
        self.by_game.values().map(Picture::bytes).sum()
    }
}

/// A picture to read.
struct Order {
    kind: ArtworkType,
    game: String,
    place: Arc<Place>,
    side: usize,
    /// The newest pass that asked for it.
    pass: u64,
}

struct Answer {
    order: Order,
    result: Reading,
}

enum Reading {
    Done(Decoded),
    Absent,
    /// No longer in view when its turn came.
    Skipped,
}

struct Decoded {
    image: ColorImage,
    color: Option<Color32>,
}

/// The thread that reads pictures. It ends when this is dropped.
struct Reader {
    desk: Arc<Desk>,
    answers: Receiver<Answer>,
}

impl Reader {
    fn start(ctx: &egui::Context) -> Self {
        let desk = Arc::new(Desk::default());
        let (sender, answers) = channel();
        let (its_desk, ctx) = (Arc::clone(&desk), ctx.clone());
        std::thread::spawn(move || its_desk.serve(&sender, &ctx));
        Self { desk, answers }
    }
}

impl Drop for Reader {
    fn drop(&mut self) {
        self.desk.lock().closed = true;
        self.desk.changed.notify_all();
    }
}

/// Where the window leaves its orders.
#[derive(Default)]
struct Desk {
    orders: Mutex<Orders>,
    changed: Condvar,
    /// The newest pass that asked for any picture.
    pass: AtomicU64,
}

#[derive(Default)]
struct Orders {
    waiting: Vec<Order>,
    closed: bool,
}

impl Orders {
    /// The order to serve now. The newest pass goes first, as it asked for
    /// what is on the screen, and what it asked for first is at the top.
    fn next(&mut self) -> Option<Order> {
        let waiting = self.waiting.iter().enumerate();
        // `max_by_key` gives the last of equals, so the first is made last.
        let (position, _) = waiting.rev().max_by_key(|(_, order)| order.pass)?;
        Some(self.waiting.remove(position))
    }
}

impl Desk {
    fn lock(&self) -> MutexGuard<'_, Orders> {
        self.orders.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn add(&self, order: Order) {
        self.lock().waiting.push(order);
        self.changed.notify_all();
    }

    /// Note that an order that may still wait was asked for again.
    fn renew(&self, kind: ArtworkType, game: &str, pass: u64) {
        let mut orders = self.lock();
        let same = |order: &&mut Order| order.kind == kind && order.game == game;
        if let Some(order) = orders.waiting.iter_mut().find(same) {
            order.pass = pass;
        }
    }

    /// The next order, once there is one. `None` when the desk is closed.
    fn wait(&self) -> Option<Order> {
        let mut orders = self
            .changed
            .wait_while(self.lock(), |orders| {
                !orders.closed && orders.waiting.is_empty()
            })
            .unwrap_or_else(PoisonError::into_inner);
        if orders.closed { None } else { orders.next() }
    }

    fn serve(&self, answers: &Sender<Answer>, ctx: &egui::Context) {
        while let Some(order) = self.wait() {
            // Passes are counted, not seconds: a window at rest makes none
            // and still wants what it asked for last.
            let in_view = order.pass + PASSES_IN_VIEW > self.pass.load(Ordering::Relaxed);
            let result = if !in_view {
                Reading::Skipped
            } else if let Some(decoded) = order.read().and_then(|file| decode(&file, order.side)) {
                Reading::Done(decoded)
            } else {
                Reading::Absent
            };
            if answers.send(Answer { order, result }).is_err() {
                break;
            }
            ctx.request_repaint();
        }
    }
}

impl Order {
    /// The file with the picture.
    fn read(&self) -> Option<Vec<u8>> {
        let Place { path, files } = &*self.place;
        let named_like_game = || {
            let mut names = ENDINGS
                .iter()
                .map(|ending| format!("{}.{ending}", self.game));
            names.find_map(|name| files.read(&name))
        };
        if files.pack_path().is_some() {
            // The other archives here are packs too, and one can have the
            // name of a game, such as `versus.zip`.
            return named_like_game();
        }
        from_own_archive(&path.join(format!("{}.zip", self.game)), &self.game)
            .or_else(named_like_game)
            .or_else(|| {
                (self.kind == ArtworkType::Screenshot)
                    .then(|| from_own_folder(&path.join(&self.game), &self.game))?
            })
    }
}

fn has_picture_ending(name: &str) -> bool {
    let ending = Path::new(name)
        .extension()
        .and_then(|ending| ending.to_str());
    ending.is_some_and(|ending| {
        ENDINGS
            .iter()
            .any(|known| known.eq_ignore_ascii_case(ending))
    })
}

/// The picture in a folder with snapshots of one game. MAME numbers those it
/// makes, so the last is the newest; one with the name of the game was chosen.
fn from_own_folder(folder: &Path, game: &str) -> Option<Vec<u8>> {
    let rank = |path: &Path| {
        let stem = path.file_stem()?.to_str()?;
        if stem.eq_ignore_ascii_case(game) {
            return Some(u64::MAX);
        }
        stem.parse().ok()
    };
    let paths = folder.read_dir().ok()?.flatten().map(|entry| entry.path());
    let pictures = paths.filter(|path| path.to_str().is_some_and(has_picture_ending));
    let ranked = pictures.filter_map(|path| Some((rank(&path)?, path)));
    std::fs::read(ranked.max()?.1).ok()
}

/// The picture in an archive with files of one game. The best is one with the
/// name of the game, then one with the name in it, then MAME's first snapshot,
/// then the only file.
fn from_own_archive(path: &Path, game: &str) -> Option<Vec<u8>> {
    let mut archive = zip::ZipArchive::new(std::fs::File::open(path).ok()?).ok()?;
    let game = game.to_lowercase();
    let is_alone = archive.len() == 1;
    let mut best = None;
    for index in 0..archive.len() {
        let Ok(entry) = archive.by_index_raw(index) else {
            continue;
        };
        let Some(name) = entry.name().ok().map(|name| name.to_lowercase()) else {
            continue;
        };
        if !has_picture_ending(&name) {
            continue;
        }
        let stem = Path::new(&name).file_stem().and_then(|stem| stem.to_str());
        let rank = match stem {
            Some(stem) if stem == game => 3,
            _ if name.contains(&game) => 2,
            Some("0000") => 1,
            _ if is_alone => 0,
            _ => continue,
        };
        if best.is_none_or(|(highest, _)| rank > highest) {
            best = Some((rank, index));
        }
    }
    let mut picture = Vec::new();
    let entry = archive.by_index(best?.1).ok()?;
    entry.take(LARGEST_FILE).read_to_end(&mut picture).ok()?;
    Some(picture)
}

fn decode(file: &[u8], longest: usize) -> Option<Decoded> {
    let mut picture = image::load_from_memory(file).ok()?;
    let longest = u32::try_from(longest).ok()?;
    if picture.width().max(picture.height()) > longest {
        picture = picture.thumbnail(longest, longest);
    }
    let pixels = picture.into_rgba8();
    let size = [pixels.width() as usize, pixels.height() as usize];
    Some(Decoded {
        color: striking_color(&pixels),
        image: ColorImage::from_rgba_unmultiplied(size, &pixels),
    })
}

/// The mean colour of the hue that stands out most in a picture, where vivid
/// pixels count more than pale and dark ones. A grey picture has none.
fn striking_color(pixels: &image::RgbaImage) -> Option<Color32> {
    /// The circle of hues is cut in this many parts.
    const PARTS: usize = 24;
    /// About so many pixels are enough.
    const PROBES: usize = 4096;
    /// Pixels less vivid than this are taken as grey.
    const PALE: f32 = 0.05;

    #[derive(Clone, Copy, Default)]
    struct Part {
        weight: f32,
        sum: [f32; 3],
    }
    let mut parts = [Part::default(); PARTS];
    let mut probed = 0;
    let step = (pixels.pixels().len() / PROBES).max(1);
    let opaque = pixels.pixels().step_by(step).filter(|pixel| pixel[3] > 127);
    for &image::Rgba([r, g, b, _]) in opaque {
        probed += 1;
        let color = egui::ecolor::Hsva::from_srgb([r, g, b]);
        let vivid = color.s.powi(2) * color.v;
        if vivid >= PALE {
            let part = &mut parts[(color.h * PARTS as f32) as usize % PARTS];
            part.weight += vivid;
            for (sum, value) in part.sum.iter_mut().zip([r, g, b]) {
                *sum += vivid * f32::from(value);
            }
        }
    }
    let Part { weight, sum } = parts
        .into_iter()
        .max_by(|a, b| a.weight.total_cmp(&b.weight))?;
    let stands_out = weight > 0.0 && weight >= probed as f32 / 100.0;
    let [r, g, b] = sum.map(|sum| (sum / weight).round() as u8);
    stands_out.then_some(Color32::from_rgb(r, g, b))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ArtworkType::{Flyer, Pcb, Screenshot, Title, Wheel};
    use std::io::Write;
    use std::time::Duration;

    const PATIENCE: Duration = Duration::from_secs(30);

    fn png(width: u32, height: u32) -> Vec<u8> {
        let blue = image::RgbaImage::from_pixel(width, height, image::Rgba([24, 120, 220, 255]));
        let mut file = std::io::Cursor::new(Vec::new());
        blue.write_to(&mut file, image::ImageFormat::Png).unwrap();
        file.into_inner()
    }

    fn zip(path: PathBuf, files: &[(&str, Vec<u8>)]) {
        let mut writer = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        for (name, bytes) in files {
            let options = zip::write::SimpleFileOptions::default();
            writer.start_file(*name, options).unwrap();
            writer.write_all(bytes).unwrap();
        }
        writer.finish().unwrap();
    }

    /// A folder with pictures, and a window without a screen that shows them.
    struct Window {
        folder: tempfile::TempDir,
        ctx: egui::Context,
        woken: Receiver<()>,
        loader: ArtworkLoader,
        config: AppConfig,
    }

    impl Window {
        fn new() -> Self {
            let ctx = egui::Context::default();
            let (wake, woken) = channel();
            ctx.set_request_repaint_callback(move |_| {
                let _ = wake.send(());
            });
            let folder = tempfile::tempdir().unwrap();
            let here = Some(folder.path().to_path_buf());
            let config = AppConfig {
                snap_path: here.clone(),
                flyer_path: here,
                ..AppConfig::default()
            };
            Self {
                folder,
                ctx,
                woken,
                loader: ArtworkLoader::default(),
                config,
            }
        }

        fn path(&self, name: &str) -> PathBuf {
            self.folder.path().join(name)
        }

        fn write(&self, name: &str, width: u32, height: u32) {
            let path = self.path(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, png(width, height)).unwrap();
        }

        fn show(&mut self, game: &str, kind: ArtworkType) -> Option<[usize; 2]> {
            let mut size = None;
            let _ = self.ctx.clone().run(Default::default(), |ctx| {
                let texture = self.loader.load_artwork(ctx, game, kind, &self.config);
                size = texture.map(|texture| texture.size());
            });
            size
        }

        /// Show until the picture is there or known to be absent.
        fn see(&mut self, game: &str, kind: ArtworkType) -> Option<[usize; 2]> {
            loop {
                let size = self.show(game, kind);
                if size.is_some() || !self.loader.is_loading(game, kind) {
                    return size;
                }
                let woken = self.woken.recv_timeout(PATIENCE);
                woken.expect("the window is woken for each answer");
            }
        }
    }

    #[test]
    fn packs_are_found_in_their_folder_or_by_their_path() {
        let mut window = Window::new();
        zip(
            window.path("snap.zip"),
            &[("pacman.png", png(4, 3)), ("galaga.png", png(2, 2))],
        );
        zip(window.path("titles.zip"), &[("pacman.png", png(8, 6))]);
        zip(window.path("versus.zip"), &[("sf2.png", png(9, 9))]);
        window.config.title_path = Some(window.path("titles.zip"));

        assert_eq!(window.show("pacman", Screenshot), None);
        assert!(window.loader.is_loading("pacman", Screenshot));
        for (game, kind, size) in [
            ("pacman", Screenshot, Some([4, 3])),
            ("galaga", Screenshot, Some([2, 2])),
            ("pacman", Title, Some([8, 6])),
            ("dkong", Screenshot, None),
            ("pacman", Flyer, None),
            // The pack with this name is not the archive of the game.
            ("versus", Screenshot, None),
            // No folder is set for it.
            ("pacman", Pcb, None),
        ] {
            assert_eq!(window.see(game, kind), size, "{kind:?} of {game}");
            assert!(!window.loader.is_loading(game, kind));
        }
    }

    #[test]
    fn each_game_can_have_a_file_an_archive_or_a_folder() {
        let mut window = Window::new();
        window.write("pacman.png", 4, 3);
        let files = [
            ("readme.txt", b"text".to_vec()),
            ("0000.png", png(1, 1)),
            ("GALAGA.PNG", png(5, 5)),
        ];
        zip(window.path("galaga.zip"), &files);
        zip(window.path("qix.zip"), &files[..2]);
        zip(window.path("pong.zip"), &[("a.png", png(3, 3))]);
        zip(window.path("asteroid.zip"), &files[..1]);
        window.write("dkong/0000.png", 1, 1);
        window.write("dkong/0010.png", 6, 6);
        window.write("dkong/0002.png", 2, 2);
        window.write("tempest/0010.png", 6, 6);
        window.write("tempest/tempest.png", 7, 7);

        for (game, size) in [
            ("pacman", Some([4, 3])),
            ("galaga", Some([5, 5])),
            ("qix", Some([1, 1])),
            ("pong", Some([3, 3])),
            ("asteroid", None),
            ("dkong", Some([6, 6])),
            ("tempest", Some([7, 7])),
        ] {
            assert_eq!(window.see(game, Screenshot), size, "{game}");
        }
        // Only snapshots are kept in folders.
        assert_eq!(window.see("dkong", Flyer), None);
    }

    #[test]
    fn pictures_are_held_within_limits() {
        let mut window = Window::new();
        window.write("wide.png", 2 * LONGEST_SIDE as u32, 100);
        assert_eq!(window.see("wide", Flyer), Some([LONGEST_SIDE, 50]));
        window.loader.clear_cache();
        assert_eq!(window.loader.held_bytes, 0);

        window.loader.most_bytes = 2 * 10 * 10 * 4;
        for game in ["one", "two", "three"] {
            window.write(&format!("{game}.png"), 10, 10);
            assert_eq!(window.see(game, Flyer), Some([10, 10]));
        }
        assert_eq!(window.loader.held_bytes, window.loader.most_bytes);
        let held: Vec<_> = window.loader.held.iter().map(|(_, game)| game).collect();
        assert_eq!(held, ["two", "three"]);
        // Its colour is still known, and it can be shown again.
        assert!(window.loader.color("one", Flyer).is_some());
        assert_eq!(window.see("one", Flyer), Some([10, 10]));
    }

    #[test]
    fn wheel_logos_are_found_and_kept_small() {
        let mut window = Window::new();
        window.write("logos/pacman.png", 400, 150);
        window.write("logos/galaga.png", 1280, 400);
        assert_eq!(window.see("pacman", Wheel), None);
        window.config.wheel_path = Some(window.path("logos"));
        assert_eq!(window.see("pacman", Wheel), Some([400, 150]));
        assert_eq!(window.see("galaga", Wheel), Some([640, 200]));
        assert_eq!(window.see("dkong", Wheel), None);
        zip(window.path("wheel.zip"), &[("dkong.png", png(40, 15))]);
        window.config.wheel_path = Some(window.path("wheel.zip"));
        assert_eq!(window.see("dkong", Wheel), Some([40, 15]));
    }

    #[test]
    fn another_folder_is_searched_for_what_was_absent() {
        let mut window = Window::new();
        window.write("other/pacman.png", 4, 3);
        window.write("galaga.png", 5, 5);
        assert_eq!(window.see("pacman", Screenshot), None);
        assert_eq!(window.see("galaga", Flyer), Some([5, 5]));

        window.config.snap_path = Some(window.path("other"));
        assert_eq!(window.see("pacman", Screenshot), Some([4, 3]));
        // The type that stayed where it was keeps its pictures.
        assert_eq!(window.show("galaga", Flyer), Some([5, 5]));
    }

    #[test]
    fn an_answer_from_the_folder_before_is_not_taken() {
        let mut window = Window::new();
        window.show("pacman", Screenshot);
        let place = window.loader.shelves[Screenshot as usize].place.clone();
        window.config.snap_path = Some(window.path("other"));
        window.show("galaga", Screenshot);
        let order = Order {
            kind: Screenshot,
            game: "galaga".to_owned(),
            place: place.unwrap(),
            side: 10,
            pass: 0,
        };
        let result = Reading::Done(decode(&png(2, 2), 10).unwrap());
        let ctx = window.ctx.clone();
        window.loader.take(&ctx, Answer { order, result });
        assert!(window.loader.is_loading("galaga", Screenshot));
        assert!(window.loader.held.is_empty());
    }

    #[test]
    fn what_is_in_view_is_read_first_from_top_to_bottom() {
        let place = Arc::new(Place {
            path: PathBuf::new(),
            files: PackedFolder::new(PathBuf::new(), "snap"),
        });
        let desk = Desk::default();
        for (game, pass) in [("a", 1), ("b", 3), ("c", 3), ("d", 1), ("e", 2)] {
            desk.add(Order {
                kind: Screenshot,
                game: game.to_owned(),
                place: Arc::clone(&place),
                side: 1,
                pass,
            });
        }
        desk.renew(Screenshot, "d", 4);
        desk.renew(Flyer, "a", 4);
        let order: String = std::iter::from_fn(|| desk.lock().next())
            .map(|order| order.game)
            .collect();
        assert_eq!(order, "dbcea");
    }

    /// Reading a named pipe takes until something is written to it.
    #[cfg(unix)]
    #[test]
    fn a_slow_file_does_not_hold_up_the_window_and_what_left_the_view_is_skipped() {
        let mut window = Window::new();
        let slow = window.path("slow.png");
        let made = std::process::Command::new("mkfifo").arg(&slow).status();
        assert!(made.unwrap().success());
        // A pipe is no loose file, so it is read as a snapshot in a folder.
        std::fs::create_dir(window.path("slow")).unwrap();
        std::fs::rename(&slow, window.path("slow/slow.png")).unwrap();
        for game in ["second", "third", "fourth"] {
            window.write(&format!("{game}.png"), 4, 3);
        }

        window.show("slow", Screenshot);
        let desk = Arc::clone(&window.loader.reader.as_ref().unwrap().desk);
        while !desk.lock().waiting.is_empty() {
            std::thread::sleep(Duration::from_millis(1));
        }
        for game in ["second", "third", "fourth"] {
            assert_eq!(window.show(game, Screenshot), None);
        }
        assert_eq!(desk.lock().waiting.len(), 3);

        std::fs::write(window.path("slow/slow.png"), png(2, 2)).unwrap();
        assert_eq!(window.see("fourth", Screenshot), Some([4, 3]));
        while window.loader.is_loading("second", Screenshot) {
            window.woken.recv_timeout(PATIENCE).unwrap();
            window.show("fourth", Screenshot);
        }
        let second = &window.loader.shelves[Screenshot as usize].by_game["second"];
        assert!(matches!(second.state, PictureState::NotHeld));
        assert_eq!(window.see("second", Screenshot), Some([4, 3]));
    }

    #[test]
    fn the_striking_colour_is_vivid() {
        let picture = |colors: &[([u8; 3], usize)]| {
            let pixels = colors.iter().flat_map(|([r, g, b], count)| {
                std::iter::repeat_n([*r, *g, *b, 255], *count).flatten()
            });
            let pixels: Vec<u8> = pixels.collect();
            image::RgbaImage::from_raw((pixels.len() / 4) as u32, 1, pixels).unwrap()
        };
        let mostly_dark = [
            ([20, 20, 22], 700),
            ([230, 30, 40], 200),
            ([30, 60, 220], 100),
        ];
        assert_eq!(
            striking_color(&picture(&mostly_dark)),
            Some(Color32::from_rgb(230, 30, 40))
        );
        assert_eq!(striking_color(&picture(&[([128; 3], 50)])), None);
        assert_eq!(striking_color(&picture(&[])), None);
    }
}
