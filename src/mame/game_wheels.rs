//! Makes the wheel logos of the games: cut out of the title screen where its
//! background has one colour, else drawn from the title of the game.

use super::media_packs::{self, MediaPackKind};
use crate::models::{AppConfig, Game};
use crate::utils::zip_pack::PackedFolder;
use ab_glyph::{Font, FontRef, PxScale, ScaleFont, point};
use anyhow::{Context, Result, bail};
use image::{Rgb, RgbImage, Rgba, RgbaImage};
use rayon::prelude::*;
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread::JoinHandle;

/// The usual width of a wheel logo.
const WIDTH: u32 = 400;

/// Written into the logos made here, so that no other is ever replaced.
const MARK: (&str, &str) = ("Software", "OxMameUI wheel");

const ENDINGS: [&str; 5] = ["png", "jpg", "jpeg", "bmp", "gif"];

/// SHA-256 of the upper half of the picture with the logo of MAME that stands
/// for "This set has no Title Snapshot".
const PLACEHOLDER: &str = "d073bafbe96efa7a0e2ed28b40b39821d7bbf3378a6a38da9b43cccdc8648566";

const FONT: &[u8] = include_bytes!("../../assets/fonts/aileron/Aileron-Bold.otf");

/// Top and bottom colours of drawn titles.
const GRADIENTS: [[[u8; 3]; 2]; 6] = [
    [[255, 244, 120], [240, 70, 20]],
    [[190, 240, 255], [30, 90, 230]],
    [[225, 255, 150], [20, 150, 60]],
    [[255, 215, 240], [215, 30, 130]],
    [[255, 255, 255], [240, 160, 20]],
    [[235, 215, 255], [120, 50, 220]],
];

/// How the logos asked for turned out.
#[derive(Debug, Default, PartialEq)]
pub struct Outcome {
    pub cut_out: usize,
    pub drawn: usize,
    /// Games that had a logo, which was left alone.
    pub kept: usize,
    /// Set name and reason.
    pub failed: Vec<(String, String)>,
    pub folder: PathBuf,
}

impl Outcome {
    pub fn made(&self) -> usize {
        self.cut_out + self.drawn
    }
}

enum Made {
    CutOut,
    Drawn,
    Kept,
}

#[derive(Default)]
pub struct GameWheels {
    running: Option<Running>,
}

