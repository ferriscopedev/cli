use super::{common, Runtime};
use crate::{cli::GlobalArgs, error::CliError, output::Printer};
use clap::{Subcommand, ValueEnum};

#[derive(Debug, Subcommand)]
pub enum RepositoriesCommand {
    List {
        #[arg(long, default_value_t = 1)]
        page: u64,
        #[arg(long, default_value_t = 50)]
        limit: u64,
        #[arg(long)]
        search: Option<String>,
        #[arg(long)]
        status: Option<String>,
    },
    Update {
        repository_id: uuid::Uuid,
        #[arg(long)]
        active: Option<bool>,
        #[arg(long)]
        scan_on_push: Option<bool>,
        #[arg(long)]
        pr_gate_enabled: Option<bool>,
        #[arg(long)]
        pr_gate_threshold: Option<String>,
        #[arg(long)]
        branch_filter: Option<String>,
        #[arg(long, value_delimiter = ',')]
        push_branches: Option<Vec<String>>,
        #[arg(long, value_delimiter = ',')]
        base_branches: Option<Vec<String>>,
    },
    Delete {
        repository_id: uuid::Uuid,
        #[arg(long)]
        yes: bool,
    },
    Sync {
        repository_id: uuid::Uuid,
    },
    PrScans {
        repository_id: uuid::Uuid,
    },
    BranchScans {
        repository_id: uuid::Uuid,
    },
    Branches {
        repository_id: uuid::Uuid,
    },
    GithubRepos,
    GithubOrgs,
    GithubUsers {
        #[arg(long)]
        project_key: String,
    },
    Verify {
        #[arg(long)]
        repo: String,
    },
    Discover,
}

#[derive(Debug, Subcommand)]
pub enum NotificationsCommand {
    List {
        #[arg(long)]
        unread_only: bool,
        #[arg(long, default_value_t = 1)]
        page: u64,
        #[arg(long, default_value_t = 50)]
        limit: u64,
    },
    UnreadCount,
    Get {
        notification_id: uuid::Uuid,
    },
    Read {
        notification_id: uuid::Uuid,
    },
    ReadAll,
    Delete {
        notification_id: uuid::Uuid,
        #[arg(long)]
        yes: bool,
    },
}

#[derive(Debug, Subcommand)]
pub enum WebhooksCommand {
    List,
    Create {
        #[arg(long)]
        url: String,
        #[arg(long)]
        secret: String,
    },
    Update {
        webhook_id: uuid::Uuid,
        #[arg(long)]
        url: Option<String>,
        #[arg(long)]
        active: Option<bool>,
    },
    Deliveries {
        webhook_id: uuid::Uuid,
    },
    Delete {
        webhook_id: uuid::Uuid,
        #[arg(long)]
        yes: bool,
    },
}

#[derive(Debug, Subcommand)]
pub enum AlertRulesCommand {
    List,
    Create {
        #[arg(long)]
        name: String,
        #[arg(long, value_delimiter = ',', required = true)]
        event_types: Vec<String>,
        #[arg(long, value_parser = parse_json)]
        channels: serde_json::Value,
        #[arg(long, value_parser = parse_json)]
        filters: Option<serde_json::Value>,
        #[arg(long, value_parser = parse_json)]
        detection_configs: Option<serde_json::Value>,
    },
    Update {
        rule_id: uuid::Uuid,
        #[arg(long)]
        name: Option<String>,
        #[arg(long, value_delimiter = ',')]
        event_types: Option<Vec<String>>,
        #[arg(long, value_parser = parse_json)]
        channels: Option<serde_json::Value>,
        #[arg(long, value_parser = parse_json)]
        filters: Option<serde_json::Value>,
        #[arg(long, value_parser = parse_json)]
        detection_configs: Option<serde_json::Value>,
        #[arg(long)]
        active: Option<bool>,
    },
    Delete {
        rule_id: uuid::Uuid,
        #[arg(long)]
        yes: bool,
    },
}

#[derive(Debug, Subcommand)]
pub enum AlertGroupsCommand {
    List,
    Create {
        #[arg(long)]
        name: String,
        #[arg(long, value_delimiter = ',', required = true)]
        emails: Vec<String>,
    },
    Update {
        group_id: uuid::Uuid,
        #[arg(long)]
        name: Option<String>,
        #[arg(long, value_delimiter = ',')]
        emails: Option<Vec<String>>,
    },
    Delete {
        group_id: uuid::Uuid,
        #[arg(long)]
        yes: bool,
    },
}

