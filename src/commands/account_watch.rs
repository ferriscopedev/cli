use super::{common, Runtime};
use crate::{
    cli::{Cluster, GlobalArgs},
    error::CliError,
    models::{
        AccountPreview, MonitoredAccount, MonitoredAccountEventListResponse,
        MonitoredAccountListResponse,
    },
    output::Printer,
};
use clap::Subcommand;
use std::collections::HashSet;

#[derive(Debug, Subcommand)]
pub enum AccountWatchCommand {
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
        account_id: uuid::Uuid,
    },
    Preview {
        #[arg(long)]
        address: String,
        #[arg(long)]
        name: Option<String>,
        #[arg(long, value_enum, default_value_t = Cluster::Mainnet)]
        cluster: Cluster,
        #[arg(long)]
        rpc_url: Option<String>,
    },
    Create {
        #[arg(long)]
        address: String,
        #[arg(long)]
        name: Option<String>,
        #[arg(long, value_enum, default_value_t = Cluster::Mainnet)]
        cluster: Cluster,
        #[arg(long)]
        rpc_url: Option<String>,
    },
    Update {
        account_id: uuid::Uuid,
        #[arg(long)]
        name: Option<String>,
        #[arg(long)]
        active: Option<bool>,
    },
    Pause {
        account_id: uuid::Uuid,
    },
    Resume {
        account_id: uuid::Uuid,
    },
    Events {
        account_id: uuid::Uuid,
        #[arg(long, default_value_t = 1)]
        page: u64,
        #[arg(long, default_value_t = 20)]
        limit: u64,
        #[arg(long)]
        all: bool,
    },
    AlertRules {
        account_id: uuid::Uuid,
    },
    Delete {
        account_id: uuid::Uuid,
        #[arg(long)]
        yes: bool,
    },
}