struct Running {
    result: Receiver<Outcome>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for Running {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl GameWheels {
    pub fn is_running(&self) -> bool {
        self.running.is_some()
    }

    /// Make logos in the background. `force` makes those again that were made
    /// here before.
    pub fn start(&mut self, config: &AppConfig, games: Vec<Game>, force: bool) -> Result<()> {
        if self.is_running() {
            bail!("Wheel logos are being made already");
        }
        let folder = wheel_folder(config)?;
        let titles = media_packs::current_location(MediaPackKind::Titles, config);
        let stop = Arc::new(AtomicBool::new(false));
        let (sender, result) = mpsc::channel();
        let its_stop = Arc::clone(&stop);
        let thread = std::thread::spawn(move || {
            let titles = PackedFolder::new(titles, "titles");
            let _ = sender.send(make_all(&titles, folder, &games, force, &its_stop));
        });
        self.running = Some(Running {
            result,
            stop,
            thread: Some(thread),
        });
        Ok(())
    }

    /// The outcome, given once.
    pub fn poll(&mut self) -> Option<Outcome> {
        let outcome = match self.running.as_ref()?.result.try_recv() {
            Ok(outcome) => outcome,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Outcome {
                failed: vec![(String::new(), "The work stopped unexpectedly".to_owned())],
                ..Outcome::default()
            },
        };
        self.running = None;
        Some(outcome)
    }
}

/// The folder to write to. Logos that are only in an archive would no longer
/// be found once there is a folder beside it.
fn wheel_folder(config: &AppConfig) -> Result<PathBuf> {
    let location = media_packs::current_location(MediaPackKind::Wheels, config);
    if location.is_dir() {
        return Ok(location);
    }
    let pack = PackedFolder::new(location.clone(), "wheel");
    if location.is_file() || pack.pack_path().is_some() {
        bail!(
            "The wheel logos are in an archive ({}). Extract it, or choose a folder in the settings",
            pack.pack_path().unwrap_or(&location).display()
        );
    }
    fs::create_dir_all(&location)
        .with_context(|| format!("Could not create {}", location.display()))?;
    Ok(location)
}

fn make_all(
    titles: &PackedFolder,
    folder: PathBuf,
    games: &[Game],
    force: bool,
    stop: &AtomicBool,
) -> Outcome {
    let wheels = PackedFolder::new(folder.clone(), "wheel");
    let results: Vec<_> = games
        .par_iter()
        .filter(|_| !stop.load(Ordering::Relaxed))
        .map(|game| (game, make(titles, &wheels, &folder, game, force)))
        .collect();
    let mut outcome = Outcome {
        folder,
        ..Outcome::default()
    };
    for (game, result) in results {
        match result {
            Ok(Made::CutOut) => outcome.cut_out += 1,
            Ok(Made::Drawn) => outcome.drawn += 1,
            Ok(Made::Kept) => outcome.kept += 1,
            Err(error) => outcome
                .failed
                .push((game.name.clone(), format!("{error:#}"))),
        }
    }
    outcome
}

fn make(
    titles: &PackedFolder,
    wheels: &PackedFolder,
    folder: &Path,
    game: &Game,
    force: bool,
) -> Result<Made> {
    let mut existing = ENDINGS
        .iter()
        .filter_map(|ending| wheels.read(&format!("{}.{ending}", game.name)));
    if existing.any(|bytes| !force || !is_ours(&bytes)) {
        return Ok(Made::Kept);
    }
    let cut = title_screen(titles, game).and_then(|screen| cut_out(&screen));
    let (picture, made) = match cut {
        Some(logo) => (logo, Made::CutOut),
        None => (draw_title(game)?, Made::Drawn),
    };
    let file = folder.join(format!("{}.png", game.name));
    // Nobody finds half a picture when the program is stopped.
    let unfinished = folder.join(format!(".{}.png.part", game.name));
    let written = fs::write(&unfinished, encode(&picture)?)
        .and_then(|()| fs::rename(&unfinished, &file))
        .with_context(|| format!("Could not write {}", file.display()));
    if written.is_err() {
        let _ = fs::remove_file(&unfinished);
    }
    written.map(|()| made)
}

/// The title screen of the game, or that of its parent.
fn title_screen(titles: &PackedFolder, game: &Game) -> Option<RgbImage> {
    let names = std::iter::once(game.name.as_str()).chain(game.parent.as_deref());
    let bytes = names
        .flat_map(|name| ENDINGS.iter().map(move |ending| format!("{name}.{ending}")))
        .find_map(|name| titles.read(&name))?;
    Some(image::load_from_memory(&bytes).ok()?.to_rgb8())
}

fn is_ours(bytes: &[u8]) -> bool {
    let Ok(reader) = png::Decoder::new(Cursor::new(bytes)).read_info() else {
        return false;
    };
    let mut texts = reader.info().uncompressed_latin1_text.iter();
    texts.any(|text| (text.keyword.as_str(), text.text.as_str()) == MARK)
}

fn encode(picture: &RgbaImage) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, picture.width(), picture.height());
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.add_text_chunk(MARK.0.to_owned(), MARK.1.to_owned())?;
    let mut writer = encoder.write_header()?;
    writer.write_image_data(picture.as_raw())?;
    writer.finish()?;
    Ok(bytes)
}

/// Pixels that belong together, with the box around them.
#[derive(Debug, Clone, Copy)]
struct Block {
    label: usize,
    left: usize,
    top: usize,
    right: usize,
    bottom: usize,
    pixels: usize,
    /// The most rows with ink that follow each other. Several lines of small
    /// text are high together, but not one by one.
    line: usize,
}