#[derive(Debug, Subcommand)]
pub enum IntegrationsCommand {
    List,
    Sync,
    Delete {
        integration_id: uuid::Uuid,
        #[arg(long)]
        yes: bool,
    },
    SlackShow,
    SlackDisconnect {
        #[arg(long)]
        yes: bool,
    },
    SlackChannels,
    SlackUsers,
    SlackUserGroups,
    DiscordShow,
    DiscordCreate {
        #[arg(long)]
        webhook_url: String,
    },
    DiscordDisconnect {
        #[arg(long)]
        yes: bool,
    },
    JiraShow,
    JiraUpdate {
        #[arg(long)]
        default_project_key: String,
    },
    JiraDisconnect {
        #[arg(long)]
        yes: bool,
    },
    JiraProjects,
    JiraIssueTypes {
        #[arg(long)]
        project_key: String,
    },
    JiraPriorities,
    JiraUsers {
        #[arg(long)]
        project_key: String,
    },
    LinearShow,
    LinearUpdate {
        #[arg(long)]
        default_team_id: String,
    },
    LinearDisconnect {
        #[arg(long)]
        yes: bool,
    },
    LinearTeams,
    LinearUsers,
}

#[derive(Debug, Subcommand)]
pub enum RpcCommand {
    Validate {
        #[arg(long)]
        rpc_url: String,
    },
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum FeedbackCategory {
    Bug,
    Feature,
    General,
}

impl FeedbackCategory {
    fn as_str(self) -> &'static str {
        match self {
            Self::Bug => "bug",
            Self::Feature => "feature",
            Self::General => "general",
        }
    }
}

#[derive(Debug, Subcommand)]
pub enum UserCommand {
    Show,
    Get {
        user_id: uuid::Uuid,
    },
    Update {
        #[arg(long)]
        username: Option<String>,
        #[arg(long)]
        firstname: Option<String>,
        #[arg(long)]
        lastname: Option<String>,
        #[arg(long)]
        email: Option<String>,
        #[arg(long)]
        job_title: Option<String>,
        #[arg(long)]
        company: Option<String>,
        #[arg(long)]
        use_case: Option<String>,
    },
    CheckUsername {
        username: String,
    },
    UploadAvatar {
        path: std::path::PathBuf,
    },
}

#[derive(Debug, Subcommand)]
pub enum FeedbackCommand {
    Submit {
        #[arg(long, value_parser = clap::value_parser!(i16).range(1..=5))]
        rating: i16,
        #[arg(long, value_enum)]
        category: FeedbackCategory,
        #[arg(long)]
        message: String,
        #[arg(long)]
        page_url: Option<String>,
    },
}

