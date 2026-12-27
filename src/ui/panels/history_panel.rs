// src/ui/panels/history_panel.rs
use crate::models::AppConfig;
use crate::tr;
use eframe::egui;
use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

const XML_CACHE_PREFIX: &str = "history_xml_";

#[derive(Debug, Clone, Copy, PartialEq)]
enum HistoryTab {
    History,
    MameInfo,
    Other,
}

impl HistoryTab {
    const TABS: [(Self, &'static str); 3] = [
        (Self::History, "History"),
        (Self::MameInfo, "MAME Info"),
        (Self::Other, "Other"),
    ];

    fn slot(self) -> usize {
        match self {
            Self::History => 0,
            Self::MameInfo => 1,
            Self::Other => 2,
        }
    }
}

/// HistoryPanel displays game history and information from various DAT files
pub struct HistoryPanel {
    cache: HashMap<String, String>,
    misses: HashSet<String>,
    selected_game: Option<String>,
    selected_rom: Option<String>,
    source_paths: [Option<PathBuf>; 5],
    loading: bool,
    active_tab: HistoryTab,
    bodies: [String; 3],
}

impl HistoryPanel {
    pub fn new() -> Self {
        Self {
            cache: HashMap::new(),
            misses: HashSet::new(),
            selected_game: None,
            selected_rom: None,
            source_paths: std::array::from_fn(|_| None),
            loading: false,
            active_tab: HistoryTab::History,
            bodies: [String::new(), String::new(), String::new()],
        }
    }

    /// Update the selected game from borrowed names, avoiding clones on frames
    /// where the selection and all configured sources are unchanged.
    pub fn set_selected_game_ref(
        &mut self,
        game_name: Option<&str>,
        rom_name: Option<&str>,
        config: &AppConfig,
    ) {
        let paths_changed = self.source_paths[0].as_deref() != config.history_path.as_deref()
            || self.source_paths[1].as_deref() != config.mameinfo_dat_path.as_deref()
            || self.source_paths[2].as_deref() != config.command_dat_path.as_deref()
            || self.source_paths[3].as_deref() != config.hiscore_dat_path.as_deref()
            || self.source_paths[4].as_deref() != config.gameinit_dat_path.as_deref();
        if paths_changed {
            self.source_paths = [
                config.history_path.clone(),
                config.mameinfo_dat_path.clone(),
                config.command_dat_path.clone(),
                config.hiscore_dat_path.clone(),
                config.gameinit_dat_path.clone(),
            ];
            self.cache.clear();
            self.misses.clear();
        }
        if self.selected_game.as_deref() == game_name
            && self.selected_rom.as_deref() == rom_name
            && !paths_changed
        {
            return;
        }
        self.selected_game = game_name.map(str::to_string);
        self.selected_rom = rom_name.map(str::to_string);
        self.loading = true;
        for body in &mut self.bodies {
            body.clear();
        }

        if let Some(rom_name) = rom_name {
            let rom = rom_name.strip_suffix(".zip").unwrap_or(rom_name);
            self.load_game_history(rom, config);
        }

        self.loading = false;
    }

    fn load_game_history(&mut self, rom_name: &str, config: &AppConfig) {
        if let Some(history_path) = &config.history_path {
            self.load_history_xml(history_path, rom_name);

            let exact_key = format!("{XML_CACHE_PREFIX}{rom_name}");
            if let Some(text) = self.cache.get(&exact_key) {
                self.bodies[HistoryTab::History.slot()] = text.clone();
            } else {
                let wanted = rom_name.to_lowercase();
                let fallback = self.cache.iter().find_map(|(key, value)| {
                    key.strip_prefix(XML_CACHE_PREFIX)
                        .filter(|cached_rom| cached_rom.to_lowercase() == wanted)
                        .map(|_| value.clone())
                });
                if let Some(text) = fallback {
                    self.bodies[HistoryTab::History.slot()] = text;
                }
            }
        }

        if let Some(mameinfo_path) = &config.mameinfo_dat_path
            && let Some(text) = self.load_dat_file(mameinfo_path, rom_name, "mameinfo")
        {
            self.bodies[HistoryTab::MameInfo.slot()] = text;
        }

        let mut combined = String::new();
        if let Some(command_path) = &config.command_dat_path
            && let Some(text) = self.load_dat_file(command_path, rom_name, "command")
        {
            append_section(&mut combined, tr!("Commands"), &text);
        }
        if let Some(hiscore_path) = &config.hiscore_dat_path
            && let Some(text) = self.load_dat_file(hiscore_path, rom_name, "hiscore")
        {
            append_section(&mut combined, tr!("High Score Info"), &text);
        }
        if let Some(gameinit_path) = &config.gameinit_dat_path
            && let Some(text) = self.load_dat_file(gameinit_path, rom_name, "gameinit")
        {
            append_section(&mut combined, tr!("Game Init Info"), &text);
        }
        self.bodies[HistoryTab::Other.slot()] = combined;
    }

