use crate::commands::{
    account_watch::AccountWatchCommand,
    admin::{ApiKeysCommand, BillingCommand, OrgCommand},
    platform::{
        AlertGroupsCommand, AlertRulesCommand, FeedbackCommand, IntegrationsCommand,
        NotificationsCommand, RepositoriesCommand, RpcCommand, UserCommand, WebhooksCommand,
    },
};
use clap::{ArgAction, Args, Parser, Subcommand, ValueEnum};
use serde::{Deserialize, Serialize};
use std::str::FromStr;

#[derive(Debug, Parser)]
#[command(
    name = "ferriscope",
    version,
    about = "Ferriscope platform CLI",
    subcommand_required = true,
    arg_required_else_help = true
)]
pub struct Cli {
    #[command(flatten)]
    pub global: GlobalArgs,
    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Debug, Clone, Args)]
pub struct GlobalArgs {
    #[arg(long, global = true)]
    pub profile: Option<String>,
    #[arg(long, global = true)]
    pub api_url: Option<String>,
    #[arg(long, global = true, value_enum)]
    pub output: Option<OutputFormat>,
    #[arg(long, global = true)]
    pub no_color: bool,
    #[arg(long, global = true)]
    pub no_input: bool,
    #[arg(long, global = true)]
    pub quiet: bool,
    #[arg(long, global = true, action = ArgAction::Count)]
    pub verbose: u8,
    #[arg(long, global = true, default_value_t = 30)]
    pub timeout: u64,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum OutputFormat {
    #[default]
    Table,
    Json,
    Jsonl,
}

impl FromStr for OutputFormat {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.to_ascii_lowercase().as_str() {
            "table" => Ok(Self::Table),
            "json" => Ok(Self::Json),
            "jsonl" => Ok(Self::Jsonl),
            _ => Err(format!(
                "invalid output format '{value}'; use table, json, or jsonl"
            )),
        }
    }
}

#[derive(Debug, Subcommand)]
pub enum Commands {
    #[command(subcommand)]
    Auth(AuthCommand),
    #[command(subcommand)]
    Org(OrgCommand),
    #[command(subcommand)]
    User(UserCommand),
    #[command(subcommand)]
    Usage(UsageCommand),
    #[command(subcommand)]
    Scans(ScansCommand),
    #[command(subcommand)]
    Findings(FindingsCommand),
    #[command(subcommand)]
    Schedules(SchedulesCommand),
    #[command(subcommand)]
    Monitors(MonitorsCommand),
    #[command(subcommand)]
    AccountWatch(AccountWatchCommand),
    #[command(subcommand)]
    Keys(ApiKeysCommand),
    #[command(subcommand)]
    Billing(BillingCommand),
    #[command(subcommand)]
    Repos(RepositoriesCommand),
    #[command(subcommand)]
    Notifications(NotificationsCommand),
    #[command(subcommand)]
    Webhooks(WebhooksCommand),
    #[command(subcommand)]
    AlertRules(AlertRulesCommand),
    #[command(subcommand)]
    AlertGroups(AlertGroupsCommand),
    #[command(subcommand)]
    Integrations(IntegrationsCommand),
    #[command(subcommand)]
    Rpc(RpcCommand),
    #[command(subcommand)]
    Feedback(FeedbackCommand),
    Completions {
        #[arg(value_enum)]
        shell: clap_complete::Shell,
    },
    Version,
}