impl Block {
    fn width(&self) -> usize {
        self.right - self.left
    }

    fn height(&self) -> usize {
        self.bottom - self.top
    }

    fn include(&mut self, other: &Self) {
        self.left = self.left.min(other.left);
        self.top = self.top.min(other.top);
        self.right = self.right.max(other.right);
        self.bottom = self.bottom.max(other.bottom);
    }
}

/// The logo of a title screen, if its background is flat and it is clear which
/// part is the logo.
fn cut_out(screen: &RgbImage) -> Option<RgbaImage> {
    let (width, height) = (screen.width() as usize, screen.height() as usize);
    if width < 64 || height < 64 || is_placeholder(screen) {
        return None;
    }
    let background = flat_background(screen)?;
    let ink: Vec<bool> = screen.pixels().map(|pixel| *pixel != background).collect();
    // Sizes below are for a screen of 224 lines.
    let unit = (width.min(height) as f32 / 224.0).max(1.0);
    let size = |pixels: f32| (pixels * unit) as usize;
    let grown = grow(&ink, width, height, size(6.0), size(2.0));
    let (labels, blocks) = find_blocks(&grown, &ink, width, height);

    let is_logo = |block: &&Block| {
        block.height() >= size(18.0)
            && block.line >= size(14.0)
            && block.height() * 2 <= height
            && block.width() * 10 >= width * 3
            && block.width() * 5 >= block.height() * 6
    };
    let weight = |block: &Block| {
        let is_high = (block.top + block.bottom) * 10 < height * 12;
        block.width() * block.height() * if is_high { 2 } else { 1 }
    };
    let logo = blocks
        .iter()
        .filter(is_logo)
        .max_by_key(|block| weight(block))?;
    // Something larger that cannot be the logo: this may be the maker's.
    if blocks
        .iter()
        .any(|block| block.pixels * 5 > logo.pixels * 6)
    {
        return None;
    }

    // Other lines of the title, and what stands between its letters.
    let mut area = *logo;
    let mut kept = vec![logo.label];
    loop {
        let next = blocks.iter().find(|block| {
            let beside =
                block.left <= area.right + size(8.0) && area.left <= block.right + size(8.0);
            let near = block.top <= area.bottom + size(20.0)
                && area.top <= block.bottom + size(20.0)
                && block.line >= size(14.0);
            let within =
                block.top + size(4.0) >= area.top && block.bottom <= area.bottom + size(4.0);
            !kept.contains(&block.label) && beside && (near || within)
        });
        let Some(next) = next else { break };
        area.include(next);
        kept.push(next.label);
    }
    let (wide, high) = (area.width(), area.height());
    if wide * 5 < high * 6 || high * 100 > height * 55 {
        return None;
    }

    let mut inked = 0;
    let mut logo = RgbaImage::new(wide as u32, high as u32);
    for (x, y, pixel) in logo.enumerate_pixels_mut() {
        let (from_x, from_y) = (area.left + x as usize, area.top + y as usize);
        let at = from_y * width + from_x;
        if ink[at] && kept.contains(&labels[at]) {
            let Rgb([r, g, b]) = *screen.get_pixel(from_x as u32, from_y as u32);
            *pixel = Rgba([r, g, b, 255]);
            inked += 1;
        }
    }
    // Thin lines are a drawing or a table.
    (inked * 100 >= wide * high * 12).then(|| to_wheel_size(&logo, stretch(width, height)))
}

/// Most screens are 4:3 or, upright, 3:4, whatever their pixels say.
fn stretch(width: usize, height: usize) -> f32 {
    let shape = width as f32 / height as f32;
    if (1.1..=1.75).contains(&shape) {
        4.0 / 3.0 / shape
    } else if (0.57..=0.91).contains(&shape) {
        0.75 / shape
    } else {
        1.0
    }
}