pub async fn run_repositories(
    global: GlobalArgs,
    command: RepositoriesCommand,
) -> Result<(), CliError> {
    let runtime = Runtime::load(global)?;
    let client = runtime.client()?;
    let printer = Printer::new(runtime.output, runtime.global.quiet);
    match command {
        RepositoriesCommand::List {
            page,
            limit,
            search,
            status,
        } => {
            common::validate_pagination(page, limit)?;
            let mut query = vec![
                ("page".to_string(), page.to_string()),
                ("limit".to_string(), limit.to_string()),
            ];
            if let Some(search) = search {
                query.push(("search".to_string(), search));
            }
            if let Some(status) = status {
                query.push(("status".to_string(), status));
            }
            get_query(&client, &printer, "/github/repositories", &query).await
        }
        RepositoriesCommand::Update {
            repository_id,
            active,
            scan_on_push,
            pr_gate_enabled,
            pr_gate_threshold,
            branch_filter,
            push_branches,
            base_branches,
        } => {
            if active.is_none()
                && scan_on_push.is_none()
                && pr_gate_enabled.is_none()
                && pr_gate_threshold.is_none()
                && branch_filter.is_none()
                && push_branches.is_none()
                && base_branches.is_none()
            {
                return Err(CliError::usage(
                    "provide at least one repository field to update",
                ));
            }
            put(
                &client,
                &printer,
                &format!("/github/repositories/{repository_id}"),
                serde_json::json!({
                    "is_active": active,
                    "scan_on_push": scan_on_push,
                    "pr_gate_enabled": pr_gate_enabled,
                    "pr_gate_threshold": pr_gate_threshold,
                    "branch_filter": branch_filter,
                    "push_branches": push_branches,
                    "base_branches": base_branches,
                }),
            )
            .await
        }
        RepositoriesCommand::Delete { repository_id, yes } => {
            common::confirm(
                &runtime,
                yes,
                "Delete this repository monitor and its scan history links?",
            )?;
            client
                .delete(&format!("/github/repositories/{repository_id}"))
                .await?;
            printer.message("Deleted repository monitor.");
            Ok(())
        }
        RepositoriesCommand::Sync { repository_id } => {
            client
                .post_empty(
                    &format!("/github/repositories/{repository_id}/sync"),
                    serde_json::json!({}),
                )
                .await?;
            printer.message("Repository synchronization started.");
            Ok(())
        }
        RepositoriesCommand::PrScans { repository_id } => {
            get(
                &client,
                &printer,
                &format!("/github/repositories/{repository_id}/pr-scans"),
            )
            .await
        }
        RepositoriesCommand::BranchScans { repository_id } => {
            get(
                &client,
                &printer,
                &format!("/github/repositories/{repository_id}/branch-scans"),
            )
            .await
        }
        RepositoriesCommand::Branches { repository_id } => {
            get(
                &client,
                &printer,
                &format!("/github/repositories/{repository_id}/branches"),
            )
            .await
        }
        RepositoriesCommand::GithubRepos => get(&client, &printer, "/github/repos").await,
        RepositoriesCommand::GithubOrgs => get(&client, &printer, "/github/orgs").await,
        RepositoriesCommand::GithubUsers { project_key } => {
            get_query(
                &client,
                &printer,
                "/github/users",
                &[("project_key".to_string(), project_key)],
            )
            .await
        }
        RepositoriesCommand::Verify { repo } => {
            post(
                &client,
                &printer,
                "/github/verify-repo",
                serde_json::json!({"repo_url": repo}),
            )
            .await
        }
        RepositoriesCommand::Discover => {
            post(
                &client,
                &printer,
                "/github/app/discover",
                serde_json::json!({}),
            )
            .await
        }
    }
}

pub async fn run_notifications(
    global: GlobalArgs,
    command: NotificationsCommand,
) -> Result<(), CliError> {
    let runtime = Runtime::load(global)?;
    let client = runtime.client()?;
    let printer = Printer::new(runtime.output, runtime.global.quiet);
    match command {
        NotificationsCommand::List {
            unread_only,
            page,
            limit,
        } => {
            common::validate_pagination(page, limit)?;
            get_query(
                &client,
                &printer,
                "/notifications",
                &[
                    ("unread_only".to_string(), unread_only.to_string()),
                    ("page".to_string(), page.to_string()),
                    ("limit".to_string(), limit.to_string()),
                ],
            )
            .await
        }
        NotificationsCommand::UnreadCount => {
            get(&client, &printer, "/notifications/unread-count").await
        }
        NotificationsCommand::Get { notification_id } => {
            get(
                &client,
                &printer,
                &format!("/notifications/{notification_id}"),
            )
            .await
        }
        NotificationsCommand::Read { notification_id } => {
            client
                .put_empty(
                    &format!("/notifications/{notification_id}/read"),
                    serde_json::json!({}),
                )
                .await?;
            printer.message("Marked notification as read.");
            Ok(())
        }
        NotificationsCommand::ReadAll => {
            client
                .put_empty("/notifications/read-all", serde_json::json!({}))
                .await?;
            printer.message("Marked all notifications as read.");
            Ok(())
        }
        NotificationsCommand::Delete {
            notification_id,
            yes,
        } => {
            common::confirm(&runtime, yes, "Delete this notification?")?;
            client
                .delete(&format!("/notifications/{notification_id}"))
                .await?;
            printer.message("Deleted notification.");
            Ok(())
        }
    }
}

