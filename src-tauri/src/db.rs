//! SQLite storage. The database file lives in the user's app-data folder, so
//! updates to the app never touch it.

use crate::import::{CleanRow, Field, ParsedCsv};
use crate::model::*;
use chrono::{Duration, Local, NaiveDate};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

pub type DbResult<T> = Result<T, String>;

fn e<E: std::fmt::Display>(err: E) -> String {
    err.to_string()
}

pub fn now() -> String {
    Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

/// Ordered list of schema migrations. Add new ones at the end; never edit old ones.
const MIGRATIONS: &[&str] = &[
    // 1: initial schema
    r#"
    CREATE TABLE packages (
        id INTEGER PRIMARY KEY,
        name TEXT NOT NULL,
        stage TEXT NOT NULL DEFAULT 'Not started',
        severity TEXT NOT NULL DEFAULT '',
        notes TEXT NOT NULL DEFAULT '',
        ellucian_version TEXT NOT NULL DEFAULT '',
        pipeline_version TEXT NOT NULL DEFAULT '',
        pipeline_name TEXT NOT NULL DEFAULT '',
        sharepoint_subpipeline TEXT NOT NULL DEFAULT '',
        sp_version TEXT NOT NULL DEFAULT '',
        sftp_auth TEXT NOT NULL DEFAULT '',
        created_at TEXT NOT NULL,
        updated_at TEXT NOT NULL
    );
    CREATE UNIQUE INDEX packages_name ON packages(name COLLATE NOCASE);
    CREATE TABLE employees (
        id INTEGER PRIMARY KEY,
        name TEXT NOT NULL,
        email TEXT NOT NULL DEFAULT '',
        role TEXT NOT NULL DEFAULT '',
        active INTEGER NOT NULL DEFAULT 1
    );
    CREATE UNIQUE INDEX employees_name ON employees(name COLLATE NOCASE);
    CREATE TABLE assignments (
        package_id INTEGER NOT NULL REFERENCES packages(id) ON DELETE CASCADE,
        employee_id INTEGER NOT NULL REFERENCES employees(id) ON DELETE CASCADE,
        PRIMARY KEY (package_id, employee_id)
    );
    CREATE TABLE stage_history (
        id INTEGER PRIMARY KEY,
        package_id INTEGER NOT NULL REFERENCES packages(id) ON DELETE CASCADE,
        changed_at TEXT NOT NULL,
        from_stage TEXT,
        to_stage TEXT NOT NULL,
        source TEXT NOT NULL DEFAULT 'edit'
    );
    CREATE INDEX stage_history_pkg ON stage_history(package_id);
    "#,
];

pub fn open(path: &Path) -> DbResult<Connection> {
    let conn = Connection::open(path).map_err(e)?;
    init(&conn)?;
    Ok(conn)
}

pub fn init(conn: &Connection) -> DbResult<()> {
    conn.execute_batch("PRAGMA foreign_keys = ON; PRAGMA journal_mode = WAL;").map_err(e)?;
    let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0)).map_err(e)?;
    for (i, sql) in MIGRATIONS.iter().enumerate().skip(version as usize) {
        conn.execute_batch(&format!("BEGIN; {sql}; PRAGMA user_version = {}; COMMIT;", i + 1))
            .map_err(e)?;
    }
    Ok(())
}

fn validate(stage: &str, severity: &str, sftp: &str) -> DbResult<()> {
    if !STAGES.contains(&stage) {
        return Err(format!("Unknown stage \"{stage}\""));
    }
    if !severity.is_empty() && !SEVERITIES.contains(&severity) {
        return Err(format!("Unknown severity \"{severity}\""));
    }
    if !sftp.is_empty() && !SFTP_AUTH.contains(&sftp) {
        return Err(format!("Unknown SFTP auth \"{sftp}\""));
    }
    Ok(())
}

// ---------- packages ----------

const PKG_COLS: &str = "id, name, stage, severity, notes, ellucian_version, pipeline_version, \
    pipeline_name, sharepoint_subpipeline, sp_version, sftp_auth, created_at, updated_at";