fn is_placeholder(screen: &RgbImage) -> bool {
    if screen.dimensions() != (640, 480) {
        return false;
    }
    let half = &screen.as_raw()[..screen.as_raw().len() / 2];
    crate::utils::hash::to_hex(&Sha256::digest(half)) == PLACEHOLDER
}

/// The colour of nearly the whole border and of much of the picture.
fn flat_background(screen: &RgbImage) -> Option<Rgb<u8>> {
    let (width, height) = screen.dimensions();
    let border: Vec<Rgb<u8>> = (0..width)
        .flat_map(|x| [(x, 0), (x, height - 1)])
        .chain((0..height).flat_map(|y| [(0, y), (width - 1, y)]))
        .map(|(x, y)| *screen.get_pixel(x, y))
        .collect();
    let mut counts = std::collections::HashMap::new();
    for color in &border {
        *counts.entry(color.0).or_insert(0_usize) += 1;
    }
    let (color, count) = counts.into_iter().max_by_key(|(_, count)| *count)?;
    let color = Rgb(color);
    let total = (width * height) as usize;
    let covered = screen.pixels().filter(|pixel| **pixel == color).count();
    (count * 10 >= border.len() * 9 && covered * 100 >= total * 35).then_some(color)
}

/// Every pixel with ink at most `by_x` and `by_y` away.
fn grow(ink: &[bool], width: usize, height: usize, by_x: usize, by_y: usize) -> Vec<bool> {
    let mut rows = vec![false; ink.len()];
    for y in 0..height {
        for x in (0..width).filter(|x| ink[y * width + x]) {
            let end = (x + by_x + 1).min(width);
            rows[y * width + x.saturating_sub(by_x)..y * width + end].fill(true);
        }
    }
    let mut grown = vec![false; ink.len()];
    for y in 0..height {
        for from in y.saturating_sub(by_y)..(y + by_y + 1).min(height) {
            for x in 0..width {
                grown[y * width + x] |= rows[from * width + x];
            }
        }
    }
    grown
}

/// Number the joined areas of `grown`, and measure the ink in each.
fn find_blocks(
    grown: &[bool],
    ink: &[bool],
    width: usize,
    height: usize,
) -> (Vec<usize>, Vec<Block>) {
    let mut labels = vec![0; grown.len()];
    let mut blocks = Vec::new();
    let mut open = Vec::new();
    for start in 0..grown.len() {
        if !grown[start] || labels[start] != 0 {
            continue;
        }
        let mut block = Block {
            label: blocks.len() + 1,
            left: width,
            top: height,
            right: 0,
            bottom: 0,
            pixels: 0,
            line: 0,
        };
        let mut rows = vec![false; height];
        labels[start] = block.label;
        open.push(start);
        while let Some(at) = open.pop() {
            let (x, y) = (at % width, at / width);
            if ink[at] {
                block.left = block.left.min(x);
                block.top = block.top.min(y);
                block.right = block.right.max(x + 1);
                block.bottom = block.bottom.max(y + 1);
                block.pixels += 1;
                rows[y] = true;
            }
            let next = [
                (x > 0).then(|| at - 1),
                (x + 1 < width).then_some(at + 1),
                (y > 0).then(|| at - width),
                (y + 1 < height).then_some(at + width),
            ];
            for next in next.into_iter().flatten() {
                if grown[next] && labels[next] == 0 {
                    labels[next] = block.label;
                    open.push(next);
                }
            }
        }
        let lines = rows.split(|has_ink| !has_ink);
        block.line = lines.map(<[bool]>::len).max().unwrap_or(0);
        blocks.push(block);
    }
    (labels, blocks)
}

/// Bring a logo to the usual width. `stretch` is how much wider it has to be
/// for its height.
fn to_wheel_size(logo: &RgbaImage, stretch: f32) -> RgbaImage {
    let (wide, high) = (logo.width() as f32 * stretch, logo.height() as f32);
    let height = ((high * WIDTH as f32 / wide).round() as u32).max(1);
    resize(logo, WIDTH, height)
}

