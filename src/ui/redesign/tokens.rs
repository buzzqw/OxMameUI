//! Design tokens for the modern full-window interface.
//!
//! Colours are supplied by functions instead of frozen constants so that the
//! interface can switch between the dark, black and high-contrast light
//! palettes without rebuilding any view. Layout metrics stay constant.

#![allow(non_snake_case)]

use super::fonts;
use crate::tr;
use eframe::egui;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU8, Ordering};

const DARK_PALETTE: u8 = 0;
const LIGHT_PALETTE: u8 = 1;
const BLACK_PALETTE: u8 = 2;

static ACTIVE_PALETTE: AtomicU8 = AtomicU8::new(DARK_PALETTE);
static ACTIVE_ACCENT: AtomicU8 = AtomicU8::new(0);

type Rgb = (u8, u8, u8);

/// One of the main colours the user may pick, paired with dark/light variants.
pub struct Accent {
    pub key: &'static str,
    pub label: &'static str,
    dark_base: Rgb,
    dark_hover: Rgb,
    light_base: Rgb,
    light_hover: Rgb,
}

pub const ACCENTS: [Accent; 6] = [
    Accent {
        key: "yellow",
        label: "Marquee yellow",
        dark_base: (255, 200, 61),
        dark_hover: (255, 216, 112),
        light_base: (146, 88, 0),
        light_hover: (120, 72, 0),
    },
    Accent {
        key: "orange",
        label: "Orange",
        dark_base: (255, 145, 77),
        dark_hover: (255, 175, 120),
        light_base: (180, 60, 10),
        light_hover: (154, 52, 18),
    },
    Accent {
        key: "pink",
        label: "Pink",
        dark_base: (255, 110, 176),
        dark_hover: (255, 150, 200),
        light_base: (190, 24, 93),
        light_hover: (157, 23, 77),
    },
    Accent {
        key: "violet",
        label: "Violet",
        dark_base: (176, 150, 255),
        dark_hover: (200, 180, 255),
        light_base: (109, 40, 217),
        light_hover: (91, 33, 182),
    },
    Accent {
        key: "blue",
        label: "Blue",
        dark_base: (96, 165, 250),
        dark_hover: (147, 197, 253),
        light_base: (29, 86, 220),
        light_hover: (24, 70, 195),
    },
    Accent {
        key: "teal",
        label: "Teal",
        dark_base: (45, 212, 191),
        dark_hover: (94, 234, 212),
        light_base: (15, 118, 110),
        light_hover: (17, 94, 89),
    },
];

impl Accent {
    /// The colour as it looks on the current surfaces.
    pub fn color(&self) -> egui::Color32 {
        to_color(if is_light() {
            self.light_base
        } else {
            self.dark_base
        })
    }
}

fn to_color((r, g, b): Rgb) -> egui::Color32 {
    egui::Color32::from_rgb(r, g, b)
}

fn current_accent() -> &'static Accent {
    let index = usize::from(ACTIVE_ACCENT.load(Ordering::Relaxed)) % ACCENTS.len();
    &ACCENTS[index]
}

fn from_palette(dark: Rgb, light: Rgb, black: Rgb) -> egui::Color32 {
    let chosen = match ACTIVE_PALETTE.load(Ordering::Relaxed) {
        LIGHT_PALETTE => light,
        BLACK_PALETTE => black,
        _ => dark,
    };
    to_color(chosen)
}

macro_rules! palette_color {
    ($name:ident, $dark:expr, $light:expr) => {
        palette_color!($name, $dark, $light, $dark);
    };
    ($name:ident, $dark:expr, $light:expr, $black:expr) => {
        pub fn $name() -> egui::Color32 {
            from_palette($dark, $light, $black)
        }
    };
}

pub fn is_light() -> bool {
    ACTIVE_PALETTE.load(Ordering::Relaxed) == LIGHT_PALETTE
}

pub struct RedesignTokens;

