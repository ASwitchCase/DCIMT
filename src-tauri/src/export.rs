//! CSV export (re-importable) and the CSV status report.

use crate::model::*;

pub const EXPORT_HEADERS: &[&str] = &[
    "Package",
    "Stage",
    "Severity",
    "Notes",
    "Ellucian Version",
    "Pipeline Version",
    "Pipeline Name",
    "SharePoint Sub-pipeline",
    "SP Version",
    "SFTP Auth",
    "Assigned To",
    "Last Updated",
];

fn names(p: &Package) -> String {
    p.assignees.iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join("; ")
}

fn row(p: &Package) -> Vec<String> {
    vec![
        p.name.clone(),
        p.stage.clone(),
        p.severity.clone(),
        p.notes.clone(),
        p.ellucian_version.clone(),
        p.pipeline_version.clone(),
        p.pipeline_name.clone(),
        p.sharepoint_subpipeline.clone(),
        p.sp_version.clone(),
        p.sftp_auth.clone(),
        names(p),
        p.updated_at.clone(),
    ]
}

fn finish(w: csv::Writer<Vec<u8>>) -> Result<String, String> {
    let bytes = w.into_inner().map_err(|e| e.to_string())?;
    String::from_utf8(bytes).map_err(|e| e.to_string())
}

/// Full data export. Can be imported back into the app.
pub fn packages_csv(pkgs: &[Package]) -> Result<String, String> {
    let mut w = csv::Writer::from_writer(Vec::new());
    w.write_record(EXPORT_HEADERS).map_err(|e| e.to_string())?;
    for p in pkgs {
        w.write_record(row(p)).map_err(|e| e.to_string())?;
    }
    finish(w)
}

/// A readable report: summary block first, then packages grouped by stage.
pub fn report_csv(pkgs: &[Package], a: &Analytics, generated: &str) -> Result<String, String> {
    let mut w = csv::WriterBuilder::new().flexible(true).from_writer(Vec::new());
    let mut put = |rec: Vec<String>| w.write_record(rec).map_err(|e| e.to_string());
    let s = |x: &str| x.to_string();
    put(vec![s("Integration Status Report")])?;
    put(vec![s("Generated"), s(generated)])?;
    put(vec![])?;
    put(vec![s("Summary")])?;
    put(vec![s("Total packages"), a.total.to_string()])?;
    let pct = if a.total > 0 { a.done * 100 / a.total } else { 0 };
    put(vec![s("No issues (done)"), format!("{} ({}%)", a.done, pct)])?;
    put(vec![s("Open"), a.open.to_string()])?;
    put(vec![s("Blocked"), a.blocked.to_string()])?;
    put(vec![s("High severity, open"), a.high_open.to_string()])?;
    put(vec![s("Open with nobody assigned"), a.unassigned_open.to_string()])?;
    put(vec![])?;
    put(vec![s("Stage"), s("Packages")])?;
    for c in &a.by_stage {
        put(vec![c.label.clone(), c.count.to_string()])?;
    }
    put(vec![])?;
    put(vec![s("Person"), s("Assigned"), s("Open"), s("Done")])?;
    let done_idx = STAGES.iter().position(|x| *x == DONE_STAGE).unwrap_or(0);
    for l in &a.by_employee {
        let done = l.by_stage[done_idx];
        put(vec![l.name.clone(), l.total.to_string(), (l.total - done).to_string(), done.to_string()])?;
    }
    put(vec![])?;
    put(vec![s("Package"), s("Stage"), s("Severity"), s("Assigned To"), s("Notes"), s("Pipeline Version"), s("Last Updated")])?;
    for stage in STAGES {
        for p in pkgs.iter().filter(|p| p.stage == *stage) {
            put(vec![
                p.name.clone(),
                p.stage.clone(),
                p.severity.clone(),
                names(p),
                p.notes.clone(),
                p.pipeline_version.clone(),
                p.updated_at.clone(),
            ])?;
        }
    }
    drop(put);
    finish(w)
}