/// Each new pixel is the mean of what it covers: pixels stay sharp when they
/// get larger, and nothing is lost when they get smaller.
fn resize(from: &RgbaImage, width: u32, height: u32) -> RgbaImage {
    let step_x = from.width() as f32 / width as f32;
    let step_y = from.height() as f32 / height as f32;
    let spans = |start: f32, step: f32, limit: u32| {
        let end = (start + step).min(limit as f32);
        (start as u32..(end.ceil() as u32).min(limit)).map(move |at| {
            let covered = end.min(at as f32 + 1.0) - start.max(at as f32);
            (at, covered.max(0.0))
        })
    };
    RgbaImage::from_fn(width, height, |x, y| {
        let mut sum = [0.0_f32; 3];
        let (mut opaque, mut total) = (0.0, 0.0);
        for (from_y, share_y) in spans(y as f32 * step_y, step_y, from.height()) {
            for (from_x, share_x) in spans(x as f32 * step_x, step_x, from.width()) {
                let Rgba([r, g, b, a]) = *from.get_pixel(from_x, from_y);
                let share = share_x * share_y;
                let alpha = share * f32::from(a) / 255.0;
                for (sum, color) in sum.iter_mut().zip([r, g, b]) {
                    *sum += alpha * f32::from(color);
                }
                opaque += alpha;
                total += share;
            }
        }
        if opaque <= 0.0 || total <= 0.0 {
            return Rgba([0; 4]);
        }
        let [r, g, b] = sum.map(|sum| (sum / opaque).round() as u8);
        Rgba([r, g, b, (opaque / total * 255.0).round() as u8])
    })
}

/// The title without what MAME adds in brackets, and without other titles.
fn wheel_title(game: &Game) -> &str {
    let title = game.description.split(" (").next().unwrap_or_default();
    let title = title.split(" / ").next().unwrap_or_default().trim();
    if title.is_empty() { &game.name } else { title }
}

/// Put the words on as many lines as make the letters largest.
fn break_lines(title: &str) -> Vec<String> {
    let words: Vec<&str> = title.split_whitespace().collect();
    let length = |line: &[&str]| {
        line.iter().map(|word| word.chars().count()).sum::<usize>() + line.len().saturating_sub(1)
    };
    let mut best = vec![words.join(" ")];
    let mut longest = length(&words);
    // Short titles are fine on one line.
    if longest <= 12 {
        return best;
    }
    for first in 1..words.len() {
        for second in first..words.len() {
            let parts = [&words[..first], &words[first..second], &words[second..]];
            let parts: Vec<_> = parts.into_iter().filter(|part| !part.is_empty()).collect();
            let widest = parts.iter().map(|part| length(part)).max().unwrap_or(0);
            // A third line has to be worth its height.
            let limit = if parts.len() > best.len() {
                longest * 7 / 10
            } else {
                longest
            };
            if widest < limit || (parts.len() < best.len() && widest <= longest) {
                best = parts.iter().map(|part| part.join(" ")).collect();
                longest = widest;
            }
        }
    }
    best
}

