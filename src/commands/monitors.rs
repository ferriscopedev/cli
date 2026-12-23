use super::{common, Runtime};
use crate::{
    cli::{GlobalArgs, MonitorsCommand},
    error::CliError,
    models::{Monitor, MonitorListResponse},
    output::Printer,
};
use std::collections::HashSet;

pub async fn run(global: GlobalArgs, command: MonitorsCommand) -> Result<(), CliError> {
    let runtime = Runtime::load(global)?;
    let client = runtime.client()?;
    let printer = Printer::new(runtime.output, runtime.global.quiet);
    match command {
        MonitorsCommand::List {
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
            let mut response: MonitorListResponse =
                client.get("/monitored-programs", &query).await?;
            if all {
                let total = response.total;
                let mut programs = Vec::new();
                let mut seen = HashSet::new();
                loop {
                    let current_page = current_page(&query)?;
                    common::check_page(
                        current_page,
                        response.page,
                        response.programs.iter().map(|program| program.id.clone()),
                        &mut seen,
                        response.programs.len(),
                        total,
                    )?;
                    programs.extend(response.programs);
                    if programs.len() as u64 >= total {
                        break;
                    }
                    set_page(&mut query, response.page + 1);
                    response = client.get("/monitored-programs", &query).await?;
                }
                response.programs = programs;
                response.total = total;
            }
            print_monitors(&printer, &response)
        }
        MonitorsCommand::Get { monitor_id } => {
            let monitor: Monitor = client
                .get(&format!("/monitored-programs/{monitor_id}"), &[])
                .await?;
            print_monitor(&printer, &monitor)
        }
        MonitorsCommand::Create {
            program_id,
            name,
            cluster,
            rpc_url,
        } => {
            common::validate_program_id(&program_id)?;
            let rpc_url = common::resolve_rpc_url(cluster, rpc_url.as_deref())?;
            let name = name.map(|name| common::validate_name(&name)).transpose()?;
            let monitor: Monitor = client
                .post(
                    "/monitored-programs",
                    serde_json::json!({
                        "program_id": program_id.trim(),
                        "name": name,
                        "cluster": cluster.as_str(),
                        "rpc_url": rpc_url,
                    }),
                )
                .await?;
            print_monitor(&printer, &monitor)
        }
        MonitorsCommand::Update {
            monitor_id,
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
            let monitor: Monitor = client
                .put(
                    &format!("/monitored-programs/{monitor_id}"),
                    serde_json::Value::Object(body),
                )
                .await?;
            print_monitor(&printer, &monitor)
        }
        MonitorsCommand::Pause { monitor_id } => {
            set_active(&client, &printer, monitor_id.to_string(), false).await
        }
        MonitorsCommand::Resume { monitor_id } => {
            set_active(&client, &printer, monitor_id.to_string(), true).await
        }
        MonitorsCommand::AlertRules { monitor_id } => {
            let rules: serde_json::Value = client
                .get(
                    &format!("/monitored-programs/{monitor_id}/alert-rules"),
                    &[],
                )
                .await?;
            print_value(&printer, &rules)
        }
        MonitorsCommand::Delete { monitor_id, yes } => {
            let monitor: Monitor = client
                .get(&format!("/monitored-programs/{monitor_id}"), &[])
                .await?;
            common::confirm(
                &runtime,
                yes,
                &format!(
                    "Stop monitoring and delete '{}' ({})?",
                    monitor.name.as_deref().unwrap_or(&monitor.program_id),
                    monitor.id
                ),
            )?;
            client
                .delete(&format!("/monitored-programs/{monitor_id}"))
                .await?;
            printer.message(format!("Deleted monitor {monitor_id}."));
            Ok(())
        }
    }
}

async fn set_active(
    client: &crate::client::ApiClient,
    printer: &Printer,
    monitor_id: String,
    active: bool,
) -> Result<(), CliError> {
    let monitor: Monitor = client
        .put(
            &format!("/monitored-programs/{monitor_id}"),
            serde_json::json!({"is_active": active}),
        )
        .await?;
    print_monitor(printer, &monitor)
}

fn print_monitor(printer: &Printer, monitor: &Monitor) -> Result<(), CliError> {
    let display = monitor.clone();
    printer.print(monitor, || {
        let mut table = Printer::table();
        table.set_header(["Field", "Value"]);
        table.add_row(["ID", &display.id]);
        table.add_row(["Name", display.name.as_deref().unwrap_or("-")]);
        table.add_row(["Program", &display.program_id]);
        table.add_row(["Cluster", &display.cluster]);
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
        table.add_row(["Failures", &display.failure_count.to_string()]);
        table
    })
}

fn print_monitors(printer: &Printer, response: &MonitorListResponse) -> Result<(), CliError> {
    let display = response.programs.clone();
    printer.print_list(response, &response.programs, || {
        let mut table = Printer::table();
        table.set_header([
            "ID",
            "Name",
            "Program",
            "Cluster",
            "Active",
            "Interval",
            "Next check",
            "Failures",
        ]);
        for monitor in display {
            table.add_row([
                monitor.id,
                monitor.name.unwrap_or_else(|| "-".to_string()),
                monitor.program_id,
                monitor.cluster,
                monitor.is_active.to_string(),
                format!("{}s", monitor.poll_interval_seconds),
                monitor.next_check_at,
                monitor.failure_count.to_string(),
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
