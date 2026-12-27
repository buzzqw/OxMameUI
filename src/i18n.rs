//! Language support for the interface and its messages.
//!
//! Every language is described by one YAML file in `assets/locales` (embedded
//! in the program) or in a `locales` folder found at run time. The English
//! messages themselves are the keys: a translation file maps each English
//! text to its translation. Adding a language therefore only means adding a
//! YAML file, with no code change and no rebuild of the interface.
//!
//! The YAML subset supported here is deliberately small and line based:
//!
//! ```yaml
//! language: it
//! name: Italiano
//! strings:
//!   "Home": "Home"
//!   "Settings": "Impostazioni"
//! ```

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{OnceLock, RwLock};

/// Translates a fixed English text.
#[macro_export]
macro_rules! tr {
    ($key:literal) => {
        $crate::i18n::t($key)
    };
}

/// Translates a template with `{}` placeholders and fills them in order.
#[macro_export]
macro_rules! trf {
    ($key:literal) => {
        $crate::i18n::t($key)
    };
    ($key:literal, $($argument:expr),+ $(,)?) => {{
        let arguments = [
            $(::std::string::ToString::to_string(&($argument))),+
        ];
        $crate::i18n::format_parts($key, &arguments)
    }};
}

const EMBEDDED: &[(&str, &str)] = &[
    ("en", include_str!("../assets/locales/en.yaml")),
    ("de", include_str!("../assets/locales/de.yaml")),
    ("es", include_str!("../assets/locales/es.yaml")),
    ("it", include_str!("../assets/locales/it.yaml")),
    ("zh", include_str!("../assets/locales/zh.yaml")),
];

#[derive(Clone, Debug)]
struct Catalog {
    code: String,
    name: String,
    strings: HashMap<String, &'static str>,
}

struct Registry {
    current: String,
    languages: Vec<(String, String)>,
    catalogs: HashMap<String, Catalog>,
}

impl Registry {
    fn load() -> Self {
        let mut catalogs: HashMap<String, Catalog> = HashMap::new();

        // Embedded languages first, so that a file on disk can refine any of
        // them without changing the program.
        for (code, text) in EMBEDDED {
            match parse_catalog(text, code) {
                Ok(catalog) => {
                    catalogs.insert(catalog.code.clone(), catalog);
                }
                Err(error) => eprintln!("Locale {code}.yaml is invalid: {error}"),
            }
        }

        for folder in locale_folders() {
            load_folder(&folder, &mut catalogs);
        }

        if !catalogs.contains_key("en") {
            catalogs.insert(
                "en".to_owned(),
                Catalog {
                    code: "en".to_owned(),
                    name: "English".to_owned(),
                    strings: HashMap::new(),
                },
            );
        }

        let mut languages: Vec<(String, String)> = catalogs
            .values()
            .map(|catalog| (catalog.code.clone(), catalog.name.clone()))
            .collect();
        languages.sort_by(|a, b| {
            let rank = |code: &str| match code {
                "en" => 0,
                "it" => 1,
                "de" => 2,
                "es" => 3,
                "zh" => 4,
                _ => 5,
            };
            rank(&a.0)
                .cmp(&rank(&b.0))
                .then_with(|| a.1.to_lowercase().cmp(&b.1.to_lowercase()))
        });

        Self {
            current: "en".to_owned(),
            languages,
            catalogs,
        }
    }
}

fn registry() -> &'static RwLock<Registry> {
    static REGISTRY: OnceLock<RwLock<Registry>> = OnceLock::new();
    REGISTRY.get_or_init(|| RwLock::new(Registry::load()))
}