fn row_to_pkg(r: &rusqlite::Row) -> rusqlite::Result<Package> {
    Ok(Package {
        id: r.get(0)?,
        name: r.get(1)?,
        stage: r.get(2)?,
        severity: r.get(3)?,
        notes: r.get(4)?,
        ellucian_version: r.get(5)?,
        pipeline_version: r.get(6)?,
        pipeline_name: r.get(7)?,
        sharepoint_subpipeline: r.get(8)?,
        sp_version: r.get(9)?,
        sftp_auth: r.get(10)?,
        created_at: r.get(11)?,
        updated_at: r.get(12)?,
        assignees: vec![],
    })
}

fn assignee_map(conn: &Connection) -> DbResult<HashMap<i64, Vec<EmployeeRef>>> {
    let mut stmt = conn
        .prepare(
            "SELECT a.package_id, e.id, e.name FROM assignments a
             JOIN employees e ON e.id = a.employee_id ORDER BY e.name COLLATE NOCASE",
        )
        .map_err(e)?;
    let mut map: HashMap<i64, Vec<EmployeeRef>> = HashMap::new();
    let rows = stmt
        .query_map([], |r| Ok((r.get::<_, i64>(0)?, EmployeeRef { id: r.get(1)?, name: r.get(2)? })))
        .map_err(e)?;
    for row in rows {
        let (pid, emp) = row.map_err(e)?;
        map.entry(pid).or_default().push(emp);
    }
    Ok(map)
}

pub fn list_packages(conn: &Connection) -> DbResult<Vec<Package>> {
    let mut stmt = conn
        .prepare(&format!("SELECT {PKG_COLS} FROM packages ORDER BY name COLLATE NOCASE"))
        .map_err(e)?;
    let mut pkgs: Vec<Package> =
        stmt.query_map([], row_to_pkg).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
    let mut amap = assignee_map(conn)?;
    for p in &mut pkgs {
        p.assignees = amap.remove(&p.id).unwrap_or_default();
    }
    Ok(pkgs)
}

pub fn get_package(conn: &Connection, id: i64) -> DbResult<Package> {
    let mut p = conn
        .query_row(&format!("SELECT {PKG_COLS} FROM packages WHERE id = ?1"), [id], row_to_pkg)
        .map_err(|_| "Package not found".to_string())?;
    p.assignees = assignee_map(conn)?.remove(&id).unwrap_or_default();
    Ok(p)
}

fn record_stage(conn: &Connection, pid: i64, from: Option<&str>, to: &str, source: &str) -> DbResult<()> {
    conn.execute(
        "INSERT INTO stage_history (package_id, changed_at, from_stage, to_stage, source) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![pid, now(), from, to, source],
    )
    .map_err(e)?;
    Ok(())
}

fn set_assignments_tx(conn: &Connection, pid: i64, ids: &[i64]) -> DbResult<()> {
    conn.execute("DELETE FROM assignments WHERE package_id = ?1", [pid]).map_err(e)?;
    for eid in ids {
        conn.execute(
            "INSERT OR IGNORE INTO assignments (package_id, employee_id) VALUES (?1, ?2)",
            params![pid, eid],
        )
        .map_err(e)?;
    }
    Ok(())
}

fn friendly_unique(err: rusqlite::Error, what: &str, name: &str) -> String {
    if err.to_string().contains("UNIQUE") {
        format!("A {what} called \"{name}\" already exists.")
    } else {
        err.to_string()
    }
}