impl RedesignTokens {
    /// Take the colours from the preferences. Returns whether they changed, in
    /// which case `apply` has to run again.
    pub fn follow(preferences: &crate::models::Preferences) -> bool {
        let wanted_palette = if preferences.modern_light_theme {
            LIGHT_PALETTE
        } else if preferences.modern_black_theme {
            BLACK_PALETTE
        } else {
            DARK_PALETTE
        };
        let wanted_accent = ACCENTS
            .iter()
            .position(|candidate| candidate.key == preferences.modern_accent)
            .unwrap_or(0) as u8;

        let palette_changed =
            ACTIVE_PALETTE.swap(wanted_palette, Ordering::Relaxed) != wanted_palette;
        let accent_changed = ACTIVE_ACCENT.swap(wanted_accent, Ordering::Relaxed) != wanted_accent;
        palette_changed || accent_changed
    }

    // Quiet surfaces, so that the colour on screen comes from the games. One
    // main colour marks actions and what is selected; green, orange and red
    // only ever say how a game's files are.
    palette_color!(BG_ROOT, (15, 15, 22), (247, 247, 250), (0, 0, 0));
    palette_color!(BG_PANEL, (22, 22, 32), (237, 237, 243), (8, 8, 11));
    palette_color!(BG_SURFACE, (32, 32, 45), (255, 255, 255), (20, 20, 26));
    palette_color!(BG_RAISED, (48, 48, 66), (217, 217, 230), (38, 38, 48));
    palette_color!(BG_HOVER, (40, 40, 55), (227, 227, 237), (30, 30, 38));
    palette_color!(BG_ROW_HOVER, (28, 28, 40), (234, 234, 242), (18, 18, 24));
    palette_color!(BORDER, (38, 38, 53), (214, 214, 226), (28, 28, 36));
    palette_color!(BORDER_STRONG, (62, 62, 84), (180, 180, 200), (54, 54, 68));
    palette_color!(ROW_DIVIDER, (25, 25, 36), (230, 230, 238), (16, 16, 21));
    palette_color!(TEXT_PRIMARY, (235, 235, 243), (31, 31, 46));
    palette_color!(TEXT_BRIGHT, (255, 255, 255), (12, 12, 26));
    palette_color!(TEXT_SECONDARY, (190, 190, 206), (70, 70, 92));
    palette_color!(TEXT_MUTED, (157, 157, 178), (86, 86, 110));
    palette_color!(TEXT_FAINT, (140, 140, 162), (98, 98, 122));
    palette_color!(ACCENT_TEXT, (22, 16, 6), (255, 255, 255));
    palette_color!(STATUS_OK, (74, 222, 128), (21, 128, 61));
    palette_color!(STATUS_WARN, (255, 159, 67), (180, 83, 9));
    palette_color!(STATUS_MISSING, (255, 107, 129), (190, 18, 60));
    palette_color!(STATUS_NEUTRAL, (165, 165, 186), (94, 94, 118));
    palette_color!(STAR_INACTIVE, (112, 112, 138), (130, 130, 156));

    /// Actions and whatever is selected.
    pub fn ACCENT() -> egui::Color32 {
        current_accent().color()
    }

    pub fn ACCENT_HOVER() -> egui::Color32 {
        let accent = current_accent();
        to_color(if is_light() {
            accent.light_hover
        } else {
            accent.dark_hover
        })
    }

    /// `over` laid on `under`, 0.0 to 1.0.
    pub fn mix(under: egui::Color32, over: egui::Color32, amount: f32) -> egui::Color32 {
        under.lerp_to_gamma(over, amount.clamp(0.0, 1.0))
    }