#[derive(Debug, Subcommand)]
pub enum AuthCommand {
    Login {
        #[arg(long)]
        api_key_stdin: bool,
        #[arg(long, value_enum, default_value_t = CredentialStore::Keyring)]
        store: CredentialStore,
    },
    Status {
        #[arg(long)]
        verify: bool,
    },
    Logout,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum CredentialStore {
    Keyring,
    File,
}

#[derive(Debug, Subcommand)]
pub enum UsageCommand {
    Show,
}

#[derive(Debug, Subcommand)]
pub enum ScansCommand {
    Create {
        #[arg(long)]
        name: String,
        #[command(flatten)]
        target: TargetArgs,
        #[arg(long)]
        no_dependencies: bool,
        #[arg(long)]
        wait: bool,
        #[command(flatten)]
        wait_options: WaitArgs,
    },
    List {
        #[arg(long, value_enum)]
        status: Option<ScanStatus>,
        #[arg(long)]
        search: Option<String>,
        #[arg(long)]
        project: Option<String>,
        #[arg(long, value_enum, default_value_t = ScanSort::Newest)]
        sort: ScanSort,
        #[arg(long, default_value_t = 1)]
        page: u64,
        #[arg(long, default_value_t = 50)]
        limit: u64,
        #[arg(long)]
        all: bool,
    },
    Projects,
    Stats {
        #[arg(long)]
        from: Option<String>,
        #[arg(long)]
        to: Option<String>,
        #[arg(long)]
        project: Option<String>,
    },
    Trends {
        #[arg(long, value_enum, default_value_t = TrendGranularity::Week)]
        granularity: TrendGranularity,
        #[arg(long)]
        from: Option<String>,
        #[arg(long)]
        to: Option<String>,
        #[arg(long)]
        project: Option<String>,
    },
    BulkDelete {
        #[arg(required = true)]
        scan_ids: Vec<uuid::Uuid>,
        #[arg(long)]
        yes: bool,
    },
    Share {
        scan_id: uuid::Uuid,
        #[arg(long)]
        expires_in_hours: Option<i64>,
    },
    ShareGet {
        scan_id: uuid::Uuid,
    },
    Unshare {
        scan_id: uuid::Uuid,
        #[arg(long)]
        yes: bool,
    },
    Statuses {
        scan_id: uuid::Uuid,
    },
    SetFindingStatus {
        scan_id: uuid::Uuid,
        finding_id: String,
        #[arg(value_enum)]
        status: FindingStatus,
        #[arg(long)]
        note: Option<String>,
    },
    ClearFindingStatus {
        scan_id: uuid::Uuid,
        finding_id: String,
        #[arg(long)]
        yes: bool,
    },
    Get {
        scan_id: uuid::Uuid,
    },
    Wait {
        scan_id: uuid::Uuid,
        #[command(flatten)]
        options: WaitArgs,
    },
    Report {
        scan_id: uuid::Uuid,
    },
    Findings {
        scan_id: uuid::Uuid,
    },
    Export {
        scan_id: uuid::Uuid,
        #[arg(long, value_enum)]
        format: ExportFormat,
        #[arg(long)]
        to: Option<String>,
        #[arg(long)]
        force: bool,
    },
    Rerun {
        scan_id: uuid::Uuid,
        #[arg(long)]
        wait: bool,
        #[command(flatten)]
        wait_options: WaitArgs,
    },
    Delete {
        scan_id: uuid::Uuid,
        #[arg(long)]
        yes: bool,
    },
}

#[derive(Debug, Clone, Args)]
pub struct TargetArgs {
    #[arg(long)]
    pub repo: Option<String>,
    #[arg(long)]
    pub program_id: Option<String>,
    #[arg(long)]
    pub branch: Option<String>,
    #[arg(long, value_enum, default_value_t = Cluster::Mainnet)]
    pub cluster: Cluster,
    #[arg(long)]
    pub rpc_url: Option<String>,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum Cluster {
    Mainnet,
    Devnet,
    Testnet,
    Custom,
}

impl Cluster {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Mainnet => "mainnet",
            Self::Devnet => "devnet",
            Self::Testnet => "testnet",
            Self::Custom => "custom",
        }
    }
}

