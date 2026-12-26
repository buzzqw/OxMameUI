//! The software of consoles and computers, read from MAME's `hash` folder.
//!
//! Every XML file there describes one list, such as the cartridges of the
//! Atari 2600. The files are independent, so several are read at a time.

use anyhow::{Context, Result, bail};
use quick_xml::escape::resolve_predefined_entity;
use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader, XmlVersion};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

const MAX_READERS: usize = 8;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct SoftwareSource {
    pub id: String,
    pub title: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Support {
    #[default]
    Full,
    Partial,
    None,
}

#[derive(Debug, Default)]
pub struct Software {
    pub source: Arc<SoftwareSource>,
    pub id: String,
    pub title: String,
    pub year: String,
    pub maker: String,
    pub support: Support,
    /// The original this one is a version of.
    pub original: Option<String>,
    /// How many cartridges, disks or tapes it comes on.
    pub media: usize,
    /// Where they go, such as `a2600_cart`; each kind once.
    pub slots: Vec<String>,
}

#[derive(Debug, Default)]
pub struct SoftwareCatalog {
    pub sources: Vec<Arc<SoftwareSource>>,
    pub software: Vec<Software>,
    /// Files that could not be read, with the reason.
    pub problems: Vec<String>,
}

impl SoftwareCatalog {
    /// Read all lists of a folder. `progress` gets the files done and their
    /// number, from any of the reading threads.
    pub fn read_folder(folder: &Path, progress: impl Fn(usize, usize) + Sync) -> Result<Self> {
        let mut files: Vec<PathBuf> = std::fs::read_dir(folder)
            .with_context(|| format!("Cannot open the folder {}", folder.display()))?
            .flatten()
            .map(|item| item.path())
            .filter(|path| {
                path.extension()
                    .is_some_and(|kind| kind.eq_ignore_ascii_case("xml"))
            })
            .collect();
        files.sort_unstable();
        progress(0, files.len());

        let next = AtomicUsize::new(0);
        let done = AtomicUsize::new(0);
        let read_files = || {
            let mut part = Self::default();
            while let Some(path) = files.get(next.fetch_add(1, Ordering::Relaxed)) {
                if let Err(problem) = part.add_file(path) {
                    part.problems
                        .push(format!("{}: {problem:#}", path.display()));
                }
                progress(done.fetch_add(1, Ordering::Relaxed) + 1, files.len());
            }
            part
        };
        let readers = std::thread::available_parallelism()
            .map_or(1, |cores| cores.get())
            .min(MAX_READERS)
            .min(files.len().max(1));
        let mut catalog = std::thread::scope(|scope| {
            let others: Vec<_> = (1..readers).map(|_| scope.spawn(read_files)).collect();
            let mut all = read_files();
            for reader in others {
                match reader.join() {
                    Ok(part) => all.append(part),
                    Err(panic) => std::panic::resume_unwind(panic),
                }
            }
            all
        });

        if catalog.sources.is_empty()
            && let Some(problem) = catalog.problems.first()
        {
            bail!("There is no software list in this folder. {problem}");
        }
        catalog.sources.sort_by(|a, b| a.id.cmp(&b.id));
        catalog.problems.sort_unstable();
        catalog.software.sort_by(|a, b| {
            a.source
                .id
                .cmp(&b.source.id)
                .then_with(|| a.title.cmp(&b.title))
                .then_with(|| a.id.cmp(&b.id))
        });
        Ok(catalog)
    }

    fn append(&mut self, mut other: Self) {
        self.sources.append(&mut other.sources);
        self.software.append(&mut other.software);
        self.problems.append(&mut other.problems);
    }

    /// Add the lists of one file, or nothing when it has a mistake.
    fn add_file(&mut self, path: &Path) -> Result<()> {
        let xml = std::fs::read_to_string(path)?;
        let unnamed = path.file_stem().unwrap_or_default().to_string_lossy();
        self.append(parse(&xml, &unnamed)?);
        Ok(())
    }
}

/// The texts of a software item the catalog keeps.
#[derive(Clone, Copy)]
enum Field {
    Title,
    Year,
    Maker,
}

fn parse(xml: &str, unnamed: &str) -> Result<SoftwareCatalog> {
    let mut reader = Reader::from_str(xml);
    let mut catalog = SoftwareCatalog::default();
    let mut item: Option<Software> = None;
    let mut field: Option<(Field, String)> = None;
    let mut depth = 0usize;

    loop {
        let event = reader.read_event()?;
        let closed = matches!(event, Event::Empty(_));
        match event {
            Event::Start(tag) | Event::Empty(tag) => {
                depth += usize::from(!closed);
                match tag.name().as_ref() {
                    b"datafile" => bail!("this is a DAT file of a ROM manager"),
                    b"softwarelist" => {
                        let id = attribute(&tag, "name")?.unwrap_or_else(|| unnamed.to_owned());
                        let title = attribute(&tag, "description")?.unwrap_or_else(|| id.clone());
                        catalog.sources.push(Arc::new(SoftwareSource { id, title }));
                    }
                    b"software" => {
                        if let Some(source) = catalog.sources.last() {
                            let software = software_from(&tag, source)?;
                            if closed {
                                catalog.software.push(software);
                            } else {
                                item = Some(software);
                            }
                        }
                    }
                    b"part" => {
                        if let Some(item) = &mut item {
                            item.media += 1;
                            if let Some(slot) = attribute(&tag, "interface")?
                                && !item.slots.contains(&slot)
                            {
                                item.slots.push(slot);
                            }
                        }
                    }
                    name if item.is_some() && !closed => {
                        let kind = match name {
                            b"description" => Some(Field::Title),
                            b"year" => Some(Field::Year),
                            b"publisher" => Some(Field::Maker),
                            _ => None,
                        };
                        field = kind.map(|kind| (kind, String::new()));
                    }
                    _ => {}
                }
            }
            Event::Text(text) => {
                if let Some((_, value)) = &mut field {
                    value.push_str(&text.xml10_content()?);
                }
            }
            Event::CData(text) => {
                if let Some((_, value)) = &mut field {
                    value.push_str(&text.xml10_content()?);
                }
            }
            Event::GeneralRef(entity) => {
                if let Some((_, value)) = &mut field {
                    match entity.resolve_char_ref()? {
                        Some(character) => value.push(character),
                        None => {
                            let name = entity.decode()?;
                            value.push_str(
                                resolve_predefined_entity(&name)
                                    .with_context(|| format!("unknown entity &{name};"))?,
                            );
                        }
                    }
                }
            }
            Event::End(tag) => {
                depth = depth.saturating_sub(1);
                if let (Some((kind, value)), Some(item)) = (field.take(), &mut item) {
                    let place = match kind {
                        Field::Title => &mut item.title,
                        Field::Year => &mut item.year,
                        Field::Maker => &mut item.maker,
                    };
                    value.trim().clone_into(place);
                }
                if tag.name().as_ref() == b"software" {
                    catalog.software.extend(item.take());
                }
            }
            Event::Eof if depth > 0 => bail!("the file is cut off"),
            Event::Eof => return Ok(catalog),
            _ => {}
        }
    }
}

fn software_from(tag: &BytesStart<'_>, source: &Arc<SoftwareSource>) -> Result<Software> {
    let original = match attribute(tag, "cloneof")? {
        Some(original) => Some(original),
        None => attribute(tag, "romof")?,
    };
    Ok(Software {
        source: Arc::clone(source),
        id: attribute(tag, "name")?.unwrap_or_default(),
        support: match attribute(tag, "supported")?.as_deref() {
            Some("no") => Support::None,
            Some("partial") => Support::Partial,
            _ => Support::Full,
        },
        original,
        ..Software::default()
    })
}

fn attribute(tag: &BytesStart<'_>, name: &str) -> Result<Option<String>> {
    let Some(found) = tag.try_get_attribute(name)? else {
        return Ok(None);
    };
    let value = found.decoded_and_normalized_value(XmlVersion::Implicit1_0, tag.decoder())?;
    Ok(Some(value.into_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    const VCS: &str = r#"<?xml version="1.0"?>
        <!DOCTYPE softwarelist SYSTEM "softwarelist.dtd">
        <!-- <datafile> in a comment is no DAT -->
        <softwarelist name="vcs" description="Pong &amp; friends">
            <software name="tennis">
                <description>Tennis <![CDATA[<& more>]]> &amp;lt; &#x41;</description>
                <year>1979</year>
                <publisher>Somebody</publisher>
                <part name="side1" interface="tape"><dataarea name="x" size="1"/></part>
                <part name="side2" interface="tape"/>
                <part name="disk" interface="floppy"/>
            </software>
            <software name="tennisj" cloneof="tennis" supported="partial">
                <description>Tennis (Japan)</description>
            </software>
            <software name="bare" romof="tennis" supported="no"/>
        </softwarelist>"#;

    #[test]
    fn a_list_gives_its_software_with_texts_media_and_support() {
        let catalog = parse(VCS, "file").unwrap();
        assert_eq!(catalog.sources.len(), 1);
        assert_eq!(catalog.sources[0].id, "vcs");
        assert_eq!(catalog.sources[0].title, "Pong & friends");

        let [tennis, japan, bare] = &catalog.software[..] else {
            panic!("three items expected, not {}", catalog.software.len());
        };
        assert_eq!(tennis.title, "Tennis <& more> &lt; A");
        assert_eq!((&*tennis.year, &*tennis.maker), ("1979", "Somebody"));
        assert_eq!((tennis.media, tennis.support), (3, Support::Full));
        assert_eq!(tennis.slots, ["tape", "floppy"]);
        assert_eq!(tennis.original, None);
        assert_eq!(japan.original.as_deref(), Some("tennis"));
        assert_eq!(japan.support, Support::Partial);
        assert_eq!(bare.original.as_deref(), Some("tennis"));
        assert_eq!(bare.support, Support::None);
        assert!(catalog.software.iter().all(|item| item.source.id == "vcs"));
    }

    #[test]
    fn a_list_without_a_name_is_called_like_its_file() {
        let catalog = parse("<softwarelist/>", "pet_tape").unwrap();
        assert_eq!(catalog.sources[0].id, "pet_tape");
        assert_eq!(catalog.sources[0].title, "pet_tape");
    }

    #[test]
    fn files_that_are_no_software_list_are_refused() {
        for (xml, reason) in [
            ("<datafile><machine name='x'/></datafile>", "DAT file"),
            ("<softwarelist><software name='x'>", "cut off"),
            ("<softwarelist></software></softwarelist>", ""),
            (
                "<softwarelist><software><year>&what;</year></software></softwarelist>",
                "&what;",
            ),
        ] {
            let error = parse(xml, "x").expect_err(xml);
            assert!(error.to_string().contains(reason), "{xml}: {error}");
        }
    }

    #[test]
    fn a_folder_is_read_whole_and_names_its_broken_files() {
        let folder = tempfile::tempdir().unwrap();
        let write = |name: &str, xml: &str| std::fs::write(folder.path().join(name), xml).unwrap();
        for number in (0..20).rev() {
            write(
                &format!("list{number:02}.XML"),
                &format!(
                    "<softwarelist name='l{number:02}'>\
                     <software name='b'><description>Z</description></software>\
                     <software name='c'><description>A</description></software></softwarelist>"
                ),
            );
        }
        write("broken.xml", "<softwarelist>");
        write("notes.txt", "not read");

        let steps = Mutex::new(Vec::new());
        let catalog = SoftwareCatalog::read_folder(folder.path(), |done, all| {
            steps.lock().unwrap().push((done, all));
        })
        .unwrap();

        assert_eq!(catalog.sources.len(), 20);
        let order: Vec<_> = catalog
            .software
            .iter()
            .map(|item| (item.source.id.as_str(), item.id.as_str()))
            .collect();
        assert!(order.is_sorted_by_key(|(list, _)| *list));
        assert_eq!(order[..2], [("l00", "c"), ("l00", "b")]);
        assert_eq!(catalog.problems.len(), 1);
        assert!(catalog.problems[0].contains("broken.xml"));
        let mut steps = steps.into_inner().unwrap();
        steps.sort_unstable();
        assert_eq!(steps, (0..=21).map(|done| (done, 21)).collect::<Vec<_>>());
    }

    #[test]
    fn a_folder_without_lists_says_why() {
        let folder = tempfile::tempdir().unwrap();
        assert!(SoftwareCatalog::read_folder(&folder.path().join("no"), |_, _| {}).is_err());
        std::fs::write(folder.path().join("a.xml"), "<datafile/>").unwrap();
        let error = SoftwareCatalog::read_folder(folder.path(), |_, _| {}).unwrap_err();
        assert!(error.to_string().contains("DAT file"), "{error}");
    }
}