/// The folders searched, in order, for extra or overriding locale files.
pub fn locale_folders() -> Vec<PathBuf> {
    let mut folders = Vec::new();
    // Later folders override earlier ones: a file the user put in their config
    // folder wins over one shipped beside the program or in the checkout.
    if let Ok(working) = std::env::current_dir() {
        folders.push(working.join("assets").join("locales"));
        folders.push(working.join("locales"));
    }
    if let Ok(program) = std::env::current_exe()
        && let Some(folder) = program.parent()
    {
        folders.push(folder.join("locales"));
    }
    if let Some(root) = dirs::data_dir() {
        folders.push(root.join("oxmameui").join("locales"));
    }
    if let Some(root) = dirs::config_dir() {
        folders.push(root.join("oxmameui").join("locales"));
    }
    if let Some(folder) = std::env::var_os("OXMAMEUI_LOCALE_DIR") {
        folders.push(PathBuf::from(folder));
    }
    folders
}

fn load_folder(folder: &Path, catalogs: &mut HashMap<String, Catalog>) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .and_then(|extension| extension.to_str())
                .is_some_and(|extension| {
                    extension.eq_ignore_ascii_case("yaml") || extension.eq_ignore_ascii_case("yml")
                })
        })
        .collect();
    files.sort();
    for file in files {
        let stem = file
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or_default();
        let Ok(text) = std::fs::read_to_string(&file) else {
            continue;
        };
        match parse_catalog(&text, stem) {
            Ok(catalog) => {
                catalogs.insert(catalog.code.clone(), catalog);
            }
            Err(error) => eprintln!("Locale {} is invalid: {error}", file.display()),
        }
    }
}

fn parse_catalog(source: &str, fallback_code: &str) -> Result<Catalog, String> {
    let source = source.strip_prefix('\u{feff}').unwrap_or(source);
    let mut code = fallback_code.to_owned();
    let mut name = fallback_code.to_owned();
    let mut strings: HashMap<String, String> = HashMap::new();
    let mut in_strings = false;
    let mut strings_indent = 0usize;

    for (line_number, raw) in source.lines().enumerate() {
        let line_number = line_number + 1;
        let without_comment = strip_comment(raw);
        if without_comment.trim().is_empty() {
            continue;
        }
        let indent = without_comment
            .chars()
            .take_while(|character| *character == ' ' || *character == '\t')
            .map(|character| if character == '\t' { 2 } else { 1 })
            .sum::<usize>();
        let content = without_comment.trim();
        if indent == 0 {
            in_strings = false;
            let (key, value) = split_mapping(content, line_number)?;
            match key.as_str() {
                "language" | "code" => {
                    let value = parse_scalar(&value, line_number)?;
                    if !value.trim().is_empty() {
                        code = value.trim().to_lowercase();
                    }
                }
                "name" => {
                    let value = parse_scalar(&value, line_number)?;
                    if !value.trim().is_empty() {
                        name = value;
                    }
                }
                "strings" => {
                    if !value.trim().is_empty() {
                        return Err(format!(
                            "line {line_number}: 'strings' must be followed by indented entries"
                        ));
                    }
                    in_strings = true;
                }
                _ => {
                    // Be forgiving: a flat file with only translations works too.
                    strings.insert(key, parse_scalar(&value, line_number)?);
                }
            }
        } else if in_strings {
            if strings_indent == 0 {
                strings_indent = indent;
            }
            if indent < strings_indent {
                return Err(format!("line {line_number}: unexpected indentation"));
            }
            let (key, value) = split_mapping(content, line_number)?;
            strings.insert(key, parse_scalar(&value, line_number)?);
        }
    }

    if name.trim().is_empty() {
        name = code.clone();
    }
    let strings = strings
        .into_iter()
        .map(|(key, value)| {
            let leaked: &'static str = Box::leak(value.into_boxed_str());
            (key, leaked)
        })
        .collect();
    Ok(Catalog {
        code,
        name,
        strings,
    })
}

fn strip_comment(line: &str) -> &str {
    let mut quoted: Option<char> = None;
    let mut escaped = false;
    for (index, character) in line.char_indices() {
        if let Some(quote) = quoted {
            if quote == '"' && escaped {
                escaped = false;
                continue;
            }
            if quote == '"' && character == '\\' {
                escaped = true;
            } else if character == quote {
                quoted = None;
            }
            continue;
        }
        match character {
            '"' | '\'' => quoted = Some(character),
            '#' if index == 0
                || line[..index]
                    .chars()
                    .last()
                    .is_some_and(char::is_whitespace) =>
            {
                return &line[..index];
            }
            _ => {}
        }
    }
    line
}

