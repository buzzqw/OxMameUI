//! Where things are in arcade mode. Nothing is drawn here.

use crate::models::{ArcadeListPlace, ArcadeSettings};
use eframe::egui::{Align, Rect, Vec2, pos2, vec2};

/// How far a wheel bends, at the height that all sizes follow.
const WHEEL_DEPTH: f32 = 120.0;

pub struct Layout {
    /// The titles or logos and what is above them.
    pub list: Rect,
    /// The picture beside the list, with the facts below it.
    pub game: Rect,
    pub footer: Option<Rect>,
    /// From the top of the list to the first place for a game.
    pub list_top: f32,
    /// The name of the list, or what is searched, is above the games.
    pub has_header: bool,
    pub facts_height: f32,
    /// How far the list bends away from the chosen game.
    pub depth: f32,
    place: ArcadeListPlace,
}

pub fn layout(
    screen: Rect,
    unit: f32,
    arcade: &ArcadeSettings,
    has_logos: bool,
    searching: bool,
) -> Layout {
    let margin = 48.0 * unit;
    let inside = screen.x_range().shrink(margin);
    let bottom = if arcade.show_keys {
        screen.bottom() - 58.0 * unit
    } else {
        screen.bottom()
    };
    let footer = Rect::from_x_y_ranges(inside, bottom..=screen.bottom());
    let facts_height = if arcade.show_facts { 96.0 * unit } else { 0.0 };

    let split = screen.left() + screen.width() * 0.46;
    let place = arcade.list_place;
    let mut list = Rect::from_min_max(
        pos2(inside.min, screen.top()),
        pos2(split - 24.0 * unit, bottom),
    );
    let mut game = Rect::from_min_max(
        pos2(split + 12.0 * unit, screen.top() + 40.0 * unit),
        pos2(inside.max, bottom - 16.0 * unit),
    );
    if place.is_right() {
        let mirrored = |rect: Rect| {
            let left = screen.left() + screen.right() - rect.right();
            rect.translate(vec2(left - rect.left(), 0.0))
        };
        (list, game) = (mirrored(list), mirrored(game));
    } else if place == ArcadeListPlace::Center {
        list = list.translate(vec2(screen.center().x - list.center().x, 0.0));
        list.max.y -= facts_height;
        game.min.x = inside.min;
    }
    let has_header = arcade.show_list || searching;
    Layout {
        list,
        game,
        footer: arcade.show_keys.then_some(footer),
        list_top: unit
            * match (has_header, has_logos) {
                (false, _) => 24.0,
                (true, false) => 96.0,
                (true, true) => 112.0,
            },
        has_header,
        facts_height,
        depth: if place.is_wheel() {
            WHEEL_DEPTH * unit
        } else {
            0.0
        },
        place,
    }
}

impl Layout {
    /// The side of the list that titles and logos stand at.
    pub fn align(&self) -> Align {
        match self.place {
            ArcadeListPlace::Center => Align::Center,
            place if place.is_right() => Align::Max,
            _ => Align::Min,
        }
    }

    /// The part of the list for a game that is so many games from the chosen
    /// one, of which `reach` can be seen on each side.
    pub fn slot(&self, distance: f32, reach: f32) -> Rect {
        let inset = curve(distance, reach, self.depth);
        let mut slot = self.list;
        if self.place.is_right() {
            slot.min.x += inset;
            slot.max.x -= self.depth - inset;
        } else {
            slot.min.x += self.depth - inset;
            slot.max.x -= inset;
        }
        slot
    }
}

/// How much nearer to the edge of the screen a game is than the chosen one.
fn curve(distance: f32, reach: f32, depth: f32) -> f32 {
    depth * (distance / reach).abs().min(1.0).powi(2)
}

/// How far below the chosen game another is. An enlarged one moves the others.
pub fn spread(distance: f32, step: f32, scale: f32) -> f32 {
    distance * step + distance.clamp(-1.0, 1.0) * (scale - 1.0) * step / 2.0
}

/// Old screens had square-looking pixels neither way: 4:3 or 3:4.
pub fn screen_ratio(size: Vec2) -> f32 {
    if size.x >= size.y {
        4.0 / 3.0
    } else {
        3.0 / 4.0
    }
}

/// The largest area of these proportions in the middle of another.
pub fn contained(area: Rect, ratio: f32) -> Rect {
    let size = if area.width() / area.height().max(1.0) > ratio {
        vec2(area.height() * ratio, area.height())
    } else {
        vec2(area.width(), area.width() / ratio)
    };
    Rect::from_center_size(area.center(), size)
}