pub fn save_package(conn: &mut Connection, input: PackageInput) -> DbResult<Package> {
    let name = input.name.trim().to_string();
    if name.is_empty() {
        return Err("Package name is required.".into());
    }
    validate(&input.stage, &input.severity, &input.sftp_auth)?;
    let tx = conn.transaction().map_err(e)?;
    let ts = now();
    let id = match input.id {
        Some(id) => {
            let old_stage: String = tx
                .query_row("SELECT stage FROM packages WHERE id = ?1", [id], |r| r.get(0))
                .map_err(|_| "Package not found".to_string())?;
            tx.execute(
                "UPDATE packages SET name=?2, stage=?3, severity=?4, notes=?5, ellucian_version=?6,
                 pipeline_version=?7, pipeline_name=?8, sharepoint_subpipeline=?9, sp_version=?10,
                 sftp_auth=?11, updated_at=?12 WHERE id=?1",
                params![
                    id, name, input.stage, input.severity, input.notes.trim(), input.ellucian_version.trim(),
                    input.pipeline_version.trim(), input.pipeline_name.trim(), input.sharepoint_subpipeline.trim(),
                    input.sp_version.trim(), input.sftp_auth, ts
                ],
            )
            .map_err(|err| friendly_unique(err, "package", &name))?;
            if old_stage != input.stage {
                record_stage(&tx, id, Some(&old_stage), &input.stage, "edit")?;
            }
            id
        }
        None => {
            tx.execute(
                "INSERT INTO packages (name, stage, severity, notes, ellucian_version, pipeline_version,
                 pipeline_name, sharepoint_subpipeline, sp_version, sftp_auth, created_at, updated_at)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?11)",
                params![
                    name, input.stage, input.severity, input.notes.trim(), input.ellucian_version.trim(),
                    input.pipeline_version.trim(), input.pipeline_name.trim(), input.sharepoint_subpipeline.trim(),
                    input.sp_version.trim(), input.sftp_auth, ts
                ],
            )
            .map_err(|err| friendly_unique(err, "package", &name))?;
            let id = tx.last_insert_rowid();
            record_stage(&tx, id, None, &input.stage, "created")?;
            id
        }
    };
    set_assignments_tx(&tx, id, &input.assignee_ids)?;
    tx.commit().map_err(e)?;
    get_package(conn, id)
}

/// Quick stage change from the list view.
pub fn set_stage(conn: &mut Connection, id: i64, stage: &str) -> DbResult<Package> {
    validate(stage, "", "")?;
    let tx = conn.transaction().map_err(e)?;
    let old: String = tx
        .query_row("SELECT stage FROM packages WHERE id = ?1", [id], |r| r.get(0))
        .map_err(|_| "Package not found".to_string())?;
    if old != stage {
        tx.execute("UPDATE packages SET stage=?2, updated_at=?3 WHERE id=?1", params![id, stage, now()])
            .map_err(e)?;
        record_stage(&tx, id, Some(&old), stage, "edit")?;
    }
    tx.commit().map_err(e)?;
    get_package(conn, id)
}

pub fn delete_package(conn: &Connection, id: i64) -> DbResult<()> {
    conn.execute("DELETE FROM packages WHERE id = ?1", [id]).map_err(e)?;
    Ok(())
}

pub fn package_history(conn: &Connection, id: i64) -> DbResult<Vec<HistoryEntry>> {
    let mut stmt = conn
        .prepare(
            "SELECT changed_at, from_stage, to_stage, source FROM stage_history
             WHERE package_id = ?1 ORDER BY changed_at DESC, id DESC",
        )
        .map_err(e)?;
    let rows = stmt
        .query_map([id], |r| {
            Ok(HistoryEntry { changed_at: r.get(0)?, from_stage: r.get(1)?, to_stage: r.get(2)?, source: r.get(3)? })
        })
        .map_err(e)?;
    rows.collect::<Result<_, _>>().map_err(e)
}

// ---------- employees ----------

pub fn list_employees(conn: &Connection) -> DbResult<Vec<Employee>> {
    let mut stmt = conn
        .prepare(
            "SELECT e.id, e.name, e.email, e.role, e.active,
               (SELECT COUNT(*) FROM assignments a WHERE a.employee_id = e.id),
               (SELECT COUNT(*) FROM assignments a JOIN packages p ON p.id = a.package_id
                 WHERE a.employee_id = e.id AND p.stage <> ?1)
             FROM employees e ORDER BY e.name COLLATE NOCASE",
        )
        .map_err(e)?;
    let rows = stmt
        .query_map([DONE_STAGE], |r| {
            Ok(Employee {
                id: r.get(0)?,
                name: r.get(1)?,
                email: r.get(2)?,
                role: r.get(3)?,
                active: r.get::<_, i64>(4)? != 0,
                package_count: r.get(5)?,
                open_count: r.get(6)?,
            })
        })
        .map_err(e)?;
    rows.collect::<Result<_, _>>().map_err(e)
}