    fn active_body(&self) -> &String {
        &self.bodies[self.active_tab.slot()]
    }

    /// Show history in the redesign detail page without nesting another
    /// scrolling text editor inside the page scroll area.
    pub fn show_redesign_reader(&mut self, ui: &mut egui::Ui, min_body_height: f32) {
        ui.label(
            egui::RichText::new(tr!("Game Information"))
                .size(18.0)
                .strong(),
        );
        ui.add_space(10.0);

        if self.selected_game.is_some() && !self.loading {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                for (tab, label) in HistoryTab::TABS {
                    if ui
                        .selectable_label(self.active_tab == tab, crate::i18n::t(label))
                        .clicked()
                    {
                        self.active_tab = tab;
                    }
                }
            });
            ui.add_space(8.0);
            ui.separator();
            ui.add_space(10.0);
        }

        ui.scope(|ui| {
            ui.set_min_height(min_body_height.max(160.0));
            if self.loading {
                ui.centered_and_justified(|ui| {
                    ui.label(tr!("Loading history data..."));
                });
            } else if self.selected_game.is_some() {
                let content = self.active_body();

                if content.is_empty() {
                    match self.active_tab {
                        HistoryTab::History => {
                            ui.label(tr!("No history entry loaded for this set."));
                            ui.label(
                                tr!("Point history.xml in Settings -> Directories to enable game history."),
                            );
                        }
                        HistoryTab::MameInfo => {
                            ui.label(tr!("No MAME info loaded for this set."));
                            ui.label(
                                tr!("Point mameinfo.dat in Settings -> Directories to enable MAME info."),
                            );
                        }
                        HistoryTab::Other => {
                            ui.label(tr!("No additional DAT information loaded for this set."));
                            ui.label(
                                tr!("Point command.dat, hiscore.dat, or gameinit.dat in Directories."),
                            );
                        }
                    }
                } else {
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(content)
                                .monospace()
                                .size(12.0)
                                .color(ui.style().visuals.text_color()),
                        )
                        .wrap(),
                    );
                }
            } else {
                ui.label(tr!("Select a game to view its history and information."));
            }
        });
    }

    fn load_history_xml(&mut self, path: &Path, rom_name: &str) {
        let cache_key = format!("{XML_CACHE_PREFIX}{rom_name}");
        if self.cache.contains_key(&cache_key) || self.misses.contains(&cache_key) || !path.exists()
        {
            return;
        }

        match read_lossy_text(path) {
            Ok(content) => {
                if let Some(entry) = extract_history_entry(&content, rom_name) {
                    self.cache.insert(cache_key, entry);
                } else {
                    self.misses.insert(cache_key);
                }
            }
            Err(error) => {
                eprintln!("Error reading history.xml: {:?}", error);
                self.misses.insert(cache_key);
            }
        }
    }

    fn load_dat_file(&mut self, path: &Path, rom_name: &str, dat_type: &str) -> Option<String> {
        let cache_key = format!("{dat_type}_{rom_name}");
        if let Some(cached) = self.cache.get(&cache_key) {
            return Some(cached.clone());
        }
        if self.misses.contains(&cache_key) || !path.exists() {
            return None;
        }

        match read_lossy_text(path) {
            Ok(content) => {
                if let Some(text) = extract_dat_text(&content, rom_name) {
                    self.cache.insert(cache_key, text.clone());
                    Some(text)
                } else {
                    self.misses.insert(cache_key);
                    None
                }
            }
            Err(error) => {
                eprintln!("Error reading {}: {:?}", dat_type, error);
                self.misses.insert(cache_key);
                None
            }
        }
    }

    /// Clear the cache (useful when files are updated)
    pub fn clear_cache(&mut self) {
        self.cache.clear();
        self.misses.clear();
        self.selected_game = None;
        self.selected_rom = None;
        self.loading = false;
        for body in &mut self.bodies {
            body.clear();
        }
    }
}