/// Where a full-screen picture goes, and which part of it is shown. Only one
/// that lies or stands like the screen can fill it: of others too little would
/// be left.
pub fn background(screen: Rect, size: Vec2, filled: bool) -> (Rect, Rect) {
    let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    let ratio = screen_ratio(size);
    let wanted = screen.width() / screen.height().max(1.0);
    if !filled || (ratio > 1.0) != (wanted > 1.0) {
        return (contained(screen, ratio), whole);
    }
    let part = vec2((wanted / ratio).min(1.0), (ratio / wanted).min(1.0));
    (screen, Rect::from_center_size(whole.center(), part))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: [f32; 2], y: [f32; 2]) -> Rect {
        Rect::from_min_max(pos2(x[0], y[0]), pos2(x[1], y[1]))
    }

    fn screen() -> Rect {
        rect([0.0, 1600.0], [0.0, 900.0])
    }

    fn near(left: Rect, right: Rect) -> bool {
        (left.min - right.min).length() < 0.01 && (left.max - right.max).length() < 0.01
    }

    fn places(change: impl FnOnce(&mut ArcadeSettings)) -> Layout {
        let mut arcade = ArcadeSettings::default();
        change(&mut arcade);
        layout(screen(), 1.0, &arcade, false, false)
    }

    #[test]
    fn first_settings_keep_the_places_of_before() {
        let places = places(|_| ());
        assert!(near(places.list, rect([48.0, 712.0], [0.0, 842.0])));
        assert!(near(places.game, rect([748.0, 1552.0], [40.0, 826.0])));
        let footer = places.footer.unwrap();
        assert!(near(footer, rect([48.0, 1552.0], [842.0, 900.0])));
        assert_eq!((places.list_top, places.facts_height), (96.0, 96.0));
        assert!(near(places.slot(3.0, 6.0), places.list));
        let logos = layout(screen(), 1.0, &ArcadeSettings::default(), true, false);
        assert_eq!(logos.list_top, 112.0);
    }

    #[test]
    fn hidden_texts_give_their_room_away() {
        let places = places(|arcade| {
            arcade.show_list = false;
            arcade.show_facts = false;
            arcade.show_keys = false;
        });
        assert!(places.footer.is_none());
        assert_eq!(places.list.bottom(), 900.0);
        assert_eq!((places.list_top, places.facts_height), (24.0, 0.0));
    }

    #[test]
    fn a_search_keeps_its_box() {
        let arcade = ArcadeSettings {
            show_list: false,
            ..Default::default()
        };
        let places = layout(screen(), 1.0, &arcade, false, true);
        assert!(places.has_header);
        assert_eq!(places.list_top, 96.0);
    }

    #[test]
    fn the_list_can_be_on_the_right_or_in_the_middle() {
        let right = places(|arcade| arcade.list_place = ArcadeListPlace::Right);
        assert!(near(right.list, rect([888.0, 1552.0], [0.0, 842.0])));
        assert!(near(right.game, rect([48.0, 852.0], [40.0, 826.0])));
        let middle = places(|arcade| arcade.list_place = ArcadeListPlace::Center);
        assert!(near(middle.list, rect([468.0, 1132.0], [0.0, 746.0])));
    }

    #[test]
    fn a_wheel_bends_away_from_the_chosen_game() {
        assert_eq!(curve(0.0, 6.0, 120.0), 0.0);
        assert_eq!(curve(3.0, 6.0, 120.0), 30.0);
        assert_eq!(curve(-6.0, 6.0, 120.0), 120.0);
        assert_eq!(curve(9.0, 6.0, 120.0), 120.0);
        let left = places(|arcade| arcade.list_place = ArcadeListPlace::LeftWheel);
        assert_eq!(left.slot(0.0, 6.0).left(), 168.0);
        assert_eq!(left.slot(6.0, 6.0).left(), 48.0);
        let right = places(|arcade| arcade.list_place = ArcadeListPlace::RightWheel);
        assert_eq!(right.slot(0.0, 6.0).right(), 1432.0);
        assert_eq!(right.slot(-6.0, 6.0).right(), 1552.0);
    }

    #[test]
    fn neighbours_make_room_for_a_larger_logo() {
        assert_eq!(spread(2.0, 88.0, 1.0), 176.0);
        assert_eq!(spread(0.0, 88.0, 2.0), 0.0);
        assert_eq!(spread(1.0, 88.0, 2.0), 132.0);
        assert_eq!(spread(-2.0, 88.0, 2.0), -220.0);
    }

    #[test]
    fn backgrounds_keep_the_proportions() {
        let whole = rect([0.0, 1.0], [0.0, 1.0]);
        let (lying, standing) = (vec2(320.0, 240.0), vec2(240.0, 320.0));
        let (area, part) = background(screen(), lying, false);
        assert!(near(area, rect([200.0, 1400.0], [0.0, 900.0])) && near(part, whole));
        let (area, part) = background(screen(), lying, true);
        assert!(near(area, screen()) && near(part, rect([0.0, 1.0], [0.125, 0.875])));
        let (area, part) = background(screen(), standing, true);
        assert!(near(area, rect([462.5, 1137.5], [0.0, 900.0])) && near(part, whole));
        let upright = rect([0.0, 900.0], [0.0, 1600.0]);
        assert!(near(background(upright, standing, true).0, upright));
    }
}