/// The title in slanted letters with a gradient and an outline.
fn draw_title(game: &Game) -> Result<RgbaImage> {
    /// Drawn larger than needed, for smooth edges.
    const FINE: f32 = 2.0;
    const SLANT: f32 = 0.18;
    const OUTLINE: i32 = 9;
    let font = FontRef::try_from_slice(FONT)?;
    let has_letters = |text: &str| {
        text.chars()
            .any(|letter| !letter.is_whitespace() && font.glyph_id(letter).0 != 0)
    };
    let title = wheel_title(game).to_uppercase();
    let title = if has_letters(&title) {
        title
    } else {
        game.name.to_uppercase()
    };
    let lines = break_lines(&title);
    let edge = OUTLINE as f32 + 1.0;
    let room = WIDTH as f32 * FINE - 2.0 * edge;

    let line_width = |line: &str, size: f32| {
        let font = font.as_scaled(PxScale::from(size));
        let mut last = None;
        line.chars().fold(0.0, |width, letter| {
            let id = font.glyph_id(letter);
            let kern = last.map_or(0.0, |last| font.kern(last, id));
            last = Some(id);
            width + kern + font.h_advance(id)
        })
    };
    let widest = lines
        .iter()
        .map(|line| line_width(line, 100.0))
        .fold(1.0, f32::max);
    // Short names would become giant letters.
    let size = (100.0 * room / (widest + 100.0 * SLANT)).min(190.0);
    let step = size * 0.82;
    let width = (WIDTH as f32 * FINE) as i32;
    let height = (step * lines.len() as f32 + 2.0 * edge + size * 0.12).ceil() as i32;

    let mut letters = vec![0.0_f32; (width * height) as usize];
    let scaled = font.as_scaled(PxScale::from(size));
    for (number, line) in lines.iter().enumerate() {
        let baseline = edge + step * number as f32 + size * 0.78;
        let whole = line_width(line, size) + size * SLANT;
        let mut x = edge + (room - whole) / 2.0;
        let mut last = None;
        for letter in line.chars() {
            let id = scaled.glyph_id(letter);
            x += last.map_or(0.0, |last| scaled.kern(last, id));
            last = Some(id);
            let glyph = id.with_scale_and_position(size, point(x, baseline));
            x += scaled.h_advance(id);
            let Some(shape) = font.outline_glyph(glyph) else {
                continue;
            };
            let corner = shape.px_bounds().min;
            shape.draw(|dx, dy, covered| {
                let y = corner.y as i32 + dy as i32;
                let moved = (baseline - y as f32) * SLANT;
                let x = (corner.x + dx as f32 + moved).round() as i32;
                if (0..width).contains(&x) && (0..height).contains(&y) {
                    let at = &mut letters[(y * width + x) as usize];
                    *at = at.max(covered);
                }
            });
        }
    }

    let mut around = Vec::new();
    for dy in -OUTLINE..=OUTLINE {
        for dx in -OUTLINE..=OUTLINE {
            let far = ((dx * dx + dy * dy) as f32).sqrt();
            let strength = (OUTLINE as f32 + 0.5 - far).clamp(0.0, 1.0);
            if strength > 0.0 {
                around.push((dx, dy, strength));
            }
        }
    }
    let mut outline = vec![0.0_f32; letters.len()];
    for y in 0..height {
        for x in 0..width {
            let covered = letters[(y * width + x) as usize];
            if covered <= 0.0 {
                continue;
            }
            for &(dx, dy, strength) in &around {
                let (x, y) = (x + dx, y + dy);
                if (0..width).contains(&x) && (0..height).contains(&y) {
                    let at = &mut outline[(y * width + x) as usize];
                    *at = at.max(covered * strength);
                }
            }
        }
    }

    // The same game always gets the same colours.
    let choice = game.name.bytes().map(usize::from).sum::<usize>() % GRADIENTS.len();
    let [top, bottom] = GRADIENTS[choice];
    let picture = RgbaImage::from_fn(width as u32, height as u32, |x, y| {
        let at = (y as i32 * width + x as i32) as usize;
        let (letter, edge_ink) = (letters[at], outline[at].max(letters[at]));
        if edge_ink <= 0.0 {
            return Rgba([0; 4]);
        }
        let within = ((y as f32 - edge) / step).max(0.0).fract();
        let mix = |index: usize| {
            let (top, bottom) = (f32::from(top[index]), f32::from(bottom[index]));
            // The outline is nearly black.
            let color = top + (bottom - top) * within;
            (16.0 + (color - 16.0) * letter / edge_ink).round() as u8
        };
        Rgba([mix(0), mix(1), mix(2), (edge_ink * 255.0).round() as u8])
    });
    Ok(resize(
        &picture,
        WIDTH,
        ((height as f32 / FINE).round() as u32).max(1),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::game;

    const RED: Rgb<u8> = Rgb([220, 20, 20]);
    const WHITE: Rgb<u8> = Rgb([255, 255, 255]);

    fn fill(screen: &mut RgbImage, [left, top, right, bottom]: [u32; 4], color: Rgb<u8>) {
        for y in top..bottom {
            for x in left..right {
                screen.put_pixel(x, y, color);
            }
        }
    }

    /// A logo with a gap in the middle, a score above and a credit below.
    fn screen(background: Rgb<u8>) -> RgbImage {
        let mut screen = RgbImage::from_pixel(320, 240, background);
        fill(&mut screen, [60, 50, 155, 100], RED);
        fill(&mut screen, [165, 50, 260, 100], RED);
        fill(&mut screen, [20, 8, 100, 15], WHITE);
        fill(&mut screen, [220, 225, 300, 232], WHITE);
        screen
    }

    fn save(folder: &Path, name: &str, screen: &RgbImage) {
        fs::create_dir_all(folder).unwrap();
        screen.save(folder.join(name)).unwrap();
    }

    struct Setup {
        folder: tempfile::TempDir,
        config: AppConfig,
    }

    impl Setup {
        fn new() -> Self {
            let folder = tempfile::tempdir().unwrap();
            let config = AppConfig {
                title_path: Some(folder.path().join("titles")),
                wheel_path: Some(folder.path().join("wheel")),
                ..AppConfig::default()
            };
            Self { folder, config }
        }

        fn wheel(&self, name: &str) -> PathBuf {
            self.folder.path().join("wheel").join(name)
        }

        fn run(&self, games: &[Game], force: bool) -> Outcome {
            let mut wheels = GameWheels::default();
            wheels.start(&self.config, games.to_vec(), force).unwrap();
            loop {
                if let Some(outcome) = wheels.poll() {
                    return outcome;
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        }
    }

    #[test]
    fn a_logo_is_cut_out_of_any_flat_background_without_the_small_texts() {
        for background in [Rgb([0, 0, 0]), Rgb([20, 60, 200])] {
            let logo = cut_out(&screen(background)).unwrap();
            assert_eq!(logo.dimensions(), (400, 100));
            assert_eq!(*logo.get_pixel(50, 50), Rgba([220, 20, 20, 255]));
            assert_eq!(logo.get_pixel(200, 50).0[3], 0);
            assert!(logo.pixels().all(|pixel| pixel.0[..3] != WHITE.0));
        }
    }

    #[test]
    fn a_second_line_of_the_title_belongs_to_the_logo() {
        let mut screen = screen(Rgb([0, 0, 0]));
        fill(&mut screen, [150, 108, 170, 130], RED);
        // The scores above, on two lines, do not.
        fill(&mut screen, [20, 19, 100, 26], WHITE);
        assert_eq!(cut_out(&screen).unwrap().dimensions(), (400, 160));
    }

    #[test]
    fn unclear_title_screens_are_not_cut() {
        let black = Rgb([0, 0, 0]);
        let drawn = RgbImage::from_fn(320, 240, |x, y| Rgb([x as u8, y as u8, 90]));
        assert!(cut_out(&drawn).is_none());
        assert!(cut_out(&RgbImage::from_pixel(320, 240, black)).is_none());
        assert!(cut_out(&RgbImage::from_pixel(1, 1, black)).is_none());

        let mut small_text = RgbImage::from_pixel(320, 240, black);
        fill(&mut small_text, [60, 100, 260, 108], WHITE);
        assert!(cut_out(&small_text).is_none());

        let mut lines = RgbImage::from_pixel(320, 240, black);
        for line in 0..4 {
            let top = 100 + line * 10;
            fill(&mut lines, [60, top, 260, top + 7], WHITE);
        }
        assert!(cut_out(&lines).is_none());

        // A picture far larger than the only thing shaped like a logo.
        let mut other = RgbImage::from_pixel(320, 240, black);
        fill(&mut other, [40, 10, 280, 150], RED);
        fill(&mut other, [100, 190, 220, 215], WHITE);
        assert!(cut_out(&other).is_none());
    }

    #[test]
    fn titles_are_drawn_whatever_they_are() {
        let long = "The Extremely Long Name of a Game That Never Ends and Goes On";
        for title in [
            "Pac-Man (Midway)",
            "1942",
            long,
            "",
            "  ",
            "\u{9ebb}\u{96c0}",
            "Café",
        ] {
            let wheel = draw_title(&game("pacman", title, "", "")).unwrap();
            assert_eq!(wheel.width(), 400, "{title}");
            assert!((20..=300).contains(&wheel.height()), "{title}");
            assert!(wheel.pixels().any(|pixel| pixel.0[3] == 255), "{title}");
            let edge = |x| (0..wheel.height()).all(|y| wheel.get_pixel(x, y).0[3] == 0);
            assert!(edge(0) && edge(399), "{title} is cut off");
        }
    }

    #[test]
    fn titles_lose_what_mame_adds_and_long_ones_are_broken() {
        let title = |text: &str| wheel_title(&game("set", text, "", "")).to_owned();
        assert_eq!(title("Pac-Man (Midway)"), "Pac-Man");
        assert_eq!(title("Puck Man / Pac-Man"), "Puck Man");
        assert_eq!(title(""), "set");
        assert_eq!(break_lines("PAC-MAN"), ["PAC-MAN"]);
        assert_eq!(break_lines("GHOSTS AND GOBLINS"), ["GHOSTS AND", "GOBLINS"]);
    }

    #[test]
    fn logos_are_made_and_only_our_own_are_made_again() {
        let setup = Setup::new();
        let titles = setup.folder.path().join("titles");
        save(&titles, "pacman.png", &screen(Rgb([0, 0, 0])));
        let mut clone = game("puckman", "Puck Man", "", "");
        clone.parent = Some("pacman".to_owned());
        let games = [
            game("pacman", "Pac-Man", "", ""),
            clone,
            game("galaga", "Galaga", "", ""),
            game("mine", "Mine", "", ""),
        ];
        save(&setup.folder.path().join("wheel"), "mine.png", &screen(RED));
        let mine = fs::read(setup.wheel("mine.png")).unwrap();

        let outcome = setup.run(&games, false);
        assert_eq!((outcome.cut_out, outcome.drawn, outcome.kept), (2, 1, 1));
        assert_eq!(outcome.failed, []);
        assert!(is_ours(&fs::read(setup.wheel("galaga.png")).unwrap()));

        assert_eq!(setup.run(&games, false).kept, 4);
        let outcome = setup.run(&games, true);
        assert_eq!((outcome.made(), outcome.kept), (3, 1));
        assert_eq!(fs::read(setup.wheel("mine.png")).unwrap(), mine);
        assert_eq!(fs::read_dir(setup.wheel("")).unwrap().count(), 4);
    }

    #[test]
    fn a_damaged_title_screen_does_not_stop_the_others() {
        let setup = Setup::new();
        let titles = setup.folder.path().join("titles");
        fs::create_dir_all(&titles).unwrap();
        fs::write(titles.join("pacman.png"), b"not a picture").unwrap();
        let outcome = setup.run(&[game("pacman", "Pac-Man", "", "")], false);
        assert_eq!((outcome.drawn, outcome.failed.len()), (1, 0));
    }

    #[test]
    fn an_archive_of_logos_is_not_hidden_by_a_new_folder() {
        let setup = Setup::new();
        let file = fs::File::create(setup.folder.path().join("wheel.zip")).unwrap();
        zip::ZipWriter::new(file).finish().unwrap();
        let mut wheels = GameWheels::default();
        assert!(wheels.start(&setup.config, Vec::new(), false).is_err());
        assert!(!setup.wheel("").exists());
    }
}