pub async fn run(global: GlobalArgs, command: AccountWatchCommand) -> Result<(), CliError> {
    let runtime = Runtime::load(global)?;
    let client = runtime.client()?;
    let printer = Printer::new(runtime.output, runtime.global.quiet);
    match command {
        AccountWatchCommand::List {
            active,
            page,
            limit,
            all,
        } => {
            common::validate_all_pagination(page, limit, all)?;
            let mut query = vec![
                ("page".to_string(), page.to_string()),
                ("limit".to_string(), limit.to_string()),
            ];
            if let Some(active) = active {
                query.push(("active".to_string(), active.to_string()));
            }
            let mut response: MonitoredAccountListResponse =
                client.get("/monitored-accounts", &query).await?;
            if all {
                let total = response.total;
                let mut accounts = Vec::new();
                let mut seen = HashSet::new();
                loop {
                    let current_page = current_page(&query)?;
                    common::check_page(
                        current_page,
                        response.page,
                        response.accounts.iter().map(|account| account.id.clone()),
                        &mut seen,
                        response.accounts.len(),
                        total,
                    )?;
                    accounts.extend(response.accounts);
                    if accounts.len() as u64 >= total {
                        break;
                    }
                    set_page(&mut query, response.page + 1);
                    response = client.get("/monitored-accounts", &query).await?;
                }
                response.accounts = accounts;
                response.total = total;
            }
            print_accounts(&printer, &response)
        }
        AccountWatchCommand::Get { account_id } => {
            let account: MonitoredAccount = client
                .get(&format!("/monitored-accounts/{account_id}"), &[])
                .await?;
            print_account(&printer, &account)
        }
        AccountWatchCommand::Preview {
            address,
            name,
            cluster,
            rpc_url,
        } => {
            let body = target_body(address, name, cluster, rpc_url)?;
            let preview: AccountPreview = client.post("/monitored-accounts/preview", body).await?;
            print_preview(&printer, &preview)
        }
        AccountWatchCommand::Create {
            address,
            name,
            cluster,
            rpc_url,
        } => {
            let body = target_body(address, name, cluster, rpc_url)?;
            let account: MonitoredAccount = client.post("/monitored-accounts", body).await?;
            print_account(&printer, &account)
        }
        AccountWatchCommand::Update {
            account_id,
            name,
            active,
        } => {
            if name.is_none() && active.is_none() {
                return Err(CliError::usage(
                    "provide at least one of --name or --active",
                ));
            }
            let mut body = serde_json::Map::new();
            if let Some(name) = name {
                body.insert(
                    "name".to_string(),
                    serde_json::Value::String(common::validate_name(&name)?),
                );
            }
            if let Some(active) = active {
                body.insert("is_active".to_string(), serde_json::Value::Bool(active));
            }
            let account: MonitoredAccount = client
                .put(
                    &format!("/monitored-accounts/{account_id}"),
                    serde_json::Value::Object(body),
                )
                .await?;
            print_account(&printer, &account)
        }
        AccountWatchCommand::Pause { account_id } => {
            set_active(&client, &printer, account_id, false).await
        }
        AccountWatchCommand::Resume { account_id } => {
            set_active(&client, &printer, account_id, true).await
        }
        AccountWatchCommand::Events {
            account_id,
            page,
            limit,
            all,
        } => {
            common::validate_all_pagination(page, limit, all)?;
            let path = format!("/monitored-accounts/{account_id}/events");
            let mut query = vec![
                ("page".to_string(), page.to_string()),
                ("limit".to_string(), limit.to_string()),
            ];
            let mut response: MonitoredAccountEventListResponse = client.get(&path, &query).await?;
            if all {
                let total = response.total;
                let mut events = Vec::new();
                let mut seen = HashSet::new();
                loop {
                    let current_page = current_page(&query)?;
                    common::check_page(
                        current_page,
                        response.page,
                        response.events.iter().map(|event| event.id.clone()),
                        &mut seen,
                        response.events.len(),
                        total,
                    )?;
                    events.extend(response.events);
                    if events.len() as u64 >= total {
                        break;
                    }
                    set_page(&mut query, response.page + 1);
                    response = client.get(&path, &query).await?;
                }
                response.events = events;
                response.total = total;
            }
            print_events(&printer, &response)
        }
        AccountWatchCommand::AlertRules { account_id } => {
            let rules: serde_json::Value = client
                .get(
                    &format!("/monitored-accounts/{account_id}/alert-rules"),
                    &[],
                )
                .await?;
            print_value(&printer, &rules)
        }
        AccountWatchCommand::Delete { account_id, yes } => {
            let account: MonitoredAccount = client
                .get(&format!("/monitored-accounts/{account_id}"), &[])
                .await?;
            common::confirm(
                &runtime,
                yes,
                &format!(
                    "Stop watching and delete '{}' ({})?",
                    account.name.as_deref().unwrap_or(&account.address),
                    account.id
                ),
            )?;
            client
                .delete(&format!("/monitored-accounts/{account_id}"))
                .await?;
            printer.message(format!("Deleted watched account {account_id}."));
            Ok(())
        }
    }
}

fn target_body(
    address: String,
    name: Option<String>,
    cluster: Cluster,
    rpc_url: Option<String>,
) -> Result<serde_json::Value, CliError> {
    common::validate_account_address(&address)?;
    let rpc_url = common::resolve_rpc_url(cluster, rpc_url.as_deref())?;
    let name = name.map(|name| common::validate_name(&name)).transpose()?;
    Ok(serde_json::json!({
        "address": address.trim(),
        "name": name,
        "cluster": cluster.as_str(),
        "rpc_url": rpc_url,
    }))
}

async fn set_active(
    client: &crate::client::ApiClient,
    printer: &Printer,
    account_id: uuid::Uuid,
    active: bool,
) -> Result<(), CliError> {
    let account: MonitoredAccount = client
        .put(
            &format!("/monitored-accounts/{account_id}"),
            serde_json::json!({"is_active": active}),
        )
        .await?;
    print_account(printer, &account)
}

