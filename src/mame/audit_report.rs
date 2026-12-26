//! Writes the result of a check of game files to a file.

use super::audit::{Audit, Tally};
use crate::models::VerificationStatus;
use std::borrow::Cow;
use std::fmt::Write;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReportFormat {
    Text,
    Csv,
    Html,
}

impl ReportFormat {
    pub const ALL: [Self; 3] = [Self::Text, Self::Csv, Self::Html];

    pub fn extension(self) -> &'static str {
        match self {
            Self::Text => "txt",
            Self::Csv => "csv",
            Self::Html => "html",
        }
    }

    pub fn write(self, audits: &[Audit], tally: &Tally) -> String {
        let mut report = String::new();
        match self {
            Self::Text => text(&mut report, audits, tally),
            Self::Csv => csv(&mut report, audits),
            Self::Html => html(&mut report, audits, tally),
        }
        .expect("writing to a string cannot fail");
        report
    }
}

pub fn verdict_name(verdict: VerificationStatus) -> &'static str {
    match verdict {
        VerificationStatus::Verified => "Good",
        VerificationStatus::Warning => "Warning",
        VerificationStatus::Failed => "Problem",
        VerificationStatus::NotFound => "Not found",
        VerificationStatus::NotVerified => "Not checked",
    }
}

/// The lists of files of an audit, with their headings.
fn file_lists(audit: &Audit) -> [(&'static str, &[String]); 5] {
    [
        ("Missing files", &audit.missing),
        ("Wrong files", &audit.wrong),
        ("Unneeded files", &audit.extra),
        ("Missing disks", &audit.missing_disks),
        ("No answer", audit.failure.as_slice()),
    ]
}

fn totals(tally: &Tally) -> [(&'static str, usize); 7] {
    [
        ("Games checked", tally.checked),
        ("Good", tally.good),
        ("With warnings", tally.warnings),
        ("With problems", tally.bad),
        ("Missing files", tally.missing_files),
        ("Wrong files", tally.wrong_files),
        ("Missing disks", tally.missing_disks),
    ]
}

fn text(out: &mut String, audits: &[Audit], tally: &Tally) -> std::fmt::Result {
    writeln!(out, "OxMameUI: check of the game files\n")?;
    for (name, count) in totals(tally) {
        writeln!(out, "{name:<14} {count:>6}")?;
    }
    for audit in audits {
        let verdict = verdict_name(audit.verdict);
        writeln!(out, "\n{verdict}: {} ({})", audit.title, audit.set)?;
        for (name, files) in file_lists(audit) {
            if !files.is_empty() {
                writeln!(out, "    {name}: {}", files.join(", "))?;
            }
        }
    }
    Ok(())
}

fn csv(out: &mut String, audits: &[Audit]) -> std::fmt::Result {
    let quoted = |text: &str| format!("\"{}\"", text.replace('"', "\"\""));
    let mut line = |fields: Vec<Cow<str>>| {
        let fields: Vec<_> = fields.iter().map(|field| quoted(field)).collect();
        write!(out, "{}\r\n", fields.join(","))
    };
    let columns =
        "Set|Title|Result|Missing files|Wrong files|Unneeded files|Missing disks|No answer";
    line(columns.split('|').map(Cow::from).collect())?;
    for audit in audits {
        let mut fields: Vec<Cow<str>> = vec![
            audit.set.as_str().into(),
            audit.title.as_str().into(),
            verdict_name(audit.verdict).into(),
        ];
        fields.extend(file_lists(audit).map(|(_, files)| files.join("; ").into()));
        line(fields)?;
    }
    Ok(())
}

const STYLE: &str = "\
body{font:15px/1.5 system-ui,sans-serif;max-width:60rem;margin:2rem auto;padding:0 1rem}\
table{border-collapse:collapse;width:100%}\
td,th{border-bottom:1px solid #8885;padding:.4rem .6rem;text-align:left;vertical-align:top}\
dl{display:grid;grid-template-columns:max-content auto;gap:.1rem 1rem}dd{margin:0}\
:root{color-scheme:light dark}";

fn html(out: &mut String, audits: &[Audit], tally: &Tally) -> std::fmt::Result {
    let title = "OxMameUI: check of the game files";
    write!(
        out,
        "<!doctype html>\n<html lang=\"en\"><meta charset=\"utf-8\"><title>{title}</title>\
         <style>{STYLE}</style>\n<h1>{title}</h1>\n<dl>"
    )?;
    for (name, count) in totals(tally) {
        write!(out, "<dt>{name}<dd>{count}")?;
    }
    out.push_str("</dl>\n<table><tr><th>Game<th>Set<th>Result<th>Files\n");
    for audit in audits {
        let [title, set] = [&audit.title, &audit.set].map(|text| escape(text));
        let verdict = verdict_name(audit.verdict);
        write!(out, "<tr><td>{title}<td>{set}<td>{verdict}<td>")?;
        for (name, files) in file_lists(audit) {
            if !files.is_empty() {
                write!(out, "<div>{name}: {}</div>", escape(&files.join(", ")))?;
            }
        }
        out.push('\n');
    }
    out.push_str("</table></html>\n");
    Ok(())
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_format_has_all_files_and_keeps_odd_names_harmless() {
        let audit = Audit {
            set: "pac\"man".to_owned(),
            title: "<Pac & Man>".to_owned(),
            verdict: VerificationStatus::Failed,
            missing: vec!["a<1>.bin".to_owned(), "b,c.bin".to_owned()],
            wrong: vec!["wrong.bin".to_owned()],
            extra: vec!["extra.bin".to_owned()],
            missing_disks: vec!["disk".to_owned()],
            failure: None,
        };
        let tally = Tally {
            checked: 1,
            bad: 1,
            ..Tally::default()
        };
        let [text, csv, html] =
            ReportFormat::ALL.map(|format| format.write(std::slice::from_ref(&audit), &tally));
        assert!(text.contains("Problem: <Pac & Man> (pac\"man)\n    Missing files: a<1>.bin, b,c"));
        assert_eq!(
            csv.lines().nth(1).unwrap(),
            "\"pac\"\"man\",\"<Pac & Man>\",\"Problem\",\"a<1>.bin; b,c.bin\",\
             \"wrong.bin\",\"extra.bin\",\"disk\",\"\""
        );
        assert!(html.contains("<td>&lt;Pac &amp; Man&gt;<td>pac&quot;man<td>Problem"));
        assert!(html.contains("a&lt;1&gt;.bin") && !html.contains("<Pac"));
        for report in [text, csv, html] {
            for name in ["wrong.bin", "extra.bin", "disk"] {
                assert!(report.contains(name), "{name} in {report}");
            }
        }
    }
}