pub async fn run_webhooks(global: GlobalArgs, command: WebhooksCommand) -> Result<(), CliError> {
    let runtime = Runtime::load(global)?;
    let client = runtime.client()?;
    let printer = Printer::new(runtime.output, runtime.global.quiet);
    match command {
        WebhooksCommand::List => get(&client, &printer, "/webhooks").await,
        WebhooksCommand::Create { url, secret } => {
            post(
                &client,
                &printer,
                "/webhooks",
                serde_json::json!({"url": url, "secret": secret}),
            )
            .await
        }
        WebhooksCommand::Update {
            webhook_id,
            url,
            active,
        } => {
            if url.is_none() && active.is_none() {
                return Err(CliError::usage("provide --url or --active"));
            }
            put(
                &client,
                &printer,
                &format!("/webhooks/{webhook_id}"),
                serde_json::json!({"url": url, "active": active}),
            )
            .await
        }
        WebhooksCommand::Deliveries { webhook_id } => {
            get(
                &client,
                &printer,
                &format!("/webhooks/{webhook_id}/deliveries"),
            )
            .await
        }
        WebhooksCommand::Delete { webhook_id, yes } => {
            common::confirm(&runtime, yes, "Delete this webhook?")?;
            client.delete(&format!("/webhooks/{webhook_id}")).await?;
            printer.message("Deleted webhook.");
            Ok(())
        }
    }
}

pub async fn run_alert_rules(
    global: GlobalArgs,
    command: AlertRulesCommand,
) -> Result<(), CliError> {
    let runtime = Runtime::load(global)?;
    let client = runtime.client()?;
    let printer = Printer::new(runtime.output, runtime.global.quiet);
    match command {
        AlertRulesCommand::List => get(&client, &printer, "/alert-rules").await,
        AlertRulesCommand::Create {
            name,
            event_types,
            channels,
            filters,
            detection_configs,
        } => {
            let mut body = serde_json::json!({"name": common::validate_name(&name)?, "event_types": event_types, "channels": channels, "filters": filters});
            if let Some(detection_configs) = detection_configs {
                body["detection_configs"] = detection_configs;
            }
            post(&client, &printer, "/alert-rules", body).await
        }
        AlertRulesCommand::Update {
            rule_id,
            name,
            event_types,
            channels,
            filters,
            detection_configs,
            active,
        } => {
            let name = name.map(|name| common::validate_name(&name)).transpose()?;
            if name.is_none()
                && event_types.is_none()
                && channels.is_none()
                && filters.is_none()
                && detection_configs.is_none()
                && active.is_none()
            {
                return Err(CliError::usage(
                    "provide at least one alert rule field to update",
                ));
            }
            let mut body = serde_json::json!({"name": name, "event_types": event_types, "channels": channels, "filters": filters, "active": active});
            if let Some(detection_configs) = detection_configs {
                body["detection_configs"] = detection_configs;
            }
            put(&client, &printer, &format!("/alert-rules/{rule_id}"), body).await
        }
        AlertRulesCommand::Delete { rule_id, yes } => {
            common::confirm(&runtime, yes, "Delete this alert rule?")?;
            client.delete(&format!("/alert-rules/{rule_id}")).await?;
            printer.message("Deleted alert rule.");
            Ok(())
        }
    }
}

pub async fn run_alert_groups(
    global: GlobalArgs,
    command: AlertGroupsCommand,
) -> Result<(), CliError> {
    let runtime = Runtime::load(global)?;
    let client = runtime.client()?;
    let printer = Printer::new(runtime.output, runtime.global.quiet);
    match command {
        AlertGroupsCommand::List => get(&client, &printer, "/alert-groups").await,
        AlertGroupsCommand::Create { name, emails } => {
            post(
                &client,
                &printer,
                "/alert-groups",
                serde_json::json!({"name": common::validate_name(&name)?, "emails": emails}),
            )
            .await
        }
        AlertGroupsCommand::Update {
            group_id,
            name,
            emails,
        } => {
            let name = name.map(|name| common::validate_name(&name)).transpose()?;
            if name.is_none() && emails.is_none() {
                return Err(CliError::usage("provide --name or --emails"));
            }
            put(
                &client,
                &printer,
                &format!("/alert-groups/{group_id}"),
                serde_json::json!({"name": name, "emails": emails}),
            )
            .await
        }
        AlertGroupsCommand::Delete { group_id, yes } => {
            common::confirm(&runtime, yes, "Delete this alert group?")?;
            client.delete(&format!("/alert-groups/{group_id}")).await?;
            printer.message("Deleted alert group.");
            Ok(())
        }
    }
}