#[derive(Debug, Clone, Args)]
pub struct WaitArgs {
    #[arg(long, default_value_t = 1800)]
    pub wait_timeout: u64,
    #[arg(long, default_value_t = 2)]
    pub poll_interval: u64,
    #[arg(long, value_enum)]
    pub fail_on_severity: Option<Severity>,
    #[arg(long, value_parser = clap::value_parser!(u8).range(0..=100))]
    pub fail_on_score_below: Option<u8>,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum ScanStatus {
    Queued,
    Running,
    Completed,
    Failed,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum ScanSort {
    Newest,
    Oldest,
    Name,
    ScoreHigh,
    ScoreLow,
}

impl ScanSort {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Newest => "newest",
            Self::Oldest => "oldest",
            Self::Name => "name",
            Self::ScoreHigh => "score_high",
            Self::ScoreLow => "score_low",
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum TrendGranularity {
    Day,
    Week,
    Month,
}

impl TrendGranularity {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Day => "day",
            Self::Week => "week",
            Self::Month => "month",
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum ExportFormat {
    Json,
    Markdown,
    Csv,
    Sarif,
    Pdf,
}

impl ExportFormat {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Json => "json",
            Self::Markdown => "markdown",
            Self::Csv => "csv",
            Self::Sarif => "sarif",
            Self::Pdf => "pdf",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::Json => "json",
            Self::Markdown => "md",
            Self::Csv => "csv",
            Self::Sarif => "sarif",
            Self::Pdf => "pdf",
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum Severity {
    Critical,
    High,
    Medium,
    Low,
    Info,
}

impl Severity {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Critical => "critical",
            Self::High => "high",
            Self::Medium => "medium",
            Self::Low => "low",
            Self::Info => "info",
        }
    }

    pub fn rank(self) -> u8 {
        match self {
            Self::Info => 0,
            Self::Low => 1,
            Self::Medium => 2,
            Self::High => 3,
            Self::Critical => 4,
        }
    }
}

#[derive(Debug, Subcommand)]
#[allow(clippy::large_enum_variant)]
pub enum FindingsCommand {
    List {
        #[arg(long)]
        project_key: Option<String>,
        #[arg(long, value_enum)]
        status: Option<FindingStatus>,
        #[arg(long, value_enum)]
        severity: Option<Severity>,
        #[arg(long)]
        category: Option<String>,
        #[arg(long)]
        search: Option<String>,
        #[arg(long)]
        tab: Option<String>,
        #[arg(long)]
        assignee: Option<String>,
        #[arg(long)]
        regressed: Option<bool>,
        #[arg(long, value_enum)]
        sort_by: Option<FindingSort>,
        #[arg(long, value_enum)]
        sort_direction: Option<SortDirection>,
        #[arg(long, default_value_t = 1)]
        page: u64,
        #[arg(long, default_value_t = 50)]
        limit: u64,
        #[arg(long)]
        all: bool,
    },
    Summary {
        #[command(flatten)]
        filters: FindingMetadataArgs,
    },
    Categories {
        #[command(flatten)]
        filters: FindingMetadataArgs,
    },
    ProjectKeys {
        #[command(flatten)]
        filters: FindingMetadataArgs,
    },
    Review {
        finding_id: uuid::Uuid,
        #[arg(value_enum)]
        disposition: FindingDisposition,
        #[arg(long)]
        note: Option<String>,
        #[arg(long)]
        reason_code: Option<String>,
        #[arg(long = "evidence", value_name = "KIND=VALUE")]
        evidence: Vec<String>,
        #[arg(long)]
        expires_at: Option<String>,
        #[arg(long)]
        expected_version: i32,
    },
    Assign {
        finding_id: uuid::Uuid,
        #[arg(long)]
        user_id: Option<uuid::Uuid>,
        #[arg(long)]
        clear: bool,
        #[arg(long)]
        github_login: Option<String>,
        #[arg(long)]
        github_issue_title: Option<String>,
        #[arg(long)]
        github_issue_body: Option<String>,
        #[arg(long)]
        jira_account_id: Option<String>,
        #[arg(long)]
        jira_display_name: Option<String>,
        #[arg(long)]
        jira_avatar_url: Option<String>,
        #[arg(long)]
        jira_project_key: Option<String>,
        #[arg(long)]
        jira_issue_type: Option<String>,
        #[arg(long)]
        jira_priority: Option<String>,
        #[arg(long)]
        linear_assignee_id: Option<String>,
        #[arg(long)]
        linear_assignee_name: Option<String>,
        #[arg(long)]
        linear_assignee_avatar_url: Option<String>,
        #[arg(long)]
        linear_team_id: Option<String>,
    },
    PreviewGithubIssue {
        finding_id: uuid::Uuid,
    },
    PreviewJiraIssue {
        finding_id: uuid::Uuid,
        #[arg(long)]
        project_key: String,
        #[arg(long)]
        issue_type: Option<String>,
        #[arg(long)]
        priority: Option<String>,
    },
    PreviewLinearIssue {
        finding_id: uuid::Uuid,
    },
    Get {
        finding_id: uuid::Uuid,
    },
    SetStatus {
        finding_id: uuid::Uuid,
        #[arg(value_enum)]
        status: FindingStatus,
        #[arg(long)]
        note: Option<String>,
    },
}

#[derive(Debug, Clone, Args)]
pub struct FindingMetadataArgs {
    #[arg(long)]
    pub project_key: Option<String>,
    #[arg(long, value_enum)]
    pub status: Option<FindingStatus>,
    #[arg(long, value_enum)]
    pub severity: Option<Severity>,
    #[arg(long)]
    pub category: Option<String>,
    #[arg(long)]
    pub search: Option<String>,
    #[arg(long)]
    pub tab: Option<String>,
    #[arg(long)]
    pub assignee: Option<String>,
    #[arg(long)]
    pub regressed: Option<bool>,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum FindingDisposition {
    Open,
    Acknowledged,
    FalsePositive,
    AcceptedRisk,
    Resolved,
    NoteOnly,
}

impl FindingDisposition {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Acknowledged => "acknowledged",
            Self::FalsePositive => "false_positive",
            Self::AcceptedRisk => "accepted_risk",
            Self::Resolved => "resolved",
            Self::NoteOnly => "note_only",
        }
    }

    pub fn requires_rationale(self) -> bool {
        matches!(
            self,
            Self::FalsePositive | Self::AcceptedRisk | Self::NoteOnly
        )
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum FindingStatus {
    Open,
    Acknowledged,
    FalsePositive,
    AcceptedRisk,
    Resolved,
    ReviewRequired,
}

impl FindingStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Acknowledged => "acknowledged",
            Self::FalsePositive => "false_positive",
            Self::AcceptedRisk => "accepted_risk",
            Self::Resolved => "resolved",
            Self::ReviewRequired => "review_required",
        }
    }

    pub fn supports_legacy_update(self) -> bool {
        matches!(
            self,
            Self::Open | Self::Acknowledged | Self::FalsePositive | Self::Resolved
        )
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum FindingSort {
    Severity,
    LastSeen,
    FirstSeen,
    Occurrences,
    Project,
    Status,
    Name,
    Category,
    Location,
}

impl FindingSort {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Severity => "severity",
            Self::LastSeen => "last_seen",
            Self::FirstSeen => "first_seen",
            Self::Occurrences => "occurrences",
            Self::Project => "project",
            Self::Status => "status",
            Self::Name => "name",
            Self::Category => "category",
            Self::Location => "location",
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum SortDirection {
    Asc,
    Desc,
}

impl SortDirection {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Asc => "asc",
            Self::Desc => "desc",
        }
    }
}

#[derive(Debug, Subcommand)]
pub enum SchedulesCommand {
    List {
        #[arg(long)]
        active: Option<bool>,
        #[arg(long, default_value_t = 1)]
        page: u64,
        #[arg(long, default_value_t = 50)]
        limit: u64,
        #[arg(long)]
        all: bool,
    },
    Get {
        schedule_id: uuid::Uuid,
    },
    Create {
        #[arg(long)]
        name: String,
        #[command(flatten)]
        target: TargetArgs,
        #[command(flatten)]
        timing: TimingArgs,
    },
    Update {
        schedule_id: uuid::Uuid,
        #[arg(long)]
        name: Option<String>,
        #[arg(long)]
        cron: Option<String>,
        #[arg(long)]
        active: Option<bool>,
        #[arg(long)]
        repo: Option<String>,
        #[arg(long)]
        program_id: Option<String>,
        #[arg(long)]
        branch: Option<String>,
        #[arg(long, value_enum)]
        cluster: Option<Cluster>,
        #[arg(long)]
        rpc_url: Option<String>,
    },
    Pause {
        schedule_id: uuid::Uuid,
    },
    Resume {
        schedule_id: uuid::Uuid,
    },
    Delete {
        schedule_id: uuid::Uuid,
        #[arg(long)]
        yes: bool,
    },
}

#[derive(Debug, Clone, Args)]
pub struct TimingArgs {
    #[arg(long)]
    pub cron: Option<String>,
    #[arg(long)]
    pub every_hours: Option<u16>,
    #[arg(long)]
    pub daily_at: Option<String>,
    #[arg(long)]
    pub weekly: Option<String>,
}

#[derive(Debug, Subcommand)]
pub enum MonitorsCommand {
    List {
        #[arg(long)]
        active: Option<bool>,
        #[arg(long, default_value_t = 1)]
        page: u64,
        #[arg(long, default_value_t = 50)]
        limit: u64,
        #[arg(long)]
        all: bool,
    },
    Get {
        monitor_id: uuid::Uuid,
    },
    Create {
        #[arg(long)]
        program_id: String,
        #[arg(long)]
        name: Option<String>,
        #[arg(long, value_enum, default_value_t = Cluster::Mainnet)]
        cluster: Cluster,
        #[arg(long)]
        rpc_url: Option<String>,
    },
    Update {
        monitor_id: uuid::Uuid,
        #[arg(long)]
        name: Option<String>,
        #[arg(long)]
        active: Option<bool>,
    },
    Pause {
        monitor_id: uuid::Uuid,
    },
    Resume {
        monitor_id: uuid::Uuid,
    },
    AlertRules {
        monitor_id: uuid::Uuid,
    },
    Delete {
        monitor_id: uuid::Uuid,
        #[arg(long)]
        yes: bool,
    },
}