/// Splits `key: value`, respecting quoted keys and colons inside them.
fn split_mapping(line: &str, line_number: usize) -> Result<(String, String), String> {
    let bytes = line.as_bytes();
    if bytes.first() == Some(&b'"') || bytes.first() == Some(&b'\'') {
        let quote = bytes[0] as char;
        let mut escaped = false;
        let mut closing = None;
        for (index, character) in line.char_indices().skip(1) {
            if quote == '"' && escaped {
                escaped = false;
                continue;
            }
            if quote == '"' && character == '\\' {
                escaped = true;
                continue;
            }
            if character == quote {
                closing = Some(index);
                break;
            }
        }
        let Some(closing) = closing else {
            return Err(format!(
                "line {line_number}: quoted key has no closing quote"
            ));
        };
        let key_text = &line[..=closing];
        let key = parse_scalar(key_text, line_number)?;
        let rest = line[closing + 1..].trim_start();
        let Some(value) = rest.strip_prefix(':') else {
            return Err(format!("line {line_number}: expected ':' after key"));
        };
        return Ok((key, value.trim_start().to_owned()));
    }

    let mut split = None;
    for (index, character) in line.char_indices() {
        if character == ':' {
            let next = line[index + 1..].chars().next();
            if next.is_none() || next.is_some_and(char::is_whitespace) {
                split = Some(index);
                break;
            }
        }
    }
    let Some(index) = split else {
        return Err(format!("line {line_number}: expected 'key: value'"));
    };
    let key = line[..index].trim().to_owned();
    let value = line[index + 1..].trim().to_owned();
    if key.is_empty() {
        return Err(format!("line {line_number}: empty key"));
    }
    Ok((key, value))
}

fn parse_scalar(raw: &str, line_number: usize) -> Result<String, String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Ok(String::new());
    }
    if let Some(rest) = raw.strip_prefix('"') {
        let mut value = String::new();
        let mut characters = rest.chars();
        while let Some(character) = characters.next() {
            match character {
                '"' => return Ok(value),
                '\\' => {
                    let Some(escaped) = characters.next() else {
                        return Err(format!("line {line_number}: unfinished escape"));
                    };
                    match escaped {
                        'n' => value.push('\n'),
                        'r' => value.push('\r'),
                        't' => value.push('\t'),
                        '"' => value.push('"'),
                        '\\' => value.push('\\'),
                        '/' => value.push('/'),
                        '0' => value.push('\0'),
                        'u' => {
                            let digits: String = characters.by_ref().take(4).collect();
                            if digits.len() != 4 {
                                return Err(format!("line {line_number}: bad \\u escape"));
                            }
                            let code = u32::from_str_radix(&digits, 16)
                                .map_err(|_| format!("line {line_number}: bad \\u escape"))?;
                            let Some(character) = char::from_u32(code) else {
                                return Err(format!("line {line_number}: bad character code"));
                            };
                            value.push(character);
                        }
                        'U' => {
                            let digits: String = characters.by_ref().take(8).collect();
                            if digits.len() != 8 {
                                return Err(format!("line {line_number}: bad \\U escape"));
                            }
                            let code = u32::from_str_radix(&digits, 16)
                                .map_err(|_| format!("line {line_number}: bad \\U escape"))?;
                            let Some(character) = char::from_u32(code) else {
                                return Err(format!("line {line_number}: bad character code"));
                            };
                            value.push(character);
                        }
                        other => value.push(other),
                    }
                }
                other => value.push(other),
            }
        }
        return Err(format!("line {line_number}: string has no closing quote"));
    }
    if let Some(rest) = raw.strip_prefix('\'') {
        let mut value = String::new();
        let mut characters = rest.chars().peekable();
        while let Some(character) = characters.next() {
            if character == '\'' {
                if characters.peek() == Some(&'\'') {
                    characters.next();
                    value.push('\'');
                } else {
                    return Ok(value);
                }
            } else {
                value.push(character);
            }
        }
        return Err(format!("line {line_number}: string has no closing quote"));
    }
    Ok(raw.to_owned())
}

