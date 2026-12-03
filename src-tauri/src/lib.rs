mod db;
mod export;
mod import;
mod model;

use model::*;
use rusqlite::Connection;
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::{Manager, State};

struct AppState {
    conn: Mutex<Connection>,
    db_path: PathBuf,
}

type Res<T> = Result<T, String>;

fn lock<'a>(s: &'a AppState) -> Res<std::sync::MutexGuard<'a, Connection>> {
    s.conn.lock().map_err(|_| "Database is busy, please try again.".to_string())
}

/// Write text with a UTF-8 byte-order mark so Excel opens accents correctly.
fn write_csv(path: &str, text: &str) -> Res<()> {
    let mut bytes = vec![0xEF, 0xBB, 0xBF];
    bytes.extend_from_slice(text.as_bytes());
    std::fs::write(path, bytes).map_err(|e| format!("Could not save the file: {e}"))
}

#[tauri::command]
fn meta(app: tauri::AppHandle, state: State<AppState>) -> Meta {
    Meta {
        stages: STAGES.iter().map(|s| s.to_string()).collect(),
        done_stage: DONE_STAGE.into(),
        severities: SEVERITIES.iter().map(|s| s.to_string()).collect(),
        sftp_auth: SFTP_AUTH.iter().map(|s| s.to_string()).collect(),
        version: app.package_info().version.to_string(),
        db_path: state.db_path.display().to_string(),
    }
}

#[tauri::command]
fn list_packages(state: State<AppState>) -> Res<Vec<Package>> {
    db::list_packages(&*lock(&state)?)
}

#[tauri::command]
fn save_package(state: State<AppState>, input: PackageInput) -> Res<Package> {
    db::save_package(&mut *lock(&state)?, input)
}

#[tauri::command]
fn set_stage(state: State<AppState>, id: i64, stage: String) -> Res<Package> {
    db::set_stage(&mut *lock(&state)?, id, &stage)
}

#[tauri::command]
fn delete_package(state: State<AppState>, id: i64) -> Res<()> {
    db::delete_package(&*lock(&state)?, id)
}

#[tauri::command]
fn package_history(state: State<AppState>, id: i64) -> Res<Vec<HistoryEntry>> {
    db::package_history(&*lock(&state)?, id)
}

#[tauri::command]
fn list_employees(state: State<AppState>) -> Res<Vec<Employee>> {
    db::list_employees(&*lock(&state)?)
}

#[tauri::command]
fn save_employee(state: State<AppState>, input: EmployeeInput) -> Res<Employee> {
    db::save_employee(&*lock(&state)?, input)
}

#[tauri::command]
fn delete_employee(state: State<AppState>, id: i64) -> Res<()> {
    db::delete_employee(&*lock(&state)?, id)
}

#[tauri::command]
fn employee_package_ids(state: State<AppState>, id: i64) -> Res<Vec<i64>> {
    db::employee_package_ids(&*lock(&state)?, id)
}

#[tauri::command]
fn set_employee_packages(state: State<AppState>, id: i64, package_ids: Vec<i64>) -> Res<()> {
    db::set_employee_packages(&mut *lock(&state)?, id, &package_ids)
}

#[tauri::command]
fn analytics(state: State<AppState>) -> Res<Analytics> {
    db::analytics(&*lock(&state)?)
}

fn read_csv(path: &str) -> Res<import::ParsedCsv> {
    let bytes = std::fs::read(path).map_err(|e| format!("Could not open the file: {e}"))?;
    import::parse_csv(&bytes)
}

#[tauri::command]
fn preview_import(state: State<AppState>, path: String) -> Res<db::ImportPreview> {
    let parsed = read_csv(&path)?;
    db::preview_import(&*lock(&state)?, parsed)
}

#[tauri::command]
fn apply_import(state: State<AppState>, path: String) -> Res<db::ImportResult> {
    let parsed = read_csv(&path)?;
    db::apply_import(&mut *lock(&state)?, parsed)
}

#[tauri::command]
fn export_csv(state: State<AppState>, path: String) -> Res<()> {
    let pkgs = db::list_packages(&*lock(&state)?)?;
    write_csv(&path, &export::packages_csv(&pkgs)?)
}

#[tauri::command]
fn export_report_csv(state: State<AppState>, path: String) -> Res<()> {
    let conn = lock(&state)?;
    let pkgs = db::list_packages(&conn)?;
    let a = db::analytics(&conn)?;
    write_csv(&path, &export::report_csv(&pkgs, &a, &db::now())?)
}

/// Used for the PDF report, which is drawn in the UI.
#[tauri::command]
fn save_bytes(path: String, bytes: Vec<u8>) -> Res<()> {
    std::fs::write(&path, bytes).map_err(|e| format!("Could not save the file: {e}"))
}

#[tauri::command]
fn backup_database(state: State<AppState>, path: String) -> Res<()> {
    let conn = lock(&state)?;
    conn.execute("VACUUM INTO ?1", [&path]).map_err(|e| format!("Backup failed: {e}"))?;
    Ok(())
}

pub fn run() {
    let mut builder = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_process::init());
    #[cfg(desktop)]
    {
        builder = builder.plugin(tauri_plugin_updater::Builder::new().build());
    }
    builder
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let db_path = dir.join("tracker.db");
            let conn = db::open(&db_path).map_err(|e| format!("Could not open database: {e}"))?;
            app.manage(AppState { conn: Mutex::new(conn), db_path });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            meta,
            list_packages,
            save_package,
            set_stage,
            delete_package,
            package_history,
            list_employees,
            save_employee,
            delete_employee,
            employee_package_ids,
            set_employee_packages,
            analytics,
            preview_import,
            apply_import,
            export_csv,
            export_report_csv,
            save_bytes,
            backup_database,
        ])
        .run(tauri::generate_context!())
        .expect("error while running the app");
}