fn append_section(out: &mut String, heading: &str, body: &str) {
    if !out.is_empty() {
        out.push_str("\n\n");
    }
    out.push_str("=== ");
    out.push_str(heading);
    out.push_str(" ===\n");
    out.push_str(body);
}

fn has_name_attribute(tag: &BytesStart<'_>, wanted: &str) -> bool {
    let name = tag.try_get_attribute("name").ok().flatten();
    name.is_some_and(|name| *name.value == *wanted.as_bytes())
}

/// What `history.xml` tells of a game. An entry first names the machines and
/// the software it is about, and has its text after that.
fn extract_history_entry(content: &str, rom_name: &str) -> Option<String> {
    let mut reader = Reader::from_str(content);
    let mut is_about_game = false;
    loop {
        let tag = match reader.read_event() {
            Ok(Event::Start(tag) | Event::Empty(tag)) => tag,
            Ok(Event::Eof) => return None,
            Ok(_) => continue,
            Err(error) => {
                let place = reader.error_position();
                eprintln!("history.xml is damaged at byte {place}: {error}");
                return None;
            }
        };
        match tag.name().as_ref() {
            b"entry" => is_about_game = false,
            b"system" | b"item" => is_about_game |= has_name_attribute(&tag, rom_name),
            b"text" if is_about_game => {
                let text = reader.read_text(tag.name()).ok()?;
                let text = text.decode().ok()?;
                let text = quick_xml::escape::unescape(&text).unwrap_or(text.clone());
                // What follows tells how to contribute to the file.
                let text = text.split("-CONTRIBUTE-").next()?.trim();
                if !text.is_empty() {
                    return Some(text.to_owned());
                }
            }
            _ => {}
        }
    }
}

/// Start of the entry for a set. One `$info=` line may name several sets, and
/// a name may be the beginning of another one.
fn find_info_entry(content: &str, rom_name: &str) -> Option<usize> {
    for (start, marker) in content.match_indices("$info=") {
        let rest = &content[start + marker.len()..];
        if rest
            .lines()
            .next()
            .is_some_and(|names| names.split(',').any(|name| name.trim() == rom_name))
        {
            return Some(start);
        }
    }
    None
}

fn extract_dat_text(content: &str, rom_name: &str) -> Option<String> {
    let start = find_info_entry(content, rom_name)?;
    let from_entry = &content[start..];
    let newline = from_entry.find('\n');
    let entry_end = newline.map_or(from_entry.len(), |newline| {
        let after_info = &from_entry[newline + 1..];
        newline + 1 + after_info.find("$info=").unwrap_or(after_info.len())
    });

    if let Some(newline) = newline {
        let after_info = &from_entry[newline + 1..];
        let end = entry_end - newline - 1;
        let body = &after_info[..end];
        let mut cleaned = String::new();
        for line in body.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('$') {
                continue;
            }
            if !cleaned.is_empty() {
                cleaned.push('\n');
            }
            cleaned.push_str(trimmed);
        }
        if !cleaned.is_empty() {
            return Some(cleaned);
        }
    }

    let entry = &from_entry[..entry_end];
    if let Some(bio_start) = entry.find("$bio") {
        let bio = &entry[bio_start + 4..];
        if let Some(bio_end) = bio.find("$end") {
            let body = bio[..bio_end].trim();
            if !body.is_empty() {
                let mut cleaned = String::new();
                for line in body.lines() {
                    let trimmed = line.trim();
                    if trimmed.is_empty() {
                        continue;
                    }
                    if !cleaned.is_empty() {
                        cleaned.push('\n');
                    }
                    cleaned.push_str(trimmed);
                }
                return Some(cleaned);
            }
        }
    }

    None
}