    /// A surface lit by a game's own colour at the top, fading into `base`.
    pub fn glow(
        painter: &egui::Painter,
        rect: egui::Rect,
        base: egui::Color32,
        hue: egui::Color32,
    ) {
        let strength = if is_light() { 0.30 } else { 0.42 };
        let top = Self::mix(base, hue, strength);
        let mut mesh = egui::Mesh::default();
        mesh.colored_vertex(rect.left_top(), top);
        mesh.colored_vertex(rect.right_top(), top);
        mesh.colored_vertex(rect.right_bottom(), base);
        mesh.colored_vertex(rect.left_bottom(), base);
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        painter.add(mesh);
    }

    pub const TOP_BAR_HEIGHT: f32 = 56.0;
    pub const SIDEBAR_WIDTH: f32 = 236.0;
    pub const ROW_HEIGHT: f32 = 44.0;
    pub const HEADER_ROW_HEIGHT: f32 = 34.0;
    pub const PAGE_PADDING: f32 = 24.0;
    pub const RADIUS_SM: u8 = 4;
    pub const RADIUS_MD: u8 = 6;
    pub const RADIUS_LG: u8 = 10;

    /// A stable, saturated colour for a name, used where artwork is missing.
    pub fn tile_color(name: &str) -> egui::Color32 {
        const TILE_HUES: [Rgb; 8] = [
            (190, 24, 93),
            (109, 40, 217),
            (29, 78, 216),
            (8, 116, 144),
            (4, 120, 87),
            (161, 98, 7),
            (194, 65, 12),
            (185, 28, 28),
        ];
        let mut hash = 0usize;
        for byte in name.bytes() {
            hash = hash.wrapping_mul(31).wrapping_add(usize::from(byte));
        }
        to_color(TILE_HUES[hash % TILE_HUES.len()])
    }

    pub fn input_background() -> egui::Color32 {
        if is_light() {
            egui::Color32::WHITE
        } else {
            Self::BG_SURFACE()
        }
    }

    pub fn install_fonts(ctx: &egui::Context) {
        fonts::install(ctx);
    }

    pub fn apply(ctx: &egui::Context, animations: bool) {
        let mut style = (*ctx.style()).clone();
        style.animation_time = if animations { 0.15 } else { 0.0 };
        style.spacing.item_spacing = egui::vec2(8.0, 6.0);
        style.spacing.button_padding = egui::vec2(14.0, 8.0);
        style.spacing.window_margin = egui::Margin::same(0);
        style.spacing.menu_margin = egui::Margin::same(0);

        style.text_styles = BTreeMap::from([
            (egui::TextStyle::Heading, fonts::bold(18.0)),
            (egui::TextStyle::Body, fonts::regular(13.0)),
            (egui::TextStyle::Button, fonts::semibold(13.0)),
            (egui::TextStyle::Small, fonts::regular(11.0)),
            (
                egui::TextStyle::Monospace,
                egui::FontId::new(12.0, egui::FontFamily::Monospace),
            ),
        ]);

        let visuals = &mut style.visuals;
        *visuals = if is_light() {
            egui::Visuals::light()
        } else {
            egui::Visuals::dark()
        };
        visuals.window_fill = Self::BG_ROOT();
        visuals.panel_fill = Self::BG_ROOT();
        visuals.extreme_bg_color = Self::input_background();
        visuals.faint_bg_color = Self::BG_PANEL();
        visuals.hyperlink_color = Self::ACCENT();
        visuals.override_text_color = Some(Self::TEXT_PRIMARY());
        visuals.selection.bg_fill = Self::BG_RAISED();
        visuals.selection.stroke = egui::Stroke::new(1.0_f32, Self::ACCENT());
        visuals.window_corner_radius = egui::CornerRadius::same(Self::RADIUS_LG);
        visuals.window_stroke = egui::Stroke::new(1.0_f32, Self::BORDER_STRONG());

        let widgets = &mut visuals.widgets;
        widgets.noninteractive.corner_radius = egui::CornerRadius::same(Self::RADIUS_MD);
        widgets.inactive.corner_radius = egui::CornerRadius::same(Self::RADIUS_MD);
        widgets.hovered.corner_radius = egui::CornerRadius::same(Self::RADIUS_MD);
        widgets.active.corner_radius = egui::CornerRadius::same(Self::RADIUS_MD);

        widgets.noninteractive.bg_fill = Self::BG_SURFACE();
        widgets.noninteractive.weak_bg_fill = Self::BG_SURFACE();
        widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0_f32, Self::TEXT_SECONDARY());

