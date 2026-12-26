//! The typeface of the interface: Aileron, which is in the public domain.
//!
//! egui has no notion of weight, so each one is a font family of its own.
//! egui's fonts follow in every family for the letters and symbols
//! Aileron does not have.

use eframe::egui::{Context, FontData, FontDefinitions, FontFamily, FontId};
use std::sync::{Arc, LazyLock};

#[derive(Clone, Copy)]
enum Weight {
    Regular,
    SemiBold,
    Bold,
}

macro_rules! aileron {
    ($file:literal) => {
        include_bytes!(concat!(
            "../../../assets/fonts/aileron/Aileron-",
            $file,
            ".otf"
        ))
    };
}

/// Name and file of each weight, in the order of `Weight`.
const FACES: [(&str, &[u8]); 3] = [
    ("Aileron Regular", aileron!("Regular")),
    ("Aileron SemiBold", aileron!("SemiBold")),
    ("Aileron Bold", aileron!("Bold")),
];

/// Kept, since a font is asked for many times in every frame.
static FAMILIES: LazyLock<[FontFamily; 3]> =
    LazyLock::new(|| FACES.map(|(name, _)| FontFamily::Name(name.into())));

impl Weight {
    fn at(self, size: f32) -> FontId {
        FontId::new(size, FAMILIES[self as usize].clone())
    }
}

pub fn regular(size: f32) -> FontId {
    Weight::Regular.at(size)
}

pub fn semibold(size: f32) -> FontId {
    Weight::SemiBold.at(size)
}

pub fn bold(size: f32) -> FontId {
    Weight::Bold.at(size)
}

pub fn install(ctx: &Context) {
    ctx.set_fonts(with_aileron(FontDefinitions::default()));
}

fn with_aileron(mut fonts: FontDefinitions) -> FontDefinitions {
    let mut symbols: Vec<String> = Vec::new();
    for family in [FontFamily::Proportional, FontFamily::Monospace] {
        for font in fonts.families.get(&family).into_iter().flatten() {
            if !symbols.contains(font) {
                symbols.push(font.clone());
            }
        }
    }
    for ((name, file), family) in FACES.into_iter().zip(FAMILIES.iter()) {
        let chain = std::iter::once(name.to_owned()).chain(symbols.iter().cloned());
        fonts.families.insert(family.clone(), chain.collect());
        fonts
            .font_data
            .insert(name.to_owned(), Arc::new(FontData::from_static(file)));
    }
    fonts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_weight_has_its_own_face_and_can_draw_symbols() {
        let fonts = with_aileron(FontDefinitions::default());
        let weights = [regular(9.0), semibold(9.0), bold(9.0)];
        for (font, (name, _)) in weights.into_iter().zip(FACES) {
            let chain = &fonts.families[&font.family];
            assert_eq!(chain[0], name);
            assert!(chain.iter().all(|face| fonts.font_data.contains_key(face)));
            // The arrows are only in egui's monospace font.
            assert!(chain.iter().any(|face| face == "Hack"), "{name}");
        }
    }
}