/// Changes the language in use. Falls back to English when the code is unknown.
/// Returns the code that is now in use.
pub fn set_language(code: &str) -> String {
    let mut registry = registry()
        .write()
        .unwrap_or_else(|error| error.into_inner());
    let wanted = normalize_code(code);
    if registry.catalogs.contains_key(&wanted) {
        registry.current = wanted.clone();
    } else {
        registry.current = "en".to_owned();
    }
    registry.current.clone()
}

fn normalize_code(code: &str) -> String {
    let code = code.trim().to_lowercase().replace('_', "-");
    if let Some(short) = code.split(['-', ' ']).next() {
        short.to_owned()
    } else {
        code
    }
}

/// All available languages as `(code, native name)`.
pub fn languages() -> Vec<(String, String)> {
    registry()
        .read()
        .unwrap_or_else(|error| error.into_inner())
        .languages
        .clone()
}

/// Translates an English message. Unknown messages are returned unchanged, so
/// a partial translation is always usable.
pub fn t(key: &'static str) -> &'static str {
    let registry = registry().read().unwrap_or_else(|error| error.into_inner());
    let current = registry.current.as_str();
    if let Some(text) = registry
        .catalogs
        .get(current)
        .and_then(|catalog| catalog.strings.get(key))
    {
        return text;
    }
    if current != "en"
        && let Some(text) = registry
            .catalogs
            .get("en")
            .and_then(|catalog| catalog.strings.get(key))
    {
        return text;
    }
    key
}

/// Translates a template and replaces its `{}` placeholders with `arguments`.
pub fn format_parts(key: &'static str, arguments: &[String]) -> String {
    let template = t(key);
    let placeholders = template.matches("{}").count();
    if placeholders == arguments.len() {
        let mut result = String::with_capacity(template.len());
        let mut rest = template;
        for argument in arguments {
            let Some(index) = rest.find("{}") else {
                break;
            };
            result.push_str(&rest[..index]);
            result.push_str(argument);
            rest = &rest[index + 2..];
        }
        result.push_str(rest);
        return result;
    }
    // A translation with a different number of placeholders must not lose
    // information: format the English original instead.
    let mut result = String::with_capacity(key.len());
    let mut rest = key;
    for argument in arguments {
        let Some(index) = rest.find("{}") else {
            break;
        };
        result.push_str(&rest[..index]);
        result.push_str(argument);
        rest = &rest[index + 2..];
    }
    result.push_str(rest);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_small_yaml_subset() {
        let catalog = parse_catalog(
            "language: it\nname: Italiano\nstrings:\n  \"Home\": \"Home\"\n  \"Hello\": \"Ciao # non è un commento\"\n",
            "xx",
        )
        .unwrap();
        assert_eq!(catalog.code, "it");
        assert_eq!(catalog.name, "Italiano");
        assert_eq!(
            *catalog.strings.get("Hello").unwrap(),
            "Ciao # non è un commento"
        );
    }

    #[test]
    fn every_built_in_language_has_a_name_and_translations() {
        let registry = registry().read().unwrap();
        for code in ["en", "de", "es", "it", "zh"] {
            let catalog = registry.catalogs.get(code).expect(code);
            assert!(!catalog.name.is_empty());
            if code != "en" {
                assert!(!catalog.strings.is_empty());
            }
        }
    }

    #[test]
    fn formatting_keeps_the_number_of_arguments() {
        assert_eq!(
            format_parts("{} of {} games", &["3".into(), "10".into()]),
            "3 of 10 games"
        );
    }
}
