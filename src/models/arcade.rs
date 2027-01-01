//! How arcade mode looks, sounds and is left.

use super::tables::{choices, settings};
use std::path::PathBuf;

choices! {
    /// Where the video or picture of the chosen game is.
    ArcadePicture {
        #[default]
        Beside = "beside", "Beside the list";
        Whole = "whole", "Full screen, whole";
        Filled = "filled", "Full screen, filled";
    }

    /// What is around a full-screen picture that does not fill the screen.
    ArcadeBars {
        #[default]
        Black = "black", "Black";
        Theme = "theme", "Colors of the theme";
    }

    /// How the chosen game stands out in the list.
    ArcadeHighlight {
        #[default]
        Bar = "bar", "Colored bar";
        Enlarged = "enlarged", "Larger, without a bar";
    }

    ArcadeListPlace {
        #[default]
        Left = "left", "Left";
        Center = "center", "Middle";
        Right = "right", "Right";
        LeftWheel = "left_wheel", "Wheel on the left";
        RightWheel = "right_wheel", "Wheel on the right";
    }

    /// What Esc does in arcade mode.
    ArcadeExit {
        #[default]
        Library = "library", "Go to the library";
        Quit = "quit", "Close OxMameUI";
        Menu = "menu", "Show a menu";
    }
}

settings! {
    ArcadeSettings {
        list_place: ArcadeListPlace = ArcadeListPlace::Left,
        highlight: ArcadeHighlight = ArcadeHighlight::Bar,
        enlarged_percent: u32 = 130,
        picture: ArcadePicture = ArcadePicture::Beside,
        bars: ArcadeBars = ArcadeBars::Black,
        /// The name of the list and how many games it has.
        show_list: bool = true,
        /// Maker, year, genre and how often it was played.
        show_facts: bool = true,
        show_keys: bool = true,
        exit: ArcadeExit = ArcadeExit::Library,
        ambience_volume: u32 = 30,
        =>
        // A sound that is played again and again.
        ambience: Option<PathBuf>;
    }
}

impl ArcadeListPlace {
    pub fn is_wheel(self) -> bool {
        matches!(self, Self::LeftWheel | Self::RightWheel)
    }

    pub fn is_right(self) -> bool {
        matches!(self, Self::Right | Self::RightWheel)
    }
}

impl ArcadeSettings {
    /// A list in the middle leaves no room beside it.
    pub fn shown_picture(&self) -> ArcadePicture {
        match self.picture {
            ArcadePicture::Beside if self.list_place == ArcadeListPlace::Center => {
                ArcadePicture::Whole
            }
            picture => picture,
        }
    }

    pub fn is_full_screen(&self) -> bool {
        self.shown_picture() != ArcadePicture::Beside
    }

    /// How many times its size the chosen game has.
    pub fn enlargement(&self) -> f32 {
        match self.highlight {
            ArcadeHighlight::Bar => 1.0,
            ArcadeHighlight::Enlarged => self.enlarged_percent.clamp(100, 200) as f32 / 100.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{Preferences, VideoDelay};

    #[test]
    fn arcade_settings_missing_from_a_file_are_the_first_ones() {
        let read: Preferences = toml::from_str("arcade_videos = false").unwrap();
        assert_eq!(read.arcade, ArcadeSettings::default());
        assert!(read.arcade.show_list && read.arcade.show_facts && read.arcade.show_keys);
        assert!(!read.arcade_videos);
        assert_eq!((read.video_volume, read.video_delay.seconds()), (60, 0.5));
    }

    #[test]
    fn chosen_arcade_settings_are_kept() {
        let mut chosen = Preferences::default();
        chosen.arcade.list_place = ArcadeListPlace::RightWheel;
        chosen.arcade.picture = ArcadePicture::Filled;
        chosen.arcade.ambience = Some("/sounds/arcade.ogg".into());
        chosen.video_delay = VideoDelay::Shortest;
        let text = toml::to_string(&chosen).unwrap();
        assert_eq!(toml::from_str::<Preferences>(&text).unwrap(), chosen);
    }

    #[test]
    fn a_list_in_the_middle_has_the_picture_behind_it() {
        let mut arcade = ArcadeSettings::default();
        assert!(!arcade.is_full_screen());
        arcade.list_place = ArcadeListPlace::Center;
        assert_eq!(arcade.shown_picture(), ArcadePicture::Whole);
        arcade.picture = ArcadePicture::Filled;
        assert_eq!(arcade.shown_picture(), ArcadePicture::Filled);
    }

    #[test]
    fn the_chosen_game_is_enlarged_within_limits() {
        let mut arcade = ArcadeSettings {
            enlarged_percent: 900,
            ..Default::default()
        };
        assert_eq!(arcade.enlargement(), 1.0);
        arcade.highlight = ArcadeHighlight::Enlarged;
        assert_eq!(arcade.enlargement(), 2.0);
        arcade.enlarged_percent = 130;
        assert_eq!(arcade.enlargement(), 1.3);
    }

    #[test]
    fn silence_needs_no_program() {
        let mut preferences = Preferences::default();
        assert_eq!(preferences.heard_volume(), None);
        preferences.video_sound = true;
        assert_eq!(preferences.heard_volume(), Some(60));
        preferences.video_volume = 250;
        assert_eq!(preferences.heard_volume(), Some(100));
        preferences.video_volume = 0;
        assert_eq!(preferences.heard_volume(), None);
    }

    #[test]
    fn delays_of_videos() {
        let seconds: Vec<_> = (VideoDelay::ALL.iter()).map(|it| it.seconds()).collect();
        assert_eq!(seconds, [0.5, 0.2, 0.05]);
    }
}