fn print_preview(printer: &Printer, preview: &AccountPreview) -> Result<(), CliError> {
    printer.print(preview, || {
        let mut table = Printer::table();
        table.set_header(["Field", "Value"]);
        table.add_row(["Address", &preview.address]);
        table.add_row(["Kind", &preview.account_kind]);
        table.add_row(["Owner", &preview.owner]);
        table.add_row(["Lamports", &preview.lamports]);
        table
    })
}

fn print_account(printer: &Printer, account: &MonitoredAccount) -> Result<(), CliError> {
    let display = account.clone();
    printer.print(account, || {
        let mut table = Printer::table();
        table.set_header(["Field", "Value"]);
        table.add_row(["ID", &display.id]);
        table.add_row(["Name", display.name.as_deref().unwrap_or("-")]);
        table.add_row(["Address", &display.address]);
        table.add_row(["Kind", &display.account_kind]);
        table.add_row(["Cluster", &display.cluster]);
        table.add_row(["Owner", &display.last_owner]);
        table.add_row(["Lamports", &display.last_lamports]);
        table.add_row(["Alert rules", &display.alert_rule_count.to_string()]);
        table.add_row(["Active", &display.is_active.to_string()]);
        table.add_row([
            "Poll interval",
            &format!("{} seconds", display.poll_interval_seconds),
        ]);
        table.add_row(["Next check", &display.next_check_at]);
        table.add_row([
            "Last checked",
            display.last_checked_at.as_deref().unwrap_or("-"),
        ]);
        table.add_row([
            "Last changed",
            display.last_changed_at.as_deref().unwrap_or("-"),
        ]);
        table.add_row(["Closed", display.closed_at.as_deref().unwrap_or("-")]);
        table.add_row(["Failures", &display.failure_count.to_string()]);
        table.add_row(["Last error", display.last_error.as_deref().unwrap_or("-")]);
        table
    })
}

fn print_accounts(
    printer: &Printer,
    response: &MonitoredAccountListResponse,
) -> Result<(), CliError> {
    let display = response.accounts.clone();
    printer.print_list(response, &response.accounts, || {
        let mut table = Printer::table();
        table.set_header([
            "ID",
            "Name",
            "Address",
            "Kind",
            "Cluster",
            "Active",
            "Rules",
            "Interval",
            "Next check",
            "Failures",
        ]);
        for account in display {
            table.add_row([
                account.id,
                account.name.unwrap_or_else(|| "-".to_string()),
                account.address,
                account.account_kind,
                account.cluster,
                account.is_active.to_string(),
                account.alert_rule_count.to_string(),
                format!("{}s", account.poll_interval_seconds),
                account.next_check_at,
                account.failure_count.to_string(),
            ]);
        }
        table
    })
}

fn print_events(
    printer: &Printer,
    response: &MonitoredAccountEventListResponse,
) -> Result<(), CliError> {
    let display = response.events.clone();
    printer.print_list(response, &response.events, || {
        let mut table = Printer::table();
        table.set_header(["ID", "Event", "Created", "Payload"]);
        for event in display {
            table.add_row([
                event.id,
                event.event_type,
                event.created_at,
                event.payload.to_string(),
            ]);
        }
        table
    })
}

fn print_value<T: serde::Serialize>(printer: &Printer, value: &T) -> Result<(), CliError> {
    let display = serde_json::to_string_pretty(value)?;
    printer.print(value, || {
        let mut table = Printer::table();
        table.add_row([display]);
        table
    })
}

fn current_page(query: &[(String, String)]) -> Result<u64, CliError> {
    query
        .iter()
        .find(|(key, _)| key == "page")
        .and_then(|(_, value)| value.parse().ok())
        .ok_or_else(|| CliError::operational("internal pagination state is invalid"))
}

fn set_page(query: &mut [(String, String)], page: u64) {
    if let Some((_, value)) = query.iter_mut().find(|(key, _)| key == "page") {
        *value = page.to_string();
    }
}
