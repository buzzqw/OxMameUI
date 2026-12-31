//! Asks MAME which machines it knows, and works out what files each needs.

use super::Categories;
use crate::models::{Game, RomProvider, UNCATEGORISED};
use anyhow::{Context, Result, bail, ensure};
use quick_xml::XmlVersion;
use quick_xml::events::{BytesStart, Event};
use quick_xml::reader::Reader;
use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader, Read, Seek};
use std::process::Stdio;

/// So many sets can stand between a clone and the BIOS with one of its ROMs.
const LONGEST_LINE: usize = 8;

/// A machine as MAME describes it.
#[derive(Default)]
struct Machine {
    name: String,
    clone_of: String,
    /// The set that has the ROMs this one shares: the parent or a BIOS.
    rom_of: String,
    source_file: String,
    is_device: bool,
    is_bios: bool,
    description: String,
    year: String,
    maker: String,
    genre: String,
    driver: String,
    driver_status: String,
    players: u32,
    devices: Vec<String>,
    /// The hard disk or CD it needs. The name can be missing.
    disk: Option<String>,
    /// Something it needs is named with the machine itself.
    names_files: bool,
    has_own_roms: bool,
    /// CRC32 of the ROMs only it has, and of those that `rom_of` has too.
    own_roms: Vec<u32>,
    shared_roms: Vec<u32>,
}

/// All machines of the MAME at this path. This takes some seconds.
pub fn scan_games(mame: &str, categories: Option<&Categories>) -> Result<Vec<Game>> {
    // In a file, as nobody would empty a second pipe meanwhile.
    let mut messages = tempfile::tempfile()?;
    let mut process = crate::utils::process::command(mame)
        .arg("-listxml")
        .stdout(Stdio::piped())
        .stderr(messages.try_clone()?)
        .spawn()
        .with_context(|| format!("{mame} cannot be started"))?;
    let output = process.stdout.take().context("MAME has no output")?;
    // If it cannot be read, the pipe is closed here, which stops MAME.
    let machines = read_machines(BufReader::with_capacity(1 << 16, output));
    let status = process.wait()?;
    // What MAME says of its failure explains more than a list that ends early.
    if !status.success() && (status.code().is_some() || machines.is_ok()) {
        let mut words = Vec::new();
        messages.rewind()?;
        messages.read_to_end(&mut words)?;
        let words = String::from_utf8_lossy(&words);
        bail!(
            "MAME could not list its machines ({status}): {}",
            words.trim()
        );
    }
    Ok(games_of(&machines?, categories))
}

/// A screen of a machine.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Screen {
    /// Its picture fills a tube of 4:3, whatever its pixels are.
    pub is_tube: bool,
    /// It stands on its side.
    pub is_turned: bool,
    /// Width and height in pixels, before it is turned. A vector screen has none.
    pub size: Option<(u32, u32)>,
}

/// The screens of one machine.
pub(super) fn screens_of(mame: &str, game: &str) -> Result<Vec<Screen>> {
    let output = crate::utils::process::command(mame)
        .args(["-listxml", game])
        .stdin(Stdio::null())
        .output()
        .with_context(|| format!("{mame} cannot be started"))?;
    ensure!(output.status.success(), "MAME does not know {game}");
    read_screens(output.stdout.as_slice(), game)
}

/// The list also has the devices of the machine, which are machines too.
fn read_screens(output: impl BufRead, game: &str) -> Result<Vec<Screen>> {
    let mut screens = Vec::new();
    let mut reader = Reader::from_reader(output);
    let mut is_it = false;
    let mut buffer = Vec::new();
    loop {
        buffer.clear();
        match reader.read_event_into(&mut buffer)? {
            Event::Start(tag) if tag.name().as_ref() == b"machine" => {
                is_it = false;
                each_attribute(&tag, |name, value| {
                    is_it |= name == b"name" && value == game;
                })?;
            }
            Event::Start(tag) | Event::Empty(tag) if is_it && tag.name().as_ref() == b"display" => {
                let (mut width, mut height) = (None, None);
                let (mut is_tube, mut is_turned) = (false, false);
                each_attribute(&tag, |name, value| match name {
                    b"type" => is_tube = matches!(value, "raster" | "vector"),
                    b"rotate" => is_turned = matches!(value, "90" | "270"),
                    b"width" => width = value.parse().ok(),
                    b"height" => height = value.parse().ok(),
                    _ => {}
                })?;
                screens.push(Screen {
                    is_tube,
                    is_turned,
                    size: width.zip(height),
                });
            }
            Event::Eof => break,
            _ => {}
        }
    }
    Ok(screens)
}

