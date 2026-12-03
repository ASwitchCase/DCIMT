//! Shared data types. Stage and severity lists live here so the UI, the
//! importer and the reports all agree on the same values.

use serde::{Deserialize, Serialize};

/// Workflow stages, in the order a package normally moves through them.
/// "No issues" is the finished state. The order also sets each stage's chart
/// colour, and was chosen so neighbouring colours stay distinguishable for
/// colour-blind readers.
pub const STAGES: &[&str] = &[
    "Not started",
    "Scripts in development",
    "Waiting on vendor",
    "Blocked",
    "Ready for testing",
    "In testing",
    "No issues",
];

pub const DONE_STAGE: &str = "No issues";

/// Severity of the open issue. Empty string means "not set".
pub const SEVERITIES: &[&str] = &["High", "Medium", "Low", "None"];

pub const SFTP_AUTH: &[&str] = &["Password", "Key"];

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct EmployeeRef {
    pub id: i64,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Package {
    pub id: i64,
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
    pub created_at: String,
    pub updated_at: String,
    pub assignees: Vec<EmployeeRef>,
}

/// What the UI sends when creating (id = None) or editing a package.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PackageInput {
    pub id: Option<i64>,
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
    pub assignee_ids: Vec<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Employee {
    pub id: i64,
    pub name: String,
    pub email: String,
    pub role: String,
    pub active: bool,
    pub package_count: i64,
    pub open_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct EmployeeInput {
    pub id: Option<i64>,
    pub name: String,
    pub email: String,
    pub role: String,
    pub active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub changed_at: String,
    pub from_stage: Option<String>,
    pub to_stage: String,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CountItem {
    pub label: String,
    pub count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct EmployeeLoad {
    pub id: i64,
    pub name: String,
    /// Count per stage, same order as STAGES.
    pub by_stage: Vec<i64>,
    pub total: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TimelinePoint {
    pub date: String,
    pub done: i64,
    pub total: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Analytics {
    pub total: i64,
    pub done: i64,
    pub open: i64,
    pub blocked: i64,
    pub high_open: i64,
    pub unassigned_open: i64,
    pub by_stage: Vec<CountItem>,
    /// Severity of packages that are not yet done.
    pub open_by_severity: Vec<CountItem>,
    pub by_employee: Vec<EmployeeLoad>,
    pub timeline: Vec<TimelinePoint>,
    pub attention: Vec<Package>,
    pub changed_last_7_days: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Meta {
    pub stages: Vec<String>,
    pub done_stage: String,
    pub severities: Vec<String>,
    pub sftp_auth: Vec<String>,
    pub version: String,
    pub db_path: String,
}