pub async fn run_integrations(
    global: GlobalArgs,
    command: IntegrationsCommand,
) -> Result<(), CliError> {
    let runtime = Runtime::load(global)?;
    let client = runtime.client()?;
    let printer = Printer::new(runtime.output, runtime.global.quiet);
    match command {
        IntegrationsCommand::List => get(&client, &printer, "/integrations").await,
        IntegrationsCommand::Sync => {
            post(
                &client,
                &printer,
                "/integrations/sync",
                serde_json::json!({}),
            )
            .await
        }
        IntegrationsCommand::Delete {
            integration_id,
            yes,
        } => {
            common::confirm(&runtime, yes, "Delete this integration?")?;
            client
                .delete(&format!("/integrations/{integration_id}"))
                .await?;
            printer.message("Deleted integration.");
            Ok(())
        }
        IntegrationsCommand::SlackShow => get(&client, &printer, "/integrations/slack").await,
        IntegrationsCommand::SlackDisconnect { yes } => {
            disconnect(
                &runtime,
                &client,
                &printer,
                "/integrations/slack",
                "Slack",
                yes,
            )
            .await
        }
        IntegrationsCommand::SlackChannels => {
            get(&client, &printer, "/integrations/slack/channels").await
        }
        IntegrationsCommand::SlackUsers => {
            get(&client, &printer, "/integrations/slack/users").await
        }
        IntegrationsCommand::SlackUserGroups => {
            get(&client, &printer, "/integrations/slack/user-groups").await
        }
        IntegrationsCommand::DiscordShow => get(&client, &printer, "/integrations/discord").await,
        IntegrationsCommand::DiscordCreate { webhook_url } => {
            post(
                &client,
                &printer,
                "/integrations/discord",
                serde_json::json!({"webhook_url": webhook_url}),
            )
            .await
        }
        IntegrationsCommand::DiscordDisconnect { yes } => {
            disconnect(
                &runtime,
                &client,
                &printer,
                "/integrations/discord",
                "Discord",
                yes,
            )
            .await
        }
        IntegrationsCommand::JiraShow => get(&client, &printer, "/integrations/jira").await,
        IntegrationsCommand::JiraUpdate {
            default_project_key,
        } => {
            client
                .put_empty(
                    "/integrations/jira",
                    serde_json::json!({"default_project_key": default_project_key}),
                )
                .await?;
            printer.message("Updated Jira integration.");
            Ok(())
        }
        IntegrationsCommand::JiraDisconnect { yes } => {
            disconnect(
                &runtime,
                &client,
                &printer,
                "/integrations/jira",
                "Jira",
                yes,
            )
            .await
        }
        IntegrationsCommand::JiraProjects => {
            get(&client, &printer, "/integrations/jira/projects").await
        }
        IntegrationsCommand::JiraIssueTypes { project_key } => {
            get_query(
                &client,
                &printer,
                "/integrations/jira/issue-types",
                &[("project_key".to_string(), project_key)],
            )
            .await
        }
        IntegrationsCommand::JiraPriorities => {
            get(&client, &printer, "/integrations/jira/priorities").await
        }
        IntegrationsCommand::JiraUsers { project_key } => {
            get_query(
                &client,
                &printer,
                "/integrations/jira/users",
                &[("project_key".to_string(), project_key)],
            )
            .await
        }
        IntegrationsCommand::LinearShow => get(&client, &printer, "/integrations/linear").await,
        IntegrationsCommand::LinearUpdate { default_team_id } => {
            client
                .put_empty(
                    "/integrations/linear",
                    serde_json::json!({"default_team_id": default_team_id}),
                )
                .await?;
            printer.message("Updated Linear integration.");
            Ok(())
        }
        IntegrationsCommand::LinearDisconnect { yes } => {
            disconnect(
                &runtime,
                &client,
                &printer,
                "/integrations/linear",
                "Linear",
                yes,
            )
            .await
        }
        IntegrationsCommand::LinearTeams => {
            get(&client, &printer, "/integrations/linear/teams").await
        }
        IntegrationsCommand::LinearUsers => {
            get(&client, &printer, "/integrations/linear/users").await
        }
    }
}

