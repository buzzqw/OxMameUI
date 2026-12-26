//! What the library can be narrowed down to.

use super::tables::settings;
use std::collections::HashSet;

settings! {
    FilterSettings {
        search_text: String = String::new(),
        /// The years are typed, so they need not be numbers.
        year_from: String = String::new(),
        year_to: String = String::new(),
        manufacturer: String = String::new(),
        /// All makers if there is none.
        selected_manufacturers: HashSet<String> = HashSet::new(),
        hide_romless_systems: bool = true,
        availability_filters: AvailabilityFilters = AvailabilityFilters::default(),
        other_filters: OtherFilters = OtherFilters::default(),
    }

    AvailabilityFilters {
        show_available: bool = true,
        show_unavailable: bool = true,
    }

    OtherFilters {
        show_favorites: bool = false,
        show_chd_games: bool = false,
    }
}

fn parse_year_bound(raw: &str) -> Option<u16> {
    let trimmed = raw.trim();
    if trimmed.len() != 4 || !trimmed.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    trimmed.parse().ok()
}

impl FilterSettings {
    pub fn rom_requirement_matches(&self, requires_roms: bool) -> bool {
        requires_roms || !self.hide_romless_systems
    }

    pub fn manufacturer_matches(&self, manufacturer: &str) -> bool {
        self.selected_manufacturers.is_empty() || self.selected_manufacturers.contains(manufacturer)
    }

    pub fn year_matches(&self, year: &str) -> bool {
        let lower = parse_year_bound(&self.year_from);
        let upper = parse_year_bound(&self.year_to);
        if lower.is_none() && upper.is_none() {
            return true;
        }

        let Ok(value) = year.trim().parse::<u16>() else {
            return false;
        };
        lower.is_none_or(|lo| value >= lo) && upper.is_none_or(|hi| value <= hi)
    }
}

#[cfg(test)]
mod tests {
    use super::FilterSettings;

    fn encoded_without_field(field: &str) -> serde_json::Value {
        let mut encoded = serde_json::to_value(FilterSettings {
            search_text: "Pac-Man".into(),
            ..FilterSettings::default()
        })
        .unwrap();
        encoded.as_object_mut().unwrap().remove(field);
        encoded
    }

    fn year_filter(from: &str, to: &str) -> FilterSettings {
        FilterSettings {
            year_from: from.to_owned(),
            year_to: to.to_owned(),
            ..FilterSettings::default()
        }
    }

    #[test]
    fn missing_romless_key_in_old_settings_defaults_to_hiding_systems() {
        let restored: FilterSettings =
            serde_json::from_value(encoded_without_field("hide_romless_systems")).unwrap();
        assert!(restored.hide_romless_systems);
        assert_eq!(restored.search_text, "Pac-Man");
    }

    #[test]
    fn opting_out_of_romless_hiding_round_trips_and_changes_matching() {
        let settings = FilterSettings {
            hide_romless_systems: false,
            ..FilterSettings::default()
        };
        let encoded = serde_json::to_string(&settings).unwrap();
        let restored: FilterSettings = serde_json::from_str(&encoded).unwrap();
        assert!(!restored.hide_romless_systems);
        assert!(restored.rom_requirement_matches(false));
        assert!(restored.rom_requirement_matches(true));

        let defaults = FilterSettings::default();
        assert!(!defaults.rom_requirement_matches(false));
        assert!(defaults.rom_requirement_matches(true));
    }

    #[test]
    fn year_filter_accepts_only_years_inside_closed_range() {
        let filters = year_filter("1970", "1979");
        for accepted in ["1970", "1975", "1979"] {
            assert!(filters.year_matches(accepted), "{accepted}");
        }
        for rejected in ["1969", "1980", "????", "197"] {
            assert!(!filters.year_matches(rejected), "{rejected}");
        }
    }

    #[test]
    fn year_filter_treats_missing_or_malformed_bounds_as_unbounded() {
        let mut filters = year_filter("1990", "");
        assert!(!filters.year_matches("1989"));
        assert!(filters.year_matches("1990"));
        assert!(filters.year_matches("2024"));

        filters.year_from = "19".to_owned();
        assert!(filters.year_matches("1989"));
        assert!(filters.year_matches("????"));

        let upper_only = year_filter("", "1985");
        assert!(upper_only.year_matches("1970"));
        assert!(upper_only.year_matches("1985"));
        assert!(!upper_only.year_matches("1986"));
    }
}
