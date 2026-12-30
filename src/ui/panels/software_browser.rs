//! The page with the software of consoles and computers.

use crate::mame::software_catalog::{Software, SoftwareCatalog, Support};
use crate::models::AppConfig;
use crate::ui::redesign::tokens::RedesignTokens as Theme;
use crate::ui::redesign::{fonts, widgets};
use crate::{tr, trf};
use eframe::egui::{self, RichText};
use egui_extras::{Column, TableBuilder};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

const ROW_HEIGHT: f32 = 28.0;
const PROBLEMS_SHOWN: usize = 12;
const FILE_CHECK_HINT: &str =
    "Looks only for a file or folder with the right name. What is in it is not checked.";

/// The folders a shelf is made from; other folders need another shelf.
#[derive(Clone, PartialEq, Eq)]
struct Folders {
    lists: PathBuf,
    roms: Vec<PathBuf>,
}

#[derive(Default)]
struct Progress {
    done: AtomicUsize,
    all: AtomicUsize,
}

#[derive(Default)]
enum Stage {
    #[default]
    Empty,
    Reading(Arc<Progress>, JoinHandle<Result<Shelf, String>>),
    Ready(Shelf),
    Failed(String),
}

/// A cartridge, disk or tape chosen to be started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SoftwareLaunch {
    pub list: String,
    pub software: String,
    pub title: String,
}

#[derive(Default)]
pub struct SoftwareBrowser {
    folders: Option<Folders>,
    stage: Stage,
    query: String,
    /// The id of the only list to show.
    only: Option<String>,
}

impl SoftwareBrowser {
    /// Read everything again the next time the page is open.
    pub fn reload(&mut self) {
        self.folders = None;
    }

    pub fn show(&mut self, ui: &mut egui::Ui, config: &AppConfig) -> Option<SoftwareLaunch> {
        let mut launch = None;
        ui.horizontal(|ui| {
            ui.label(RichText::new(tr!("Software lists")).font(fonts::bold(20.0)));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if widgets::secondary_button(ui, tr!("Refresh")).clicked() {
                    self.reload();
                }
            });
        });
        ui.add_space(8.0);

        let Some(lists) = config.hash_path.clone().or_else(|| lists_of_mame(config)) else {
            message(
                ui,
                tr!("The software lists were not found"),
                tr!("Choose the folder with MAME's hash files in the settings."),
            );
            return None;
        };
        self.follow(
            Folders {
                lists,
                roms: config.software_rom_paths.clone(),
            },
            ui.ctx(),
        );

        match &mut self.stage {
            Stage::Empty => {}
            Stage::Reading(progress, _) => show_progress(ui, progress),
            Stage::Failed(reason) => message(ui, tr!("The software lists cannot be shown"), reason),
            Stage::Ready(shelf) => {
                shelf.show_summary(ui);
                ui.add_space(8.0);
                show_filters(ui, &shelf.catalog, &mut self.query, &mut self.only);
                ui.add_space(8.0);
                shelf.filter(&self.query, self.only.as_deref());
                launch = shelf.show_table(ui);
            }
        }
        launch
    }

    /// Start reading when the folders are new and take over what was read.
    fn follow(&mut self, folders: Folders, ctx: &egui::Context) {
        if self.folders.as_ref() != Some(&folders) {
            let progress = Arc::new(Progress::default());
            let reader = {
                let (progress, folders) = (Arc::clone(&progress), folders.clone());
                std::thread::spawn(move || Shelf::read(&folders, &progress))
            };
            self.stage = Stage::Reading(progress, reader);
            self.folders = Some(folders);
        }
        if let Stage::Reading(_, reader) = &self.stage {
            if !reader.is_finished() {
                ctx.request_repaint_after(Duration::from_millis(80));
                return;
            }
            let Stage::Reading(_, reader) = std::mem::take(&mut self.stage) else {
                return;
            };
            self.stage = match reader.join() {
                Ok(Ok(shelf)) => Stage::Ready(shelf),
                Ok(Err(reason)) => Stage::Failed(reason),
                Err(_) => Stage::Failed(tr!("Reading the lists stopped by mistake.").to_owned()),
            };
            if let Stage::Ready(shelf) = &self.stage
                && !shelf.has_list(self.only.as_deref())
            {
                self.only = None;
            }
        }
    }
}