        widgets.inactive.bg_fill = Self::BG_SURFACE();
        widgets.inactive.weak_bg_fill = Self::BG_SURFACE();
        widgets.inactive.bg_stroke = egui::Stroke::new(1.0_f32, Self::BORDER_STRONG());
        widgets.inactive.fg_stroke = egui::Stroke::new(1.0_f32, Self::TEXT_PRIMARY());

        widgets.hovered.bg_fill = Self::BG_HOVER();
        widgets.hovered.weak_bg_fill = Self::BG_HOVER();
        widgets.hovered.bg_stroke = egui::Stroke::new(1.0_f32, Self::BORDER_STRONG());

        widgets.active.bg_fill = Self::BG_RAISED();
        widgets.active.weak_bg_fill = Self::BG_RAISED();
        widgets.active.bg_stroke = egui::Stroke::new(1.0_f32, Self::ACCENT());

        ctx.set_style(style);
    }

    pub fn status_color(status: crate::models::RomStatus) -> egui::Color32 {
        use crate::models::RomStatus;
        match status {
            RomStatus::Available => Self::STATUS_OK(),
            RomStatus::ChdMissing
            | RomStatus::ChdRequired
            | RomStatus::Incorrect
            | RomStatus::NotWorking
            | RomStatus::Preliminary => Self::STATUS_WARN(),
            RomStatus::Missing => Self::STATUS_MISSING(),
            RomStatus::Unknown => Self::STATUS_NEUTRAL(),
        }
    }

    /// The state of the files of a game, in a word or two.
    pub fn status_label(status: crate::models::RomStatus) -> &'static str {
        use crate::models::RomStatus::*;
        match status {
            Available => tr!("Ready"),
            Missing => tr!("Missing"),
            ChdMissing => tr!("CHD missing"),
            ChdRequired => tr!("CHD required"),
            Incorrect => tr!("Incorrect"),
            Preliminary => tr!("Preliminary"),
            NotWorking => tr!("Not working"),
            Unknown => tr!("Unknown"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Mutex, MutexGuard};

    impl RedesignTokens {
        pub fn is_light() -> bool {
            ACTIVE_PALETTE.load(Ordering::Relaxed) == LIGHT_PALETTE
        }
    }

    #[test]
    fn preferences_switch_palette_accent_and_report_changes() {
        let palette = PaletteGuard::new(false, false, "yellow");
        assert!(!palette.apply(false, false, "yellow"));

        assert!(palette.apply(true, false, "blue"));
        assert!(is_light());
        assert!(RedesignTokens::is_light());
        assert!(RedesignTokens::BG_ROOT().r() > 200);
        assert_eq!(RedesignTokens::ACCENT().b(), 220);
        assert_eq!(RedesignTokens::ACCENT_HOVER(), to_color((24, 70, 195)));

        assert!(palette.apply(false, true, "no such colour"));
        assert!(!is_light());
        assert_eq!(RedesignTokens::BG_ROOT(), egui::Color32::BLACK);
        assert_eq!(RedesignTokens::ACCENT(), ACCENTS[0].color());

        assert!(palette.apply(false, false, "yellow"));
        assert!(!is_light());
        assert_eq!(RedesignTokens::ACCENT(), ACCENTS[0].color());
        assert!(!palette.apply(false, false, "yellow"));
    }

    static PALETTE_LOCK: Mutex<()> = Mutex::new(());

    struct PaletteGuard<'a> {
        _lock: MutexGuard<'a, ()>,
    }

    impl<'a> PaletteGuard<'a> {
        fn new(light: bool, black: bool, accent: &str) -> Self {
            let lock = PALETTE_LOCK
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let guard = Self { _lock: lock };
            guard.apply(light, black, accent);
            guard
        }

        fn apply(&self, light: bool, black: bool, accent: &str) -> bool {
            RedesignTokens::follow(&crate::models::Preferences {
                modern_light_theme: light,
                modern_black_theme: black,
                modern_accent: accent.to_string(),
                ..Default::default()
            })
        }
    }

    impl Drop for PaletteGuard<'_> {
        fn drop(&mut self) {
            RedesignTokens::follow(&crate::models::Preferences {
                modern_light_theme: false,
                modern_black_theme: false,
                modern_accent: "yellow".to_string(),
                ..Default::default()
            });
        }
    }

    fn luminance(color: egui::Color32) -> f32 {
        let rgba = egui::Rgba::from(color);
        0.2126 * rgba.r() + 0.7152 * rgba.g() + 0.0722 * rgba.b()
    }

    fn contrast(first: egui::Color32, second: egui::Color32) -> f32 {
        let first = luminance(first) + 0.05;
        let second = luminance(second) + 0.05;
        first.max(second) / first.min(second)
    }

    #[test]
    fn text_remains_readable_in_every_palette_and_accent() {
        let palette = PaletteGuard::new(false, false, "yellow");
        let modes = [
            (false, false, "dark"),
            (true, false, "light"),
            (false, true, "black"),
        ];

        for (light, black, mode) in modes {
            for accent in &ACCENTS {
                palette.apply(light, black, accent.key);
                let pairs = [
                    (
                        "primary",
                        RedesignTokens::TEXT_PRIMARY(),
                        RedesignTokens::BG_SURFACE(),
                    ),
                    (
                        "secondary",
                        RedesignTokens::TEXT_SECONDARY(),
                        RedesignTokens::BG_PANEL(),
                    ),
                    (
                        "muted",
                        RedesignTokens::TEXT_MUTED(),
                        RedesignTokens::BG_PANEL(),
                    ),
                    (
                        "faint",
                        RedesignTokens::TEXT_FAINT(),
                        RedesignTokens::BG_PANEL(),
                    ),
                    (
                        "accent",
                        RedesignTokens::ACCENT(),
                        RedesignTokens::BG_PANEL(),
                    ),
                    (
                        "button",
                        RedesignTokens::ACCENT_TEXT(),
                        RedesignTokens::ACCENT(),
                    ),
                ];
                for (role, foreground, background) in pairs {
                    let ratio = contrast(foreground, background);
                    assert!(
                        ratio >= 4.5,
                        "{role} text has contrast {ratio:.2} in the {mode} palette with {}",
                        accent.key
                    );
                }
            }
        }
    }

    #[test]
    fn applied_style_uses_weighted_fonts_and_state_fills() {
        let _palette = PaletteGuard::new(false, false, "yellow");
        let ctx = egui::Context::default();
        RedesignTokens::apply(&ctx, true);
        let style = ctx.style();

        assert_eq!(style.animation_time, 0.15);
        assert_eq!(
            style.text_styles[&egui::TextStyle::Heading],
            fonts::bold(18.0)
        );
        assert_eq!(
            style.text_styles[&egui::TextStyle::Body],
            fonts::regular(13.0)
        );
        assert_eq!(
            style.text_styles[&egui::TextStyle::Button],
            fonts::semibold(13.0)
        );
        assert_eq!(
            style.visuals.widgets.inactive.weak_bg_fill,
            RedesignTokens::BG_SURFACE()
        );
        assert_eq!(
            style.visuals.widgets.hovered.weak_bg_fill,
            RedesignTokens::BG_HOVER()
        );
        assert_eq!(
            style.visuals.widgets.active.weak_bg_fill,
            RedesignTokens::BG_RAISED()
        );

        RedesignTokens::apply(&ctx, false);
        assert_eq!(ctx.style().animation_time, 0.0);
    }
}