pub async fn run_rpc(global: GlobalArgs, command: RpcCommand) -> Result<(), CliError> {
    let runtime = Runtime::load(global)?;
    let client = runtime.client()?;
    let printer = Printer::new(runtime.output, runtime.global.quiet);
    match command {
        RpcCommand::Validate { rpc_url } => {
            post(
                &client,
                &printer,
                "/rpc/validate",
                serde_json::json!({"rpc_url": rpc_url}),
            )
            .await
        }
    }
}

pub async fn run_user(global: GlobalArgs, command: UserCommand) -> Result<(), CliError> {
    let runtime = Runtime::load(global)?;
    let client = runtime.client()?;
    let printer = Printer::new(runtime.output, runtime.global.quiet);
    match command {
        UserCommand::Show => get(&client, &printer, "/users/profile").await,
        UserCommand::Get { user_id } => get(&client, &printer, &format!("/users/{user_id}")).await,
        UserCommand::Update {
            username,
            firstname,
            lastname,
            email,
            job_title,
            company,
            use_case,
        } => {
            if username.is_none()
                && firstname.is_none()
                && lastname.is_none()
                && email.is_none()
                && job_title.is_none()
                && company.is_none()
                && use_case.is_none()
            {
                return Err(CliError::usage(
                    "provide at least one profile field to update",
                ));
            }
            put(
                &client,
                &printer,
                "/users/me",
                serde_json::json!({
                    "username": username,
                    "firstname": firstname,
                    "lastname": lastname,
                    "email": email,
                    "job_title": job_title,
                    "company": company,
                    "use_case": use_case,
                }),
            )
            .await
        }
        UserCommand::CheckUsername { username } => {
            get_query(
                &client,
                &printer,
                "/users/check-username",
                &[("username".to_string(), username)],
            )
            .await
        }
        UserCommand::UploadAvatar { path } => {
            let value = client.upload_avatar("/users/avatar", &path).await?;
            print_value(&printer, &value)
        }
    }
}

pub async fn run_feedback(global: GlobalArgs, command: FeedbackCommand) -> Result<(), CliError> {
    let runtime = Runtime::load(global)?;
    let client = runtime.client()?;
    let printer = Printer::new(runtime.output, runtime.global.quiet);
    match command {
        FeedbackCommand::Submit {
            rating,
            category,
            message,
            page_url,
        } => {
            if message.trim().is_empty() || message.chars().count() > 5000 {
                return Err(CliError::usage(
                    "--message must contain between 1 and 5000 characters",
                ));
            }
            post(&client, &printer, "/feedback", serde_json::json!({"rating": rating, "category": category.as_str(), "message": message, "page_url": page_url})).await
        }
    }
}

async fn disconnect(
    runtime: &Runtime,
    client: &crate::client::ApiClient,
    printer: &Printer,
    path: &str,
    name: &str,
    yes: bool,
) -> Result<(), CliError> {
    common::confirm(runtime, yes, &format!("Disconnect {name}?"))?;
    client.delete(path).await?;
    printer.message(format!("Disconnected {name}."));
    Ok(())
}

async fn get(
    client: &crate::client::ApiClient,
    printer: &Printer,
    path: &str,
) -> Result<(), CliError> {
    get_query(client, printer, path, &[]).await
}

async fn get_query(
    client: &crate::client::ApiClient,
    printer: &Printer,
    path: &str,
    query: &[(String, String)],
) -> Result<(), CliError> {
    let value: serde_json::Value = client.get(path, query).await?;
    print_value(printer, &value)
}

async fn post(
    client: &crate::client::ApiClient,
    printer: &Printer,
    path: &str,
    body: serde_json::Value,
) -> Result<(), CliError> {
    let value: serde_json::Value = client.post(path, body).await?;
    print_value(printer, &value)
}

async fn put(
    client: &crate::client::ApiClient,
    printer: &Printer,
    path: &str,
    body: serde_json::Value,
) -> Result<(), CliError> {
    let value: serde_json::Value = client.put(path, body).await?;
    print_value(printer, &value)
}

fn print_value(printer: &Printer, value: &serde_json::Value) -> Result<(), CliError> {
    let display = serde_json::to_string_pretty(value)?;
    printer.print(value, || {
        let mut table = Printer::table();
        table.add_row([display]);
        table
    })
}

fn parse_json(value: &str) -> Result<serde_json::Value, String> {
    serde_json::from_str(value).map_err(|error| format!("invalid JSON: {error}"))
}