/// The lists that come with MAME, for when no folder was chosen.
fn lists_of_mame(config: &AppConfig) -> Option<PathBuf> {
    let program = config.mame_executables.get(config.selected_mame_index);
    let beside_program = program.and_then(|mame| Path::new(&mame.path).parent());
    beside_program
        .into_iter()
        .chain(config.home_path.as_deref())
        .chain(
            [
                "/usr/lib/mame",
                "/usr/share/mame",
                "/usr/share/games/mame",
                "/usr/local/share/mame",
            ]
            .map(Path::new),
        )
        .map(|folder| folder.join("hash"))
        .find(|folder| folder.is_dir())
}

/// What was read, with all the table needs to be drawn at once.
struct Shelf {
    catalog: SoftwareCatalog,
    /// In small letters, all the texts of each item.
    haystacks: Vec<String>,
    /// Whether there is a file for each item; empty without a ROM folder.
    has_files: Vec<bool>,
    /// The items to show and the filter they passed.
    rows: Vec<usize>,
    rows_for: Option<(String, Option<String>)>,
}

impl Shelf {
    fn read(folders: &Folders, progress: &Progress) -> Result<Self, String> {
        let catalog = SoftwareCatalog::read_folder(&folders.lists, |done, all| {
            progress.done.fetch_max(done, Ordering::Relaxed);
            progress.all.store(all, Ordering::Relaxed);
        })
        .map_err(|error| format!("{error:#}"))?;
        Ok(Self::new(catalog, software_files(&folders.roms).as_ref()))
    }

    fn new(catalog: SoftwareCatalog, files: Option<&HashSet<(String, String)>>) -> Self {
        let haystacks = catalog.software.iter().map(haystack).collect();
        let has_files = files.map_or_else(Vec::new, |files| {
            let key = |item: &Software| (item.source.id.to_lowercase(), item.id.to_lowercase());
            let found = catalog
                .software
                .iter()
                .map(|item| files.contains(&key(item)));
            found.collect()
        });
        Self {
            catalog,
            haystacks,
            has_files,
            rows: Vec::new(),
            rows_for: None,
        }
    }

    fn has_list(&self, id: Option<&str>) -> bool {
        id.is_none_or(|id| self.catalog.sources.iter().any(|source| source.id == id))
    }

    /// Keep the items of the list `only` that have every word of `query`.
    fn filter(&mut self, query: &str, only: Option<&str>) {
        let wanted = (query.to_lowercase(), only.map(str::to_owned));
        if self.rows_for.as_ref() == Some(&wanted) {
            return;
        }
        let words: Vec<&str> = wanted.0.split_whitespace().collect();
        let items = self.catalog.software.iter().zip(&self.haystacks);
        self.rows = items
            .enumerate()
            .filter(|(_, (item, text))| {
                only.is_none_or(|id| item.source.id == id)
                    && words.iter().all(|word| text.contains(word))
            })
            .map(|(index, _)| index)
            .collect();
        self.rows_for = Some(wanted);
    }

    fn show_summary(&self, ui: &mut egui::Ui) {
        let mut facts = vec![
            trf!(
                "{} lists",
                widgets::format_count(self.catalog.sources.len())
            ),
            trf!(
                "{} titles",
                widgets::format_count(self.catalog.software.len())
            ),
        ];
        if !self.has_files.is_empty() {
            let there = self.has_files.iter().filter(|there| **there).count();
            facts.push(trf!("{} with files", widgets::format_count(there)));
        }
        ui.label(RichText::new(facts.join(" · ")).color(Theme::TEXT_SECONDARY()))
            .on_hover_text(crate::i18n::t(FILE_CHECK_HINT));

        let problems = &self.catalog.problems;
        if problems.is_empty() {
            return;
        }
        ui.collapsing(trf!("{} files could not be read", problems.len()), |ui| {
            for problem in problems.iter().take(PROBLEMS_SHOWN) {
                ui.label(problem);
            }
            if let Some(more @ 1..) = problems.len().checked_sub(PROBLEMS_SHOWN) {
                ui.label(trf!("and {} more", more));
            }
        });
    }

