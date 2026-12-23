use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Session {
    pub user: SessionUser,
    pub organization: SessionOrganization,
    pub role: String,
    pub permissions: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionUser {
    pub id: String,
    pub email: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionOrganization {
    pub id: String,
    pub name: String,
    pub slug: String,
    pub plan: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Usage {
    pub hourly_used_seconds: i64,
    pub hourly_quota_seconds: i64,
    pub hourly_remaining_seconds: i64,
    pub monthly_used_seconds: i64,
    pub monthly_quota_seconds: i64,
    pub monthly_remaining_seconds: i64,
    pub credit_seconds: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FindingsSummary {
    #[serde(default)]
    pub critical: i64,
    #[serde(default)]
    pub high: i64,
    #[serde(default)]
    pub medium: i64,
    #[serde(default)]
    pub low: i64,
    #[serde(default)]
    pub info: i64,
}

impl FindingsSummary {
    pub fn total(&self) -> i64 {
        self.critical + self.high + self.medium + self.low + self.info
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Scan {
    pub id: String,
    pub name: String,
    pub schedule_id: Option<String>,
    pub repo_url: Option<String>,
    pub branch: Option<String>,
    pub program_id: Option<String>,
    pub cluster: Option<String>,
    pub rpc_url: Option<String>,
    pub status: String,
    pub progress: i32,
    pub score: Option<i32>,
    #[serde(default)]
    pub findings: FindingsSummary,
    pub failure_reason: Option<String>,
    pub project_type: Option<String>,
    pub project_profiles: Option<serde_json::Value>,
    pub created_at: String,
    pub updated_at: String,
    pub completed_at: Option<String>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

impl Scan {
    pub fn target(&self) -> &str {
        self.repo_url
            .as_deref()
            .or(self.program_id.as_deref())
            .unwrap_or("-")
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanListResponse {
    pub scans: Vec<Scan>,
    pub total: u64,
    pub page: u64,
    pub limit: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanStats {
    pub total_audits: i64,
    pub completed_audits: i64,
    pub total_findings: i64,
    pub avg_score: f64,
    pub total_schedules: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrendResponse {
    pub data: Vec<TrendPoint>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrendPoint {
    pub period: String,
    pub scans: i64,
    pub findings: i64,
    pub critical: i64,
    pub high: i64,
    pub medium: i64,
    pub low: i64,
    pub info: i64,
    pub avg_score: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectListResponse {
    pub projects: Vec<Project>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Project {
    pub project_id: String,
    pub project_name: String,
    pub last_scan_at: Option<String>,
    pub scan_count: i64,
    pub latest_score: Option<i32>,
    pub total_findings: i64,
    pub critical_findings: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PublicLink {
    pub id: String,
    pub scan_id: String,
    pub slug: String,
    pub url: String,
    pub expires_at: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanFindingStatus {
    pub id: String,
    pub scan_id: String,
    pub finding_id: String,
    pub status: String,
    pub note: Option<String>,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanFindingStatusListResponse {
    pub statuses: Vec<ScanFindingStatus>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvidenceItem {
    pub kind: String,
    pub value: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Finding {
    pub id: String,
    pub project_key: String,
    pub finding_name: String,
    pub file_path: Option<String>,
    pub line_number: Option<i32>,
    pub category: Option<String>,
    pub severity: String,
    pub status: String,
    #[serde(default)]
    pub disposition: Option<String>,
    pub regressed: bool,
    #[serde(default)]
    pub note: Option<String>,
    #[serde(default)]
    pub reason_code: Option<String>,
    #[serde(default)]
    pub evidence: Option<Vec<EvidenceItem>>,
    #[serde(default)]
    pub review_state: Option<String>,
    #[serde(default)]
    pub assessment_version: i32,
    #[serde(default)]
    pub expires_at: Option<String>,
    #[serde(default)]
    pub assignee: Option<serde_json::Value>,
    pub occurrence_count: i64,
    pub first_seen_at: String,
    pub last_seen_at: String,
    pub latest_scan: Option<serde_json::Value>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FindingListResponse {
    pub findings: Vec<Finding>,
    pub total: u64,
    pub page: u64,
    pub limit: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Schedule {
    pub id: String,
    pub name: String,
    pub repo_url: Option<String>,
    pub program_id: Option<String>,
    pub cluster: Option<String>,
    pub rpc_url: Option<String>,
    pub branch: Option<String>,
    pub cron_expression: String,
    pub timezone: String,
    pub is_active: bool,
    pub last_run_at: Option<String>,
    pub next_run_at: Option<String>,
    pub last_scan_id: Option<String>,
    pub failure_count: i32,
    pub created_at: String,
    pub updated_at: String,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

impl Schedule {
    pub fn target(&self) -> &str {
        self.repo_url
            .as_deref()
            .or(self.program_id.as_deref())
            .unwrap_or("-")
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScheduleListResponse {
    pub schedules: Vec<Schedule>,
    pub total: u64,
    pub page: u64,
    pub limit: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Monitor {
    pub id: String,
    pub program_id: String,
    pub cluster: String,
    pub rpc_url: Option<String>,
    pub name: Option<String>,
    pub last_audited_bytecode_hash: Option<String>,
    pub last_bytecode_hash: String,
    pub last_bytecode_size: i32,
    pub last_checked_at: Option<String>,
    pub last_changed_at: Option<String>,
    pub poll_interval_seconds: u64,
    pub next_check_at: String,
    pub is_active: bool,
    pub failure_count: i32,
    pub created_at: String,
    pub updated_at: String,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MonitorListResponse {
    pub programs: Vec<Monitor>,
    pub total: u64,
    pub page: u64,
    pub limit: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MonitoredAccount {
    pub id: String,
    pub org_id: String,
    pub address: String,
    pub cluster: String,
    pub rpc_url: Option<String>,
    pub name: Option<String>,
    pub account_kind: String,
    pub alert_rule_count: u64,
    pub last_lamports: String,
    pub last_owner: String,
    pub last_data_hash: Option<String>,
    pub last_data_size: i64,
    pub last_executable: bool,
    pub last_rent_epoch: Option<String>,
    pub last_observed_slot: i64,
    pub decoded_state: Option<serde_json::Value>,
    pub last_checked_at: Option<String>,
    pub last_changed_at: Option<String>,
    pub poll_interval_seconds: u64,
    pub next_check_at: String,
    pub closed_at: Option<String>,
    pub is_active: bool,
    pub failure_count: i32,
    pub last_error: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MonitoredAccountListResponse {
    pub accounts: Vec<MonitoredAccount>,
    pub total: u64,
    pub page: u64,
    pub limit: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AccountPreview {
    pub address: String,
    pub account_kind: String,
    pub owner: String,
    pub lamports: String,
    pub decoded_state: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MonitoredAccountEvent {
    pub id: String,
    pub event_type: String,
    pub payload: serde_json::Value,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MonitoredAccountEventListResponse {
    pub events: Vec<MonitoredAccountEvent>,
    pub total: u64,
    pub page: u64,
    pub limit: u64,
}