pub fn save_employee(conn: &Connection, input: EmployeeInput) -> DbResult<Employee> {
    let name = input.name.trim().to_string();
    if name.is_empty() {
        return Err("Employee name is required.".into());
    }
    let id = match input.id {
        Some(id) => {
            conn.execute(
                "UPDATE employees SET name=?2, email=?3, role=?4, active=?5 WHERE id=?1",
                params![id, name, input.email.trim(), input.role.trim(), input.active as i64],
            )
            .map_err(|err| friendly_unique(err, "person", &name))?;
            id
        }
        None => {
            conn.execute(
                "INSERT INTO employees (name, email, role, active) VALUES (?1, ?2, ?3, ?4)",
                params![name, input.email.trim(), input.role.trim(), input.active as i64],
            )
            .map_err(|err| friendly_unique(err, "person", &name))?;
            conn.last_insert_rowid()
        }
    };
    list_employees(conn)?.into_iter().find(|x| x.id == id).ok_or_else(|| "Employee not found".into())
}

pub fn delete_employee(conn: &Connection, id: i64) -> DbResult<()> {
    conn.execute("DELETE FROM employees WHERE id = ?1", [id]).map_err(e)?;
    Ok(())
}

pub fn set_employee_packages(conn: &mut Connection, employee_id: i64, package_ids: &[i64]) -> DbResult<()> {
    let tx = conn.transaction().map_err(e)?;
    tx.execute("DELETE FROM assignments WHERE employee_id = ?1", [employee_id]).map_err(e)?;
    for pid in package_ids {
        tx.execute(
            "INSERT OR IGNORE INTO assignments (package_id, employee_id) VALUES (?1, ?2)",
            params![pid, employee_id],
        )
        .map_err(e)?;
    }
    tx.commit().map_err(e)
}

// ---------- analytics ----------

pub fn analytics(conn: &Connection) -> DbResult<Analytics> {
    let pkgs = list_packages(conn)?;
    let mut a = Analytics { total: pkgs.len() as i64, ..Default::default() };
    let stage_idx = |s: &str| STAGES.iter().position(|x| *x == s).unwrap_or(0);

    let mut by_stage = vec![0i64; STAGES.len()];
    let mut sev: BTreeMap<&str, i64> = BTreeMap::new();
    let mut loads: BTreeMap<String, EmployeeLoad> = BTreeMap::new();
    for p in &pkgs {
        by_stage[stage_idx(&p.stage)] += 1;
        let done = p.stage == DONE_STAGE;
        if done {
            a.done += 1;
        } else {
            a.open += 1;
            let s = if p.severity.is_empty() { "Not set" } else { p.severity.as_str() };
            *sev.entry(s).or_default() += 1;
            if p.severity == "High" {
                a.high_open += 1;
            }
            if p.assignees.is_empty() {
                a.unassigned_open += 1;
            }
        }
        if p.stage == "Blocked" {
            a.blocked += 1;
        }
        for emp in &p.assignees {
            let l = loads.entry(emp.name.to_lowercase()).or_insert_with(|| EmployeeLoad {
                id: emp.id,
                name: emp.name.clone(),
                by_stage: vec![0; STAGES.len()],
                total: 0,
            });
            l.by_stage[stage_idx(&p.stage)] += 1;
            l.total += 1;
        }
        if !done && (p.stage == "Blocked" || p.severity == "High") {
            a.attention.push(p.clone());
        }
    }
    a.attention.sort_by_key(|p| (p.stage != "Blocked", p.severity != "High", p.name.to_lowercase()));
    a.by_stage = STAGES
        .iter()
        .zip(by_stage)
        .map(|(s, c)| CountItem { label: s.to_string(), count: c })
        .collect();
    a.open_by_severity = ["High", "Medium", "Low", "None", "Not set"]
        .iter()
        .map(|s| CountItem { label: s.to_string(), count: *sev.get(s).unwrap_or(&0) })
        .collect();
    a.by_employee = loads.into_values().collect();
    a.by_employee.sort_by(|x, y| y.total.cmp(&x.total).then(x.name.cmp(&y.name)));

    let week_ago = (Local::now() - Duration::days(7)).format("%Y-%m-%d %H:%M:%S").to_string();
    a.changed_last_7_days = conn
        .query_row(
            "SELECT COUNT(DISTINCT package_id) FROM stage_history WHERE changed_at >= ?1 AND source <> 'created'",
            [week_ago],
            |r| r.get(0),
        )
        .map_err(e)?;
    a.timeline = timeline(conn)?;
    Ok(a)
}