    fn show_table(&self, ui: &mut egui::Ui) -> Option<SoftwareLaunch> {
        if self.rows.is_empty() {
            message(
                ui,
                tr!("Nothing matches"),
                tr!("Try fewer words or another list."),
            );
            return None;
        }
        // Title and width; the width of `None` is what the others leave.
        let mut columns = vec![
            (tr!("List"), Some(110.0)),
            (tr!("Name"), Some(130.0)),
            (tr!("Title"), None),
            (tr!("Year"), Some(64.0)),
            (tr!("Publisher"), Some(150.0)),
            (tr!("Works"), Some(76.0)),
            (tr!("Media"), Some(130.0)),
        ];
        if !self.has_files.is_empty() {
            columns.push((tr!("Files"), Some(76.0)));
        }
        columns.push((tr!("Play"), Some(58.0)));
        let height = ui.available_height().max(ROW_HEIGHT * 5.0);
        let mut table = TableBuilder::new(ui)
            .striped(true)
            .resizable(true)
            .max_scroll_height(height);
        for (_, width) in &columns {
            table = table.column(match width {
                Some(width) => Column::initial(*width).at_least(48.0).clip(true),
                None => Column::remainder().at_least(200.0).clip(true),
            });
        }
        let mut launch = None;
        table
            .header(ROW_HEIGHT, |mut header| {
                for (title, _) in &columns {
                    header.col(|ui| {
                        ui.label(RichText::new(*title).font(fonts::semibold(12.0)));
                    });
                }
            })
            .body(|body| {
                body.rows(ROW_HEIGHT, self.rows.len(), |mut row| {
                    let index = self.rows[row.index()];
                    let item = &self.catalog.software[index];
                    row.col(|ui| {
                        ui.label(&item.source.id).on_hover_text(&item.source.title);
                    });
                    row.col(|ui| {
                        let name = ui.label(&item.id);
                        if let Some(original) = &item.original {
                            name.on_hover_text(trf!("A version of {}", original));
                        }
                    });
                    for text in [&item.title, &item.year, &item.maker] {
                        row.col(|ui| {
                            ui.label(text);
                        });
                    }
                    row.col(|ui| {
                        ui.label(match item.support {
                            Support::Full => tr!("Yes"),
                            Support::Partial => tr!("Partly"),
                            Support::None => tr!("No"),
                        });
                    });
                    row.col(|ui| {
                        ui.label(format!("{} {}", item.media, item.slots.join(", ")));
                    });
                    if let Some(there) = self.has_files.get(index) {
                        let (text, color) = if *there {
                            (tr!("Found"), Theme::STATUS_OK())
                        } else {
                            (tr!("Missing"), Theme::TEXT_FAINT())
                        };
                        row.col(|ui| {
                            ui.colored_label(color, text)
                                .on_hover_text(crate::i18n::t(FILE_CHECK_HINT));
                        });
                    }
                    row.col(|ui| {
                        let can_play = self.has_files.get(index).is_none_or(|there| *there);
                        let button = ui.add_enabled(can_play, egui::Button::new("▶").small());
                        if button.on_hover_text(tr!("Play")).clicked() {
                            launch = Some(SoftwareLaunch {
                                list: item.source.id.clone(),
                                software: item.id.clone(),
                                title: item.title.clone(),
                            });
                        }
                    });
                });
            });
        launch
    }
}

fn haystack(item: &Software) -> String {
    [
        &item.id,
        &item.title,
        &item.maker,
        &item.year,
        &item.source.id,
        &item.source.title,
    ]
    .map(|text| text.to_lowercase())
    .join("\n")
}

/// List and name of the software with a file, as `<folder>/<list>/<name>.zip`
/// or a folder with files. `None` when no folder can be read.
fn software_files(roots: &[PathBuf]) -> Option<HashSet<(String, String)>> {
    let folders: Vec<_> = roots
        .iter()
        .filter_map(|root| root.read_dir().ok())
        .collect();
    if folders.is_empty() {
        return None;
    }
    let small = |name: Option<&std::ffi::OsStr>| Some(name?.to_str()?.to_lowercase());
    let mut found = HashSet::new();
    for list in folders.into_iter().flatten().flatten() {
        let (Some(id), Ok(items)) = (small(Some(&list.file_name())), list.path().read_dir()) else {
            continue;
        };
        for path in items.flatten().map(|item| item.path()) {
            let name = if path.is_dir() {
                holds_a_file(&path).then(|| path.file_name())
            } else {
                matches!(small(path.extension()).as_deref(), Some("zip" | "7z"))
                    .then(|| path.file_stem())
            };
            if let Some(name) = name.and_then(small) {
                found.insert((id.clone(), name));
            }
        }
    }
    Some(found)
}

fn holds_a_file(folder: &Path) -> bool {
    let mut items = walkdir::WalkDir::new(folder).into_iter().flatten();
    items.any(|item| item.file_type().is_file())
}