fn read_machines(output: impl BufRead) -> Result<Vec<Machine>> {
    let mut machines = Vec::new();
    let mut reader = Reader::from_reader(output);
    // `<rom …/>` is then the same as `<rom …></rom>`.
    reader.config_mut().expand_empty_elements = true;
    let mut machine: Option<Machine> = None;
    let mut open = 0_usize;
    let mut text = String::new();
    let mut buffer = Vec::new();
    loop {
        buffer.clear();
        match reader.read_event_into(&mut buffer)? {
            Event::Start(tag) => {
                open += 1;
                text.clear();
                if tag.name().as_ref() == b"machine" {
                    machine = Some(Machine::from_tag(&tag)?);
                } else if let Some(machine) = &mut machine {
                    machine.add_tag(&tag)?;
                }
            }
            Event::Text(part) => text.push_str(&String::from_utf8_lossy(&part)),
            Event::CData(part) => text.push_str(&String::from_utf8_lossy(&part)),
            Event::GeneralRef(name) => {
                let reference = format!("&{};", String::from_utf8_lossy(&name));
                text.push_str(&quick_xml::escape::unescape(&reference)?);
            }
            Event::End(tag) => {
                open -= 1;
                if tag.name().as_ref() == b"machine" {
                    // Without a name it cannot be started.
                    machines.extend(machine.take().filter(|machine| !machine.name.is_empty()));
                } else if let Some(machine) = &mut machine {
                    let field = match tag.name().as_ref() {
                        b"description" => &mut machine.description,
                        b"year" => &mut machine.year,
                        b"manufacturer" => &mut machine.maker,
                        b"category" => &mut machine.genre,
                        _ => continue,
                    };
                    text.trim().clone_into(field);
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    ensure!(open == 0, "the list of MAME ends too early");
    Ok(machines)
}

/// Call `take` with the name and value of each attribute.
fn each_attribute(tag: &BytesStart<'_>, mut take: impl FnMut(&[u8], &str)) -> Result<()> {
    for attribute in tag.attributes().with_checks(false) {
        let attribute = attribute?;
        let decoder = tag.decoder();
        let value = attribute.decoded_and_normalized_value(XmlVersion::Implicit1_0, decoder)?;
        take(attribute.key.as_ref(), &value);
    }
    Ok(())
}

/// What is said of a ROM or disk.
#[derive(Default)]
struct File {
    name: String,
    crc: Option<u32>,
    is_shared: bool,
    /// The machine works without it, or nobody has it.
    is_needless: bool,
}

impl File {
    fn from_tag(tag: &BytesStart<'_>) -> Result<Self> {
        let mut file = Self::default();
        each_attribute(tag, |key, value| match key {
            b"name" => value.clone_into(&mut file.name),
            b"crc" => file.crc = u32::from_str_radix(value, 16).ok(),
            b"merge" => file.is_shared = true,
            b"optional" => file.is_needless |= value == "yes",
            b"status" => file.is_needless |= value == "nodump",
            _ => {}
        })?;
        Ok(file)
    }
}

impl Machine {
    fn from_tag(tag: &BytesStart<'_>) -> Result<Self> {
        let mut machine = Self::default();
        each_attribute(tag, |key, value| match key {
            b"name" => value.clone_into(&mut machine.name),
            b"cloneof" => value.clone_into(&mut machine.clone_of),
            b"romof" => value.clone_into(&mut machine.rom_of),
            b"sourcefile" => value.clone_into(&mut machine.source_file),
            b"isdevice" => machine.is_device = value == "yes",
            b"isbios" => machine.is_bios = value == "yes",
            _ => {}
        })?;
        Ok(machine)
    }

    fn add_tag(&mut self, tag: &BytesStart<'_>) -> Result<()> {
        match tag.name().as_ref() {
            b"driver" => each_attribute(tag, |key, value| match key {
                b"name" => value.clone_into(&mut self.driver),
                b"status" => value.clone_into(&mut self.driver_status),
                _ => {}
            })?,
            b"input" => each_attribute(tag, |key, value| {
                if key == b"players" {
                    self.players = value.parse().unwrap_or(0);
                }
            })?,
            b"device_ref" => {
                let mut device = String::new();
                each_attribute(tag, |key, value| {
                    if key == b"name" {
                        value.clone_into(&mut device);
                    }
                })?;
                self.devices.push(device);
            }
            b"rom" => {
                let rom = File::from_tag(tag)?;
                if !rom.is_needless {
                    self.names_files = true;
                    self.has_own_roms |= !rom.is_shared;
                    let roms = if rom.is_shared {
                        &mut self.shared_roms
                    } else {
                        &mut self.own_roms
                    };
                    roms.extend(rom.crc);
                }
            }
            b"disk" => {
                let disk = File::from_tag(tag)?;
                if !disk.is_needless {
                    self.names_files = true;
                    let known = self.disk.get_or_insert_default();
                    if known.is_empty() {
                        *known = disk.name;
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// The sets that have files of this machine.
    fn relies_on(&self) -> impl Iterator<Item = &str> {
        let rom_of = Some(self.rom_of.as_str()).filter(|set| !set.is_empty());
        rom_of
            .into_iter()
            .chain(self.devices.iter().map(String::as_str))
    }
}

fn games_of(machines: &[Machine], categories: Option<&Categories>) -> Vec<Game> {
    let sets: HashMap<&str, &Machine> = machines
        .iter()
        .map(|machine| (machine.name.as_str(), machine))
        .collect();
    let with_files = sets_with_files(machines, &sets);
    let game = |machine: &Machine| {
        let name = machine.name.as_str();
        let parent = given(&machine.clone_of);
        let genre = categories
            .and_then(|categories| categories.genre_of(name, parent))
            .or(given(&machine.genre))
            .or_else(|| genre_in_title(&machine.description))
            .unwrap_or(UNCATEGORISED);
        let source = given(&machine.source_file).unwrap_or("unknown");
        let source = source.trim_end_matches(".cpp").trim_end_matches(".c");
        Game {
            name: name.to_owned(),
            description: given(&machine.description).unwrap_or(name).to_owned(),
            manufacturer: given(&machine.maker).unwrap_or("Unknown").to_owned(),
            year: given(&machine.year).unwrap_or("????").to_owned(),
            category: genre.to_owned(),
            driver: given(&machine.driver).unwrap_or(source).to_owned(),
            driver_status: given(&machine.driver_status)
                .unwrap_or("unknown")
                .to_owned(),
            players: machine.players,
            parent: parent.map(str::to_owned),
            is_clone: parent.is_some(),
            is_device: machine.is_device,
            is_bios: machine.is_bios,
            requires_roms: with_files.contains(name),
            has_own_roms: machine.has_own_roms,
            requires_chd: machine.disk.is_some(),
            chd_name: machine.disk.clone().filter(|name| !name.is_empty()),
            rom_providers: providers_of(machine, &sets),
            ..Game::default()
        }
    };
    machines.iter().map(game).collect()
}

fn given(text: &str) -> Option<&str> {
    Some(text).filter(|text| !text.is_empty())
}

/// The sets that need files, their own or those of a set they rely on.
fn sets_with_files<'a>(
    machines: &'a [Machine],
    sets: &HashMap<&str, &'a Machine>,
) -> HashSet<&'a str> {
    let mut users: HashMap<&str, Vec<&str>> = HashMap::new();
    let mut found = Vec::new();
    for machine in machines {
        // Of a set that MAME does not describe, the worst is assumed.
        let relies_on_unknown = machine.relies_on().any(|set| !sets.contains_key(set));
        if machine.names_files || relies_on_unknown {
            found.push(machine.name.as_str());
        }
        for set in machine.relies_on() {
            users.entry(set).or_default().push(&machine.name);
        }
    }
    let mut with_files = HashSet::new();
    while let Some(set) = found.pop() {
        if with_files.insert(set) {
            found.extend(users.get(set).into_iter().flatten());
        }
    }
    with_files
}

/// The other sets with ROMs of this machine and of the devices in it.
fn providers_of(machine: &Machine, sets: &HashMap<&str, &Machine>) -> Vec<RomProvider> {
    let mut providers: Vec<RomProvider> = Vec::new();
    let mut add = |set: &str, crcs: &[u32]| {
        if set == machine.name {
            return;
        }
        let known = providers.iter().position(|provider| provider.set == set);
        let known = known.unwrap_or_else(|| {
            let (set, crcs) = (set.to_owned(), Vec::new());
            providers.push(RomProvider { set, crcs });
            providers.len() - 1
        });
        let known = &mut providers[known].crcs;
        for crc in crcs {
            if !known.contains(crc) {
                known.push(*crc);
            }
        }
    };
    // A ROM can be further up than in the next set: a clone names its parent,
    // and that has it from the BIOS.
    let holder = |user: &Machine, crc: &u32| -> Option<String> {
        let above = |set: &&Machine| sets.get(set.rom_of.as_str()).copied();
        let next = above(&user);
        std::iter::successors(next, above)
            .take(LONGEST_LINE)
            .find(|set| set.own_roms.contains(crc))
            .map(|set| set.name.clone())
            .or_else(|| given(&user.rom_of).map(str::to_owned))
    };
    let add_shared = |user: &Machine, add: &mut dyn FnMut(&str, &[u32])| {
        for crc in &user.shared_roms {
            if let Some(set) = holder(user, crc) {
                add(&set, &[*crc]);
            }
        }
    };
    add_shared(machine, &mut add);
    for name in machine.devices.iter().filter(|name| !name.is_empty()) {
        match sets.get(name.as_str()) {
            Some(device) => {
                if device.has_own_roms {
                    add(name, &device.own_roms);
                }
                add_shared(device, &mut add);
            }
            None => add(name, &[]),
        }
    }
    providers
}

/// A guess for when neither MAME nor a category file knows the genre.
fn genre_in_title(title: &str) -> Option<&'static str> {
    const HINTS: [(&str, &[&str]); 7] = [
        ("Casino", &["poker", "slot"]),
        ("Mahjong", &["mahjong"]),
        ("Quiz", &["quiz"]),
        ("Puzzle", &["puzzle"]),
        ("Fighter", &["fighter", "boxing"]),
        ("Shooter", &["shoot", "gun"]),
        ("Driving", &["drive", "racing"]),
    ];
    let title = title.to_lowercase();
    let hinted = |(_, words): &&(&str, &[&str])| words.iter().any(|word| title.contains(word));
    HINTS.iter().find(hinted).map(|(genre, _)| *genre)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scan(machines: &str) -> HashMap<String, Game> {
        let list = format!("<?xml version=\"1.0\"?><mame build=\"0.289\">{machines}</mame>");
        // Small pieces, as a pipe gives them.
        let output = BufReader::with_capacity(3, list.as_bytes());
        let games = games_of(&read_machines(output).unwrap(), None);
        games
            .into_iter()
            .map(|game| (game.name.clone(), game))
            .collect()
    }

    /// The names of the games for which `is` holds, in order.
    fn names(games: &HashMap<String, Game>, is: impl Fn(&Game) -> bool) -> String {
        let chosen = games.values().filter(|game| is(game));
        let mut names: Vec<_> = chosen.map(|game| game.name.as_str()).collect();
        names.sort_unstable();
        names.join(" ")
    }

    #[test]
    fn the_screens_of_the_machine_itself_are_read() {
        let list = r#"<mame><machine name="tempest">
            <display tag="screen" type="vector" rotate="270" refresh="60"/>
            <display tag="a" type="raster" rotate="0" width="416" height="224"/>
            <display tag="b" type="svg" rotate="0" width="384" height="160"/>
            </machine><machine name="other">
            <display tag="screen" type="raster" rotate="0" width="1" height="1"/>
            </machine></mame>"#;
        let screen = |is_tube, is_turned, size| Screen {
            is_tube,
            is_turned,
            size,
        };
        assert_eq!(
            read_screens(list.as_bytes(), "tempest").unwrap(),
            [
                screen(true, true, None),
                screen(true, false, Some((416, 224))),
                screen(false, false, Some((384, 160))),
            ]
        );
        assert!(
            read_screens(&b"<mame></mame>"[..], "tempest")
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn everything_said_of_a_machine_is_kept() {
        let games = scan(
            r#"<machine name="sf2ce" cloneof="sf2" sourcefile="capcom/cps1.cpp">
                <description>Street Fighter II&apos;: Champion &amp;amp; <![CDATA[<Extra> &amp;]]> &#x41;
                </description>
                <year>1992</year>
                <manufacturer>Capcom</manufacturer>
                <driver status="good"/>
                <input players="2" coins="2"><control type="joy" player="1"/></input>
                <disk name="cd" sha1="00"/>
            </machine>
            <machine name="other" sourcefile="a.c" isdevice="yes" isbios="no">
                <category>Maze</category><driver name="own" status=""/>
            </machine>"#,
        );
        let game = &games["sf2ce"];
        assert_eq!(
            game.description,
            "Street Fighter II': Champion &amp; <Extra> &amp; A"
        );
        assert_eq!(
            (game.year.as_str(), game.manufacturer.as_str()),
            ("1992", "Capcom")
        );
        assert_eq!(
            (game.driver.as_str(), game.driver_status.as_str()),
            ("capcom/cps1", "good")
        );
        assert_eq!((game.parent.as_deref(), game.is_clone), (Some("sf2"), true));
        assert_eq!((game.players, games["other"].players), (2, 0));
        assert_eq!(
            (game.chd_name.as_deref(), game.requires_chd),
            (Some("cd"), true)
        );
        assert_eq!(game.category, "Fighter");
        let other = &games["other"];
        assert!(other.is_device && !other.is_bios && !other.is_clone);
        assert_eq!(
            (other.driver.as_str(), other.driver_status.as_str()),
            ("own", "unknown")
        );
        assert_eq!(other.category, "Maze");
    }

    #[test]
    fn what_is_not_said_has_a_stand_in() {
        let games = scan(
            r#"<machine name="bare" cloneof="" romof="" sourcefile=""><description></description>
            <year/><manufacturer></manufacturer></machine><machine name=""/><machine/>"#,
        );
        assert_eq!(games.len(), 1);
        let game = &games["bare"];
        assert_eq!(game.description, "bare");
        assert_eq!(
            (game.year.as_str(), game.manufacturer.as_str()),
            ("????", "Unknown")
        );
        assert_eq!(
            (game.driver.as_str(), game.driver_status.as_str()),
            ("unknown", "unknown")
        );
        assert_eq!(
            (game.category.as_str(), &game.parent),
            (UNCATEGORISED, &None)
        );
        assert!(!game.requires_roms && !game.is_clone && !game.requires_chd);
    }

    #[test]
    fn files_that_nobody_has_or_needs_are_not_required() {
        let games = scan(
            r#"<machine name="a"/>
            <machine name="b"><rom name="x" optional="yes"/><disk name="x" optional="yes"/></machine>
            <machine name="c"><rom name="x" status="nodump"/><disk name="x" status="nodump"/></machine>
            <machine name="d"><device type="harddisk" mandatory="1"/></machine>
            <machine name="m"><rom name="x" optional="no"/></machine>
            <machine name="n"><rom name="x" status="baddump"/></machine>
            <machine name="o"><disk name="x" optional="yes"/><disk status="good"/><disk name="y"/></machine>
            <machine name="p"><disk/></machine>"#,
        );
        assert_eq!(names(&games, |_| true), "a b c d m n o p");
        assert_eq!(names(&games, |game| game.requires_roms), "m n o p");
        assert_eq!(names(&games, |game| game.requires_chd), "o p");
        assert_eq!(games["o"].chd_name.as_deref(), Some("y"));
        assert_eq!(games["p"].chd_name, None);
    }

    #[test]
    fn a_machine_needs_the_files_of_what_it_is_made_of() {
        let games = scan(
            r#"<machine name="by_bios" romof="bios"/>
            <machine name="by_board"><device_ref name="board"/></machine>
            <machine name="board"><device_ref name="chip"/></machine>
            <machine name="chip"><rom name="x"/></machine>
            <machine name="bios"><rom name="x"/></machine>
            <machine name="ring1"><device_ref name="ring2"/></machine>
            <machine name="ring2"><device_ref name="ring1"/><disk name="x"/></machine>
            <machine name="unknown_bios" romof="absent"/>
            <machine name="unknown_chip"><device_ref name="absent"/></machine>
            <machine name="unnamed_chip"><device_ref/></machine>
            <machine name="z_clone" cloneof="bios"/>
            <machine name="z_empty"><device_ref name="z_plain"/></machine>
            <machine name="z_plain" romof="z_plain"/>
            <machine name="z_ring1"><device_ref name="z_ring2"/></machine>
            <machine name="z_ring2"><device_ref name="z_ring1"/></machine>"#,
        );
        assert_eq!(
            names(&games, |game| !game.requires_roms),
            "z_clone z_empty z_plain z_ring1 z_ring2"
        );
    }

    #[test]
    fn shared_roms_are_looked_for_in_the_set_that_has_them() {
        let games = scan(
            r#"<machine name="bios"><rom name="b" crc="b1"/></machine>
            <machine name="parent" romof="bios">
                <rom name="b" merge="b" crc="b1"/><rom name="a" crc="a1"/>
            </machine>
            <machine name="clone" romof="parent">
                <rom name="b" merge="b" crc="b1"/><rom name="a" merge="a" crc="a1"/>
                <rom name="lost" merge="lost" crc="ff"/><rom name="n" status="nodump"/>
                <device_ref name="chip"/><device_ref name="chip"/>
                <device_ref name="plain"/><device_ref name="absent"/>
            </machine>
            <machine name="chip"><rom name="c" crc="c1"/><rom name="d" crc="c1"/></machine>
            <machine name="plain"/>"#,
        );
        let providers = |name: &str| -> Vec<(String, Vec<u32>)> {
            let providers = games[name].rom_providers.iter();
            providers
                .map(|one| (one.set.clone(), one.crcs.clone()))
                .collect()
        };
        let expected = |list: &[(&str, &[u32])]| -> Vec<(String, Vec<u32>)> {
            list.iter()
                .map(|(set, crcs)| ((*set).to_owned(), crcs.to_vec()))
                .collect()
        };
        assert_eq!(providers("bios"), []);
        assert_eq!(providers("parent"), expected(&[("bios", &[0xb1])]));
        let all: [(&str, &[u32]); 4] = [
            ("bios", &[0xb1]),
            ("parent", &[0xa1, 0xff]),
            ("chip", &[0xc1]),
            ("absent", &[]),
        ];
        assert_eq!(providers("clone"), expected(&all));
        assert_eq!(names(&games, |game| game.has_own_roms), "bios chip parent");
    }

    #[test]
    fn a_list_that_ends_early_is_an_error() {
        for list in [
            "<mame><machine name=\"a\">",
            "<mame><machine name=\"a\"/>",
            "<mame><mach",
        ] {
            assert!(read_machines(list.as_bytes()).is_err(), "{list}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_mame_that_fails_is_quoted() {
        let folder = tempfile::tempdir().unwrap();
        let mame = folder.path().join("mame");
        let path = mame.to_str().unwrap();
        assert!(
            scan_games(path, None)
                .unwrap_err()
                .to_string()
                .contains("cannot be started")
        );
        for (script, expected) in [
            ("echo '<mame><machine name=\"a\"/></mame>'", None),
            (
                "echo '<mame><machine'; echo broken >&2; exit 2",
                Some("broken"),
            ),
            ("echo '<mame><machine name=\"a\">'", Some("")),
        ] {
            crate::testing::write_executable_script(&mame, &format!("#!/bin/sh\n{script}\n"));
            match (scan_games(path, None), expected) {
                (Ok(games), None) => assert_eq!(games[0].name, "a"),
                (Err(error), Some(words)) => assert!(error.to_string().contains(words), "{error}"),
                (other, _) => panic!("{script}: {:?}", other.map(|games| games.len())),
            }
        }
    }

    #[test]
    #[ignore = "set OXMAMEUI_TEST_MAME to an installed MAME executable"]
    fn native_mame_machines_need_what_is_known_of_them() {
        let mame = std::env::var("OXMAMEUI_TEST_MAME").expect("set OXMAMEUI_TEST_MAME");
        let games = scan_games(&mame, None).unwrap();
        let find = |name: &str| games.iter().find(|game| game.name == name).unwrap();
        assert!(games.len() > 30_000, "{}", games.len());
        for name in ["pacman", "area51", "alto2", "fds", "h19", "h8"] {
            assert!(find(name).requires_roms, "{name}");
        }
        for name in ["pong", "a2600"] {
            assert!(!find(name).requires_roms, "{name}");
        }
        // Its disk was never read out, so it cannot be missing.
        let begas = find("begas");
        assert!(!begas.requires_chd && begas.chd_name.is_none());
    }
}