/// Replays stage history to get, for each day something changed, how many
/// existing packages were done.
fn timeline(conn: &Connection) -> DbResult<Vec<TimelinePoint>> {
    let mut stmt = conn
        .prepare(
            "SELECT h.package_id, substr(h.changed_at, 1, 10), h.to_stage FROM stage_history h
             JOIN packages p ON p.id = h.package_id ORDER BY h.changed_at, h.id",
        )
        .map_err(e)?;
    let events: Vec<(i64, String, String)> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .map_err(e)?
        .collect::<Result<_, _>>()
        .map_err(e)?;
    let mut current: HashMap<i64, bool> = HashMap::new();
    let mut points: Vec<TimelinePoint> = Vec::new();
    for (pid, day, stage) in events {
        current.insert(pid, stage == DONE_STAGE);
        let done = current.values().filter(|d| **d).count() as i64;
        let total = current.len() as i64;
        match points.last_mut() {
            Some(last) if last.date == day => {
                last.done = done;
                last.total = total;
            }
            _ => points.push(TimelinePoint { date: day, done, total }),
        }
    }
    // Extend to today so the line reaches the right edge.
    let today = Local::now().format("%Y-%m-%d").to_string();
    if let Some(last) = points.last().cloned() {
        if last.date < today && NaiveDate::parse_from_str(&last.date, "%Y-%m-%d").is_ok() {
            points.push(TimelinePoint { date: today, ..last });
        }
    }
    Ok(points)
}