fn show_filters(
    ui: &mut egui::Ui,
    catalog: &SoftwareCatalog,
    query: &mut String,
    only: &mut Option<String>,
) {
    ui.horizontal(|ui| {
        egui::ComboBox::from_id_salt("software_source")
            .width(200.0)
            .selected_text(only.as_deref().unwrap_or(tr!("All lists")))
            .show_ui(ui, |ui| {
                ui.selectable_value(only, None, tr!("All lists"));
                for source in &catalog.sources {
                    ui.selectable_value(only, Some(source.id.clone()), &source.id)
                        .on_hover_text(&source.title);
                }
            });
        egui::TextEdit::singleline(query)
            .hint_text(tr!("Search title, publisher, year…"))
            .desired_width(ui.available_width().min(460.0))
            .show(ui);
    });
}

fn show_progress(ui: &mut egui::Ui, progress: &Progress) {
    let done = progress.done.load(Ordering::Relaxed);
    let all = progress.all.load(Ordering::Relaxed);
    ui.add_space(ui.available_height() * 0.3);
    ui.vertical_centered(|ui| {
        ui.label(RichText::new(tr!("Reading the software lists")).font(fonts::semibold(15.0)));
        ui.add_space(10.0);
        if all == 0 {
            ui.spinner();
        } else {
            let bar = egui::ProgressBar::new(done as f32 / all as f32);
            ui.add(bar.desired_width(320.0).text(trf!("{} of {}", done, all)));
        }
    });
}

fn message(ui: &mut egui::Ui, title: &str, detail: &str) {
    ui.add_space(ui.available_height() * 0.3);
    ui.vertical_centered(|ui| {
        ui.label(RichText::new(title).font(fonts::semibold(15.0)));
        ui.add_space(6.0);
        ui.label(RichText::new(detail).color(Theme::TEXT_SECONDARY()));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mame::software_catalog::SoftwareSource;

    fn shelf(items: &[(&str, &str, &str)], files: Option<&[(&str, &str)]>) -> Shelf {
        let software = items.iter().map(|(list, id, title)| Software {
            source: Arc::new(SoftwareSource {
                id: list.to_string(),
                title: format!("All of {list}"),
            }),
            id: id.to_string(),
            title: title.to_string(),
            ..Software::default()
        });
        let catalog = SoftwareCatalog {
            software: software.collect(),
            ..SoftwareCatalog::default()
        };
        let files = files.map(|files| {
            let owned = files.iter().map(|(a, b)| (a.to_string(), b.to_string()));
            owned.collect::<HashSet<_>>()
        });
        Shelf::new(catalog, files.as_ref())
    }

    const ITEMS: [(&str, &str, &str); 3] = [
        ("vcs", "tennis", "Tennis Match"),
        ("NES", "Tennis", "Great Tennis"),
        ("NES", "golf", "Golf"),
    ];

    #[test]
    fn a_search_needs_all_words_in_any_order_and_the_chosen_list() {
        let mut shelf = shelf(&ITEMS, None);
        for (query, only, rows) in [
            ("", None, vec![0, 1, 2]),
            ("tennis", None, vec![0, 1]),
            (" MATCH  ten ", None, vec![0]),
            ("tennis golf", None, vec![]),
            ("", Some("NES"), vec![1, 2]),
            ("tennis", Some("NES"), vec![1]),
            ("all of vcs", None, vec![0]),
        ] {
            shelf.filter(query, only);
            assert_eq!(shelf.rows, rows, "{query:?} in {only:?}");
        }
    }

    #[test]
    fn files_are_matched_by_list_and_name_without_regard_to_case() {
        assert!(shelf(&ITEMS, None).has_files.is_empty());
        let shelf = shelf(&ITEMS, Some(&[("nes", "tennis"), ("vcs", "golf")]));
        assert_eq!(shelf.has_files, [false, true, false]);
    }

    #[test]
    fn archives_and_folders_with_files_count_as_software_files() {
        let root = tempfile::tempdir().unwrap();
        let list = root.path().join("NES");
        for folder in ["empty/inner", "disc/inner"] {
            std::fs::create_dir_all(list.join(folder)).unwrap();
        }
        for file in ["Golf.ZIP", "chess.7z", "notes.txt", "disc/inner/a.chd"] {
            std::fs::write(list.join(file), "").unwrap();
        }
        let roots = [root.path().join("absent"), root.path().to_path_buf()];

        assert_eq!(software_files(&roots[..1]), None);
        let mut found: Vec<_> = software_files(&roots).unwrap().into_iter().collect();
        found.sort();
        let expected = ["chess", "disc", "golf"].map(|name| ("nes".to_owned(), name.to_owned()));
        assert_eq!(found, expected);
    }
}
