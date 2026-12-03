//! CSV import: reads either the original spreadsheet export or this app's own
//! CSV export, and cleans the data on the way in.
//!
//! Cleanup rules (each one is reported back to the user in the preview):
//! - Bytes that are not valid UTF-8 are decoded as Windows-1252 (Excel's default
//!   on Windows), and non-breaking spaces become normal spaces.
//! - Whitespace is trimmed and repeated spaces collapsed.
//! - "Elucian" is corrected to "Ellucian".
//! - Severity "L/M/H" becomes Low/Medium/High; any casing of "no issues" becomes None.
//! - The free-text Status column is mapped onto a fixed set of stages. When the
//!   original status says more than the stage does, it is kept in the notes.
//! - Notes embedded in the package name, like "Payroll Load ( need to update
//!   script)", are moved into the notes.
//! - "1.0.1-EX-STARK-SP-SFTP" in the pipeline version is split into version
//!   "1.0.1" and pipeline name "EX-STARK-SP-SFTP".
//! - The SFTP PWD / SFTP KEY "Y" columns become one SFTP auth field.

use crate::model::{SEVERITIES, STAGES};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Field {
    Name,
    Stage,
    Severity,
    Notes,
    EllucianVersion,
    PipelineVersion,
    PipelineName,
    SharepointSubpipeline,
    SpVersion,
    SftpPwd,
    SftpKey,
    SftpAuth,
    AssignedTo,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct CleanRow {
    /// 1-based line number in the file (header is line 1).
    pub line: usize,
    pub name: String,
    pub stage: String,
    pub severity: String,
    pub notes: String,
    pub ellucian_version: String,
    pub pipeline_version: String,
    pub pipeline_name: String,
    pub sharepoint_subpipeline: String,
    pub sp_version: String,
    pub sftp_auth: String,
    /// None when the file has no "Assigned To" column.
    pub assignees: Option<Vec<String>>,
    /// Human readable list of what the cleanup changed in this row.
    pub fixes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ParsedCsv {
    pub rows: Vec<CleanRow>,
    pub warnings: Vec<String>,
    /// Which package fields the file actually contains. Updates only touch these.
    pub columns: Vec<Field>,
    pub decoded_as_windows_1252: bool,
}

fn normalize_header(h: &str) -> String {
    h.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_ascii_lowercase()
}

fn header_field(h: &str) -> Option<Field> {
    let n = normalize_header(h);
    if n.starts_with("severity") {
        return Some(Field::Severity);
    }
    Some(match n.as_str() {
        "application" | "package" | "packagename" | "name" | "integration" => Field::Name,
        "status" | "stage" => Field::Stage,
        "notes" | "note" | "issue" | "issues" => Field::Notes,
        "ellucianversion" | "elucianversion" => Field::EllucianVersion,
        "shupipelineversion" | "pipelineversion" => Field::PipelineVersion,
        "pipelinename" | "pipeline" => Field::PipelineName,
        "sharepointsubpipeline" | "subpipeline" | "sharepointsubpipelinename" => {
            Field::SharepointSubpipeline
        }
        "spversion" | "sharepointversion" => Field::SpVersion,
        "sftppwd" | "sftppassword" => Field::SftpPwd,
        "sftpkey" => Field::SftpKey,
        "sftpauth" | "sftp" => Field::SftpAuth,
        "assignedto" | "assignees" | "assignee" | "owner" | "owners" => Field::AssignedTo,
        _ => return None,
    })
}

/// Decode as UTF-8 when possible, otherwise as Windows-1252.
pub fn decode(bytes: &[u8]) -> (String, bool) {
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    match std::str::from_utf8(bytes) {
        Ok(s) => (s.to_string(), false),
        Err(_) => {
            let (cow, _, _) = encoding_rs::WINDOWS_1252.decode(bytes);
            (cow.into_owned(), true)
        }
    }
}

fn re(cell: &'static OnceLock<Regex>, pat: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pat).unwrap())
}

/// Trim, turn non-breaking spaces into spaces, collapse runs of whitespace.
pub fn tidy(s: &str) -> String {
    static WS: OnceLock<Regex> = OnceLock::new();
    let s = s.replace('\u{a0}', " ");
    re(&WS, r"\s+").replace_all(s.trim(), " ").into_owned()
}

/// Fix the common "Elucian" misspelling.
pub fn fix_ellucian(s: &str) -> String {
    static R: OnceLock<Regex> = OnceLock::new();
    re(&R, r"(?i)\belucian\b").replace_all(s, "Ellucian").into_owned()
}

/// Map a severity cell to High/Medium/Low/None/"".
pub fn clean_severity(raw: &str) -> Result<String, String> {
    let s = raw.trim().to_ascii_lowercase();
    Ok(match s.as_str() {
        "" => String::new(),
        "h" | "high" => "High".into(),
        "m" | "med" | "medium" => "Medium".into(),
        "l" | "low" => "Low".into(),
        "none" | "no issues" | "no issue" | "n/a" | "na" => "None".into(),
        _ => return Err(raw.trim().to_string()),
    })
}

/// Map the free-text status (plus notes, when status is blank) to a stage.
/// Returns (stage, keep_original_status_in_notes).
pub fn map_stage(status: &str, notes: &str) -> (String, bool) {
    let s = status.trim().to_ascii_lowercase();
    // Exact stage names (this app's own export) round-trip untouched.
    if let Some(st) = STAGES.iter().find(|st| st.to_ascii_lowercase() == s) {
        return (st.to_string(), false);
    }
    if !s.is_empty() {
        let stage = if s.contains("no issue") || s == "done" || s == "complete" {
            "No issues"
        } else if s.contains("waiting") || s.contains("vendor") {
            "Waiting on vendor"
        } else if s.contains("ready for test") {
            "Ready for testing"
        } else if s.contains("testing") {
            "In testing"
        } else if s.contains("develop") || s.contains("script") {
            "Scripts in development"
        } else if s.contains("not started") {
            "Not started"
        } else {
            // "Issue with API", "missing recon file", anything else that names a problem.
            "Blocked"
        };
        let keep = !(s == "no issues" || s == "no issue");
        return (stage.to_string(), keep);
    }
    // Blank status: infer from the notes.
    let n = notes.to_ascii_lowercase();
    let stage = if n.contains("ready for testing") {
        "Ready for testing"
    } else if n.contains("testing") {
        "In testing"
    } else if n.contains("vendor") || n.contains("waiting on") {
        "Waiting on vendor"
    } else if n.contains("script") || n.contains("in development") {
        "Scripts in development"
    } else {
        "Not started"
    };
    (stage.to_string(), false)
}

/// Split "1.0.1-EX-STARK-SP-SFTP" into ("1.0.1", "EX-STARK-SP-SFTP").
pub fn split_pipeline_version(raw: &str) -> (String, String) {
    static R: OnceLock<Regex> = OnceLock::new();
    let raw = tidy(raw);
    if let Some(c) = re(&R, r"^v?(\d+(?:\.\d+)*)[\s\-_]+(.+)$").captures(&raw) {
        return (c[1].to_string(), c[2].trim().to_string());
    }
    (raw, String::new())
}

/// Pull a note out of a package name. Returns (clean name, extracted note).
///
/// A parenthetical is treated as a note when it reads like an instruction
/// ("need API key", "Pat to provide info"). Otherwise it stays as part of
/// the name, e.g. "Tyrell Careers (Student Services)". Any text after the
/// closing parenthesis is treated as a note.
pub fn split_name(raw: &str) -> (String, Option<String>) {
    static PAREN: OnceLock<Regex> = OnceLock::new();
    static NOTE_WORDS: OnceLock<Regex> = OnceLock::new();
    let raw = tidy(raw);
    let caps = match re(&PAREN, r"^(.*?)\s*\(\s*([^()]*?)\s*\)\s*(.*)$").captures(&raw) {
        Some(c) => c,
        None => return (raw, None),
    };
    let (before, inner, after) = (caps[1].trim(), caps[2].trim(), caps[3].trim());
    if before.is_empty() {
        return (raw, None);
    }
    let note_like = re(
        &NOTE_WORDS,
        r"(?i)\b(need|needs|needed|provide|update|waiting|to give|todo|to do|request|missing|ok)\b",
    )
    .is_match(inner);
    let mut notes = Vec::new();
    let name = if note_like {
        notes.push(inner.to_string());
        before.to_string()
    } else {
        format!("{before} ({inner})")
    };
    if !after.is_empty() {
        notes.push(after.to_string());
    }
    if notes.is_empty() {
        (name, None)
    } else {
        (name, Some(notes.join("; ")))
    }
}

fn is_yes(s: &str) -> bool {
    matches!(s.trim().to_ascii_lowercase().as_str(), "y" | "yes" | "x" | "true" | "1")
}

pub fn parse_csv(bytes: &[u8]) -> Result<ParsedCsv, String> {
    let (text, cp1252) = decode(bytes);
    let mut rdr = csv::ReaderBuilder::new()
        .flexible(true)
        .has_headers(true)
        .from_reader(text.as_bytes());

    let headers = rdr.headers().map_err(|e| format!("Could not read the header row: {e}"))?.clone();
    let mut col: HashMap<Field, usize> = HashMap::new();
    let mut warnings = Vec::new();
    for (i, h) in headers.iter().enumerate() {
        match header_field(h) {
            Some(f) => {
                col.entry(f).or_insert(i);
            }
            None if normalize_header(h).is_empty() || normalize_header(h) == "lastupdated" => {}
            None => warnings.push(format!("Column \"{}\" was not recognised and is ignored.", h.trim())),
        }
    }
    if !col.contains_key(&Field::Name) {
        return Err(
            "This file has no package name column. Expected a column called \"Application\" or \"Package\"."
                .into(),
        );
    }
    if cp1252 {
        warnings.push(
            "The file was not saved as UTF-8, so it was read with the Windows (Excel) encoding.".into(),
        );
    }

    let mut columns: Vec<Field> = col.keys().copied().collect();
    // The two SFTP columns and the auth column all feed one field.
    if columns.iter().any(|f| matches!(f, Field::SftpPwd | Field::SftpKey)) {
        columns.retain(|f| !matches!(f, Field::SftpPwd | Field::SftpKey));
        if !columns.contains(&Field::SftpAuth) {
            columns.push(Field::SftpAuth);
        }
    }
    // Pipeline version cells may contain the pipeline name too.
    if columns.contains(&Field::PipelineVersion) && !columns.contains(&Field::PipelineName) {
        columns.push(Field::PipelineName);
    }
    columns.sort_by_key(|f| *f as u8);

    let mut rows = Vec::new();
    let mut seen: HashMap<String, usize> = HashMap::new();
    for (idx, rec) in rdr.records().enumerate() {
        let line = idx + 2;
        let rec = match rec {
            Ok(r) => r,
            Err(e) => {
                warnings.push(format!("Line {line} could not be read and was skipped: {e}"));
                continue;
            }
        };
        let get = |f: Field| col.get(&f).and_then(|&i| rec.get(i)).unwrap_or("").to_string();
        let raw_name = get(Field::Name);
        if raw_name.trim().is_empty() {
            if rec.iter().any(|c| !c.trim().is_empty()) {
                warnings.push(format!("Line {line} has no package name and was skipped."));
            }
            continue;
        }

        let mut fixes = Vec::new();
        let raw_name_had_nbsp = raw_name.contains('\u{a0}');

        let (name, name_note) = split_name(&raw_name);
        let name = fix_ellucian(&name);
        if raw_name_had_nbsp {
            fixes.push("Removed a stray character from the name".into());
        }
        if let Some(n) = &name_note {
            fixes.push(format!("Moved \"{n}\" from the name into the notes"));
        } else if name != raw_name.trim() && !raw_name_had_nbsp {
            fixes.push("Tidied spacing in the name".into());
        }

        let raw_notes = tidy(&get(Field::Notes));
        let mut notes = fix_ellucian(&raw_notes);
        if notes != raw_notes {
            fixes.push("Corrected \"Elucian\" to \"Ellucian\"".into());
        }

        let raw_status = tidy(&get(Field::Stage));
        let status_fixed = fix_ellucian(&raw_status);
        if status_fixed != raw_status && !fixes.iter().any(|f| f.contains("Ellucian")) {
            fixes.push("Corrected \"Elucian\" to \"Ellucian\"".into());
        }
        let (stage, keep_status) = map_stage(&status_fixed, &notes);
        if col.contains_key(&Field::Stage) && !STAGES.iter().any(|s| s.eq_ignore_ascii_case(&raw_status)) {
            if raw_status.is_empty() {
                fixes.push(format!("Status was blank, set stage to \"{stage}\""));
            } else {
                fixes.push(format!("Status \"{raw_status}\" mapped to stage \"{stage}\""));
            }
        }

        let mut extra_notes = Vec::new();
        if let Some(n) = name_note {
            extra_notes.push(n);
        }
        if keep_status && !status_fixed.eq_ignore_ascii_case(&stage) {
            extra_notes.push(format!("Status: {status_fixed}"));
        }
        if !extra_notes.is_empty() {
            let mut parts = extra_notes;
            if !notes.is_empty() {
                parts.push(notes.clone());
            }
            notes = parts.join("; ");
        }

        let raw_sev = get(Field::Severity);
        let severity = match clean_severity(&raw_sev) {
            Ok(s) => {
                let t = raw_sev.trim();
                // Only mention it when the meaning was interpreted, not for L/M/H.
                let trivial = t.len() == 1 || t.eq_ignore_ascii_case(&s);
                if !t.is_empty() && !trivial {
                    fixes.push(format!("Severity \"{t}\" → \"{}\"", if s.is_empty() { "not set" } else { &s }));
                }
                s
            }
            Err(v) => {
                warnings.push(format!(
                    "Line {line} ({name}): severity \"{v}\" is not one of {}; left blank.",
                    SEVERITIES.join("/")
                ));
                String::new()
            }
        };

        let raw_pv = get(Field::PipelineVersion);
        let (mut pipeline_version, split_name_part) = split_pipeline_version(&raw_pv);
        let mut pipeline_name = tidy(&get(Field::PipelineName));
        if !split_name_part.is_empty() {
            fixes.push(format!(
                "Split pipeline \"{}\" into version {} and name {}",
                tidy(&raw_pv),
                pipeline_version,
                split_name_part
            ));
            if pipeline_name.is_empty() {
                pipeline_name = split_name_part;
            }
        }
        pipeline_version = pipeline_version.trim().to_string();

        let sftp_auth = if col.contains_key(&Field::SftpAuth) {
            let v = tidy(&get(Field::SftpAuth)).to_ascii_lowercase();
            match v.as_str() {
                "key" => "Key".into(),
                "password" | "pwd" => "Password".into(),
                _ => String::new(),
            }
        } else if is_yes(&get(Field::SftpKey)) {
            "Key".into()
        } else if is_yes(&get(Field::SftpPwd)) {
            "Password".into()
        } else {
            String::new()
        };

        let sub = tidy(&get(Field::SharepointSubpipeline));
        if sftp_auth == "Password" && sub.to_ascii_lowercase().contains("key") {
            warnings.push(format!(
                "Line {line} ({name}): SFTP is marked as password, but the sub-pipeline \"{sub}\" is the key one. Kept as password; please check."
            ));
        } else if sftp_auth == "Key" && !sub.is_empty() && !sub.to_ascii_lowercase().contains("key") {
            warnings.push(format!(
                "Line {line} ({name}): SFTP is marked as key, but the sub-pipeline \"{sub}\" is not the key one. Kept as key; please check."
            ));
        }

        let assignees = col.get(&Field::AssignedTo).map(|_| {
            get(Field::AssignedTo)
                .split([';', ','])
                .map(tidy)
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
        });

        let key = name.to_lowercase();
        if let Some(prev) = seen.get(&key) {
            warnings.push(format!(
                "\"{name}\" appears on line {} and line {line}; the later line wins.",
                rows.get(*prev).map(|r: &CleanRow| r.line).unwrap_or(0)
            ));
        }

        let row = CleanRow {
            line,
            name,
            stage,
            severity,
            notes,
            ellucian_version: tidy(&get(Field::EllucianVersion)),
            pipeline_version,
            pipeline_name,
            sharepoint_subpipeline: tidy(&get(Field::SharepointSubpipeline)),
            sp_version: tidy(&get(Field::SpVersion)),
            sftp_auth,
            assignees,
            fixes,
        };
        if let Some(&prev) = seen.get(&key) {
            rows[prev] = row;
        } else {
            seen.insert(key, rows.len());
            rows.push(row);
        }
    }

    Ok(ParsedCsv { rows, warnings, columns, decoded_as_windows_1252: cp1252 })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_with_notes() {
        assert_eq!(
            split_name("Cyberdyne Quarterly ( need to update script to latest extract)"),
            ("Cyberdyne Quarterly".into(), Some("need to update script to latest extract".into()))
        );
        assert_eq!(
            split_name("Tyrell Careers (Student Services) script update needed"),
            ("Tyrell Careers (Student Services)".into(), Some("script update needed".into()))
        );
        assert_eq!(
            split_name("Wonka Survey\u{a0}(Need API key)"),
            ("Wonka Survey".into(), Some("Need API key".into()))
        );
        assert_eq!(split_name("Globex division "), ("Globex division".into(), None));
        assert_eq!(
            split_name("Vandelay Budget( Pat to provide info, 11 pipelines but 8 scripts)").0,
            "Vandelay Budget"
        );
    }

    #[test]
    fn pipeline_split() {
        assert_eq!(
            split_pipeline_version("1.0.1-EX-STARK-SP-SFTP"),
            ("1.0.1".into(), "EX-STARK-SP-SFTP".into())
        );
        assert_eq!(
            split_pipeline_version("1.0.0 EX-OSCORP-SP-SFTP"),
            ("1.0.0".into(), "EX-OSCORP-SP-SFTP".into())
        );
        assert_eq!(split_pipeline_version("2.0.0 "), ("2.0.0".into(), "".into()));
        assert_eq!(split_pipeline_version(""), ("".into(), "".into()));
    }

    #[test]
    fn severity_and_stage() {
        assert_eq!(clean_severity("No Issues").unwrap(), "None");
        assert_eq!(clean_severity("H").unwrap(), "High");
        assert_eq!(map_stage("Waiting on Ellucian update", "").0, "Waiting on vendor");
        assert_eq!(map_stage("no issues", "").0, "No issues");
        assert_eq!(map_stage("Issue with API", "").0, "Blocked");
        assert_eq!(map_stage("", "provided scripts").0, "Scripts in development");
        assert_eq!(map_stage("", "need vendor ok to test").0, "Waiting on vendor");
        assert_eq!(map_stage("", "").0, "Not started");
        assert_eq!(map_stage("Ready for testing", "").0, "Ready for testing");
    }

    #[test]
    fn real_sheet() {
        let bytes = include_bytes!("../tests/sample-sheet.csv");
        let p = parse_csv(bytes).unwrap();
        assert!(p.decoded_as_windows_1252);
        assert_eq!(p.rows.len(), 16);
        let wonka = p.rows.iter().find(|r| r.name == "Wonka Survey").unwrap();
        assert!(wonka.notes.starts_with("Need API key"));
        // The sheet marks SFTP PWD even though the sub-pipeline is the key one;
        // we keep what the sheet says and warn about it.
        assert_eq!(wonka.sftp_auth, "Password");
        assert!(p.warnings.iter().any(|w| w.contains("Wonka Survey") && w.contains("key")));
        let stark = p.rows.iter().find(|r| r.name == "Stark Retirement").unwrap();
        assert_eq!(stark.pipeline_version, "1.0.1");
        assert_eq!(stark.pipeline_name, "EX-STARK-SP-SFTP");
        assert_eq!(stark.sftp_auth, "Password");
        let lib = p.rows.iter().find(|r| r.name == "Umbrella Library").unwrap();
        assert_eq!(lib.stage, "Waiting on vendor");
        assert!(lib.notes.contains("Status: Waiting on Ellucian update"));
        assert!(p.rows.iter().all(|r| !r.notes.contains("Elucian ") && !r.name.contains('\u{a0}')));
    }

    #[test]
    fn own_export_round_trips() {
        let csv = "Package,Stage,Severity,Notes,Pipeline Version,Pipeline Name,SFTP Auth,Assigned To\n\
                   Stark Retirement,In testing,Low,data format,1.0.1,EX-STARK-SP-SFTP,Password,Ana; Ben\n";
        let p = parse_csv(csv.as_bytes()).unwrap();
        let r = &p.rows[0];
        assert_eq!(r.stage, "In testing");
        assert_eq!(r.notes, "data format");
        assert_eq!(r.pipeline_name, "EX-STARK-SP-SFTP");
        assert_eq!(r.assignees.as_deref(), Some(&["Ana".to_string(), "Ben".to_string()][..]));
        assert!(r.fixes.is_empty(), "{:?}", r.fixes);
    }
}