// ---------- CSV import ----------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PreviewRow {
    pub row: CleanRow,
    /// "new", "update" or "same"
    pub action: String,
    /// Field-level differences against the existing package.
    pub changes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportPreview {
    pub rows: Vec<PreviewRow>,
    pub warnings: Vec<String>,
    pub columns: Vec<Field>,
    pub new_count: usize,
    pub update_count: usize,
    pub same_count: usize,
    pub new_employees: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportResult {
    pub added: usize,
    pub updated: usize,
    pub unchanged: usize,
    pub employees_added: usize,
}

fn field_values(row: &CleanRow) -> Vec<(Field, &'static str, String)> {
    vec![
        (Field::Stage, "Stage", row.stage.clone()),
        (Field::Severity, "Severity", row.severity.clone()),
        (Field::Notes, "Notes", row.notes.clone()),
        (Field::EllucianVersion, "Ellucian version", row.ellucian_version.clone()),
        (Field::PipelineVersion, "Pipeline version", row.pipeline_version.clone()),
        (Field::PipelineName, "Pipeline name", row.pipeline_name.clone()),
        (Field::SharepointSubpipeline, "SharePoint sub-pipeline", row.sharepoint_subpipeline.clone()),
        (Field::SpVersion, "SP version", row.sp_version.clone()),
        (Field::SftpAuth, "SFTP auth", row.sftp_auth.clone()),
    ]
}

fn pkg_value(p: &Package, f: Field) -> &str {
    match f {
        Field::Stage => &p.stage,
        Field::Severity => &p.severity,
        Field::Notes => &p.notes,
        Field::EllucianVersion => &p.ellucian_version,
        Field::PipelineVersion => &p.pipeline_version,
        Field::PipelineName => &p.pipeline_name,
        Field::SharepointSubpipeline => &p.sharepoint_subpipeline,
        Field::SpVersion => &p.sp_version,
        Field::SftpAuth => &p.sftp_auth,
        _ => "",
    }
}

fn diff(existing: &Package, row: &CleanRow, columns: &[Field]) -> Vec<String> {
    let mut out = Vec::new();
    for (f, label, v) in field_values(row) {
        if columns.contains(&f) && pkg_value(existing, f) != v {
            out.push(format!("{label}: \"{}\" → \"{}\"", pkg_value(existing, f), v));
        }
    }
    if let Some(names) = &row.assignees {
        let mut a: Vec<String> = existing.assignees.iter().map(|x| x.name.to_lowercase()).collect();
        let mut b: Vec<String> = names.iter().map(|x| x.to_lowercase()).collect();
        a.sort();
        b.sort();
        if a != b {
            out.push(format!(
                "Assigned to: \"{}\" → \"{}\"",
                existing.assignees.iter().map(|x| x.name.as_str()).collect::<Vec<_>>().join("; "),
                names.join("; ")
            ));
        }
    }
    out
}

pub fn preview_import(conn: &Connection, parsed: ParsedCsv) -> DbResult<ImportPreview> {
    let existing: HashMap<String, Package> =
        list_packages(conn)?.into_iter().map(|p| (p.name.to_lowercase(), p)).collect();
    let known_emps: Vec<String> = list_employees(conn)?.into_iter().map(|e| e.name.to_lowercase()).collect();
    let mut new_employees: Vec<String> = Vec::new();
    let (mut n, mut u, mut s) = (0, 0, 0);
    let rows = parsed
        .rows
        .into_iter()
        .map(|row| {
            for name in row.assignees.iter().flatten() {
                let l = name.to_lowercase();
                if !known_emps.contains(&l) && !new_employees.iter().any(|x| x.to_lowercase() == l) {
                    new_employees.push(name.clone());
                }
            }
            match existing.get(&row.name.to_lowercase()) {
                None => {
                    n += 1;
                    PreviewRow { row, action: "new".into(), changes: vec![] }
                }
                Some(p) => {
                    let changes = diff(p, &row, &parsed.columns);
                    if changes.is_empty() {
                        s += 1;
                        PreviewRow { row, action: "same".into(), changes }
                    } else {
                        u += 1;
                        PreviewRow { row, action: "update".into(), changes }
                    }
                }
            }
        })
        .collect();
    Ok(ImportPreview {
        rows,
        warnings: parsed.warnings,
        columns: parsed.columns,
        new_count: n,
        update_count: u,
        same_count: s,
        new_employees,
    })
}

pub fn apply_import(conn: &mut Connection, parsed: ParsedCsv) -> DbResult<ImportResult> {
    let preview = preview_import(conn, parsed.clone())?;
    let cols = parsed.columns.clone();
    let tx = conn.transaction().map_err(e)?;
    let ts = now();
    let mut emp_ids: HashMap<String, i64> = HashMap::new();
    {
        let mut stmt = tx.prepare("SELECT id, name FROM employees").map_err(e)?;
        for r in stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))).map_err(e)? {
            let (id, name) = r.map_err(e)?;
            emp_ids.insert(name.to_lowercase(), id);
        }
    }
    let mut employees_added = 0;
    for name in &preview.new_employees {
        tx.execute("INSERT INTO employees (name) VALUES (?1)", [name]).map_err(e)?;
        emp_ids.insert(name.to_lowercase(), tx.last_insert_rowid());
        employees_added += 1;
    }

    let (mut added, mut updated, mut unchanged) = (0, 0, 0);
    for pr in &preview.rows {
        let r = &pr.row;
        let pid = match pr.action.as_str() {
            "new" => {
                tx.execute(
                    "INSERT INTO packages (name, stage, severity, notes, ellucian_version, pipeline_version,
                     pipeline_name, sharepoint_subpipeline, sp_version, sftp_auth, created_at, updated_at)
                     VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?11)",
                    params![
                        r.name, r.stage, r.severity, r.notes, r.ellucian_version, r.pipeline_version,
                        r.pipeline_name, r.sharepoint_subpipeline, r.sp_version, r.sftp_auth, ts
                    ],
                )
                .map_err(e)?;
                let id = tx.last_insert_rowid();
                record_stage(&tx, id, None, &r.stage, "CSV import")?;
                added += 1;
                id
            }
            "update" => {
                let (id, old_stage): (i64, String) = tx
                    .query_row(
                        "SELECT id, stage FROM packages WHERE name = ?1 COLLATE NOCASE",
                        [&r.name],
                        |x| Ok((x.get(0)?, x.get(1)?)),
                    )
                    .map_err(e)?;
                for (f, _, v) in field_values(r) {
                    if !cols.contains(&f) {
                        continue;
                    }
                    let col = match f {
                        Field::Stage => "stage",
                        Field::Severity => "severity",
                        Field::Notes => "notes",
                        Field::EllucianVersion => "ellucian_version",
                        Field::PipelineVersion => "pipeline_version",
                        Field::PipelineName => "pipeline_name",
                        Field::SharepointSubpipeline => "sharepoint_subpipeline",
                        Field::SpVersion => "sp_version",
                        Field::SftpAuth => "sftp_auth",
                        _ => continue,
                    };
                    tx.execute(&format!("UPDATE packages SET {col} = ?2 WHERE id = ?1"), params![id, v])
                        .map_err(e)?;
                }
                tx.execute("UPDATE packages SET updated_at = ?2 WHERE id = ?1", params![id, ts]).map_err(e)?;
                if cols.contains(&Field::Stage) && old_stage != r.stage {
                    record_stage(&tx, id, Some(&old_stage), &r.stage, "CSV import")?;
                }
                updated += 1;
                id
            }
            _ => {
                unchanged += 1;
                continue;
            }
        };
        if let Some(names) = &r.assignees {
            let ids: Vec<i64> = names.iter().filter_map(|n| emp_ids.get(&n.to_lowercase()).copied()).collect();
            set_assignments_tx(&tx, pid, &ids)?;
        }
    }
    tx.commit().map_err(e)?;
    Ok(ImportResult { added, updated, unchanged, employees_added })
}