fn read_lossy_text(path: &Path) -> std::io::Result<String> {
    let bytes = fs::read(path)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

#[cfg(test)]
mod tests {
    use super::{AppConfig, HistoryPanel, extract_dat_text, find_info_entry};

    impl HistoryPanel {
        /// Update the selected game and load its history
        pub fn set_selected_game(
            &mut self,
            game_name: Option<String>,
            rom_name: Option<String>,
            config: &AppConfig,
        ) {
            self.set_selected_game_ref(game_name.as_deref(), rom_name.as_deref(), config);
        }
    }

    const INFO_DAT: &str = "$info=pacmanap\r\nA\r\n$info=puckman,pacman\r\nB\r\n";
    const HISTORY_XML: &str = r#"<history>
        <entry>
            <systems><system name="pacman"/></systems>
            <text>PACMAN HISTORY</text>
        </entry>
        <entry>
            <systems><system name="galaga"/></systems>
            <text>GALAGA HISTORY</text>
        </entry>
    </history>"#;

    use super::extract_history_entry;

    #[test]
    fn history_is_found_by_machine_or_software_and_keeps_its_characters() {
        let file = r#"<history>
            <entry><systems><system name="puckman"/><system name="pacman"></system></systems>
            <text>Eat &amp; run.

  &quot;Waka&quot; &lt;3
- CONTRIBUTE -
-CONTRIBUTE-
Edit this entry</text></entry>
            <entry><software><item list="nes" name="smb"/></software><text>Jump.</text></entry>
            <entry><systems><system name="empty"/></systems><text> </text></entry>
            <entry><systems><system name="last"/></systems><text>Cut"#;
        let read = |name| extract_history_entry(file, name);
        let pacman = "Eat & run.\n\n  \"Waka\" <3\n- CONTRIBUTE -";
        assert_eq!(read("pacman").as_deref(), Some(pacman));
        assert_eq!(read("puckman").as_deref(), Some(pacman));
        assert_eq!(read("smb").as_deref(), Some("Jump."));
        for name in ["pac", "nes", "empty", "last"] {
            assert_eq!(read(name), None, "{name}");
        }
    }

    #[test]
    fn info_markers_match_complete_set_names_only() {
        let second_entry = INFO_DAT
            .find("$info=puckman")
            .expect("fixture has a second info marker");

        assert_eq!(find_info_entry(INFO_DAT, "pacman"), Some(second_entry));
        assert_eq!(find_info_entry(INFO_DAT, "puckman"), Some(second_entry));
        assert_eq!(find_info_entry(INFO_DAT, "pacmanap"), Some(0));
        assert_eq!(find_info_entry(INFO_DAT, "pac"), None);
    }

    fn history_config(directory: &std::path::Path) -> AppConfig {
        let path = directory.join("history.xml");
        std::fs::write(&path, HISTORY_XML).expect("write history fixture");
        AppConfig {
            history_path: Some(path),
            ..Default::default()
        }
    }

    #[test]
    fn changing_configured_paths_reloads_the_same_selected_game() {
        let directory = tempfile::tempdir().expect("tempdir");
        let config = history_config(directory.path());
        let mut panel = HistoryPanel::new();

        panel.set_selected_game(
            Some("pacman".into()),
            Some("pacman".into()),
            &AppConfig::default(),
        );
        assert!(panel.bodies[0].is_empty());

        panel.set_selected_game(Some("pacman".into()), Some("pacman".into()), &config);
        assert_eq!(panel.bodies[0], "PACMAN HISTORY");
    }

    #[test]
    fn clearing_cache_forces_reload_and_drops_stale_bodies() {
        let directory = tempfile::tempdir().expect("tempdir");
        let config = history_config(directory.path());
        let mut panel = HistoryPanel::new();
        panel.set_selected_game(Some("pacman".into()), Some("pacman".into()), &config);
        assert_eq!(panel.bodies[0], "PACMAN HISTORY");

        panel.clear_cache();
        assert_eq!(panel.selected_game, None);
        assert!(panel.bodies.iter().all(String::is_empty));

        panel.set_selected_game(Some("pacman".into()), Some("pacman".into()), &config);
        assert_eq!(panel.bodies[0], "PACMAN HISTORY");
    }

    #[test]
    fn missing_history_entry_is_cached_as_a_miss() {
        let directory = tempfile::tempdir().expect("tempdir");
        let config = history_config(directory.path());
        let mut panel = HistoryPanel::new();

        panel.set_selected_game(Some("unknown".into()), Some("unknown".into()), &config);
        assert!(panel.bodies[0].is_empty());
        assert!(panel.misses.contains("history_xml_unknown"));
    }

    #[test]
    fn bio_fallback_does_not_steal_text_from_a_later_entry() {
        let dat = "$info=first\n$info=second\n$bio\nSECOND BIO\n$end\n";

        assert_eq!(extract_dat_text(dat, "first"), None);
        assert_eq!(
            extract_dat_text(dat, "second").as_deref(),
            Some("SECOND BIO")
        );
    }
}