pub fn employee_package_ids(conn: &Connection, employee_id: i64) -> DbResult<Vec<i64>> {
    let mut stmt = conn.prepare("SELECT package_id FROM assignments WHERE employee_id = ?1").map_err(e)?;
    let rows = stmt.query_map([employee_id], |r| r.get(0)).map_err(e)?;
    rows.collect::<Result<_, _>>().map_err(e)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::import::parse_csv;

    fn mem() -> Connection {
        let c = Connection::open_in_memory().unwrap();
        init(&c).unwrap();
        c
    }

    #[test]
    fn import_then_reimport_export() {
        let mut c = mem();
        let parsed = parse_csv(include_bytes!("../tests/sample-sheet.csv")).unwrap();
        let res = apply_import(&mut c, parsed.clone()).unwrap();
        assert_eq!(res.added, 16);
        // Importing the same sheet again changes nothing.
        let again = preview_import(&c, parsed).unwrap();
        assert_eq!(again.new_count, 0);
        assert_eq!(again.update_count, 0, "{:?}", again.rows.iter().filter(|r| r.action == "update").map(|r| &r.changes).collect::<Vec<_>>());

        // Our own export imports back with no changes either.
        let csv = crate::export::packages_csv(&list_packages(&c).unwrap()).unwrap();
        let back = preview_import(&c, parse_csv(csv.as_bytes()).unwrap()).unwrap();
        assert_eq!(back.update_count, 0, "{:?}", back.rows.iter().filter(|r| r.action == "update").map(|r| &r.changes).collect::<Vec<_>>());
        assert_eq!(back.same_count, 16);
    }

    #[test]
    fn edits_record_history_and_analytics() {
        let mut c = mem();
        let emp = save_employee(&c, EmployeeInput { name: "Ana".into(), active: true, ..Default::default() }).unwrap();
        let p = save_package(
            &mut c,
            PackageInput {
                name: "Acme Payroll".into(),
                stage: "Blocked".into(),
                severity: "High".into(),
                assignee_ids: vec![emp.id],
                ..Default::default()
            },
        )
        .unwrap();
        set_stage(&mut c, p.id, "No issues").unwrap();
        let h = package_history(&c, p.id).unwrap();
        assert_eq!(h.len(), 2);
        assert_eq!(h[0].to_stage, "No issues");
        let a = analytics(&c).unwrap();
        assert_eq!(a.done, 1);
        assert_eq!(a.by_employee[0].total, 1);
        assert!(save_package(&mut c, PackageInput { name: "acme payroll".into(), stage: "Blocked".into(), ..Default::default() }).is_err());
    }

    /// Dev helper: `DUMP_JSON=out.json cargo test dump_sample -- --ignored`
    /// writes the imported sample sheet as JSON (used for UI screenshots).
    #[test]
    #[ignore]
    fn dump_sample() {
        let mut c = mem();
        apply_import(&mut c, parse_csv(include_bytes!("../tests/sample-sheet.csv")).unwrap()).unwrap();
        let preview = preview_import(&c, parse_csv(include_bytes!("../tests/sample-sheet.csv")).unwrap()).unwrap();
        let mut c2 = mem();
        let fresh = preview_import(&c2, parse_csv(include_bytes!("../tests/sample-sheet.csv")).unwrap()).unwrap();
        let _ = &mut c2;
        let out = serde_json::json!({
            "packages": list_packages(&c).unwrap(),
            "preview_fresh": fresh,
            "preview_again": preview,
        });
        std::fs::write(std::env::var("DUMP_JSON").unwrap(), serde_json::to_string_pretty(&out).unwrap()).unwrap();
    }
}
