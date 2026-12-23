use super::{common, Runtime};
use crate::{
    cli::{GlobalArgs, SchedulesCommand},
    error::CliError,
    models::{Schedule, ScheduleListResponse},
    output::Printer,
};
use std::collections::HashSet;

pub async fn run(global: GlobalArgs, command: SchedulesCommand) -> Result<(), CliError> {
    let runtime = Runtime::load(global)?;
    let client = runtime.client()?;
    let printer = Printer::new(runtime.output, runtime.global.quiet);
    match command {
        SchedulesCommand::List {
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
            let mut response: ScheduleListResponse = client.get("/scan-schedules", &query).await?;
            if all {
                let total = response.total;
                let mut schedules = Vec::new();
                let mut seen = HashSet::new();
                loop {
                    let current_page = current_page(&query)?;
                    common::check_page(
                        current_page,
                        response.page,
                        response
                            .schedules
                            .iter()
                            .map(|schedule| schedule.id.clone()),
                        &mut seen,
                        response.schedules.len(),
                        total,
                    )?;
                    schedules.extend(response.schedules);
                    if schedules.len() as u64 >= total {
                        break;
                    }
                    set_page(&mut query, response.page + 1);
                    response = client.get("/scan-schedules", &query).await?;
                }
                response.schedules = schedules;
                response.total = total;
            }
            print_schedules(&printer, &response)
        }
        SchedulesCommand::Get { schedule_id } => {
            let schedule: Schedule = client
                .get(&format!("/scan-schedules/{schedule_id}"), &[])
                .await?;
            print_schedule(&printer, &schedule)
        }
        SchedulesCommand::Create {
            name,
            target,
            timing,
        } => {
            let name = common::validate_name(&name)?;
            let cron = common::cron_expression(&timing)?;
            let mut body = common::target_body(&target, None)?;
            body["name"] = serde_json::Value::String(name);
            body["cron_expression"] = serde_json::Value::String(cron);
            let schedule: Schedule = client.post("/scan-schedules", body).await?;
            print_schedule(&printer, &schedule)
        }
        SchedulesCommand::Update {
            schedule_id,
            name,
            cron,
            active,
            repo,
            program_id,
            branch,
            cluster,
            rpc_url,
        } => {
            if name.is_none()
                && cron.is_none()
                && active.is_none()
                && repo.is_none()
                && program_id.is_none()
                && branch.is_none()
                && cluster.is_none()
                && rpc_url.is_none()
            {
                return Err(CliError::usage(
                    "provide at least one schedule field to update",
                ));
            }
            if repo.is_some() && program_id.is_some() {
                return Err(CliError::usage(
                    "provide only one of --repo or --program-id per update",
                ));
            }
            if rpc_url.is_some() && cluster.is_none() {
                return Err(CliError::usage(
                    "--cluster is required when updating --rpc-url",
                ));
            }
            let mut body = serde_json::Map::new();
            if let Some(name) = name {
                body.insert(
                    "name".to_string(),
                    serde_json::Value::String(common::validate_name(&name)?),
                );
            }
            if let Some(cron) = cron {
                common::validate_cron(&cron)?;
                body.insert(
                    "cron_expression".to_string(),
                    serde_json::Value::String(cron),
                );
            }
            if let Some(active) = active {
                body.insert("is_active".to_string(), serde_json::Value::Bool(active));
            }
            if let Some(repo) = repo {
                common::validate_repo_url(&repo)?;
                body.insert(
                    "repo_url".to_string(),
                    serde_json::Value::String(repo.trim().to_string()),
                );
            }
            if let Some(program_id) = program_id {
                common::validate_program_id(&program_id)?;
                body.insert(
                    "program_id".to_string(),
                    serde_json::Value::String(program_id.trim().to_string()),
                );
            }
            if let Some(branch) = branch {
                let branch = branch.trim();
                if branch.is_empty() || branch.len() > 200 {
                    return Err(CliError::usage(
                        "--branch must contain between 1 and 200 bytes",
                    ));
                }
                body.insert(
                    "branch".to_string(),
                    serde_json::Value::String(branch.to_string()),
                );
            }
            if let Some(cluster) = cluster {
                let resolved = common::resolve_rpc_url(cluster, rpc_url.as_deref())?;
                body.insert(
                    "cluster".to_string(),
                    serde_json::Value::String(cluster.as_str().to_string()),
                );
                if let Some(rpc_url) = resolved {
                    body.insert("rpc_url".to_string(), serde_json::Value::String(rpc_url));
                }
            }
            let schedule: Schedule = client
                .put(
                    &format!("/scan-schedules/{schedule_id}"),
                    serde_json::Value::Object(body),
                )
                .await?;
            print_schedule(&printer, &schedule)
        }
        SchedulesCommand::Pause { schedule_id } => {
            set_active(&client, &printer, schedule_id.to_string(), false).await
        }
        SchedulesCommand::Resume { schedule_id } => {
            set_active(&client, &printer, schedule_id.to_string(), true).await
        }
        SchedulesCommand::Delete { schedule_id, yes } => {
            let schedule: Schedule = client
                .get(&format!("/scan-schedules/{schedule_id}"), &[])
                .await?;
            common::confirm(
                &runtime,
                yes,
                &format!("Delete schedule '{}' ({})?", schedule.name, schedule.id),
            )?;
            client
                .delete(&format!("/scan-schedules/{schedule_id}"))
                .await?;
            printer.message(format!("Deleted schedule {schedule_id}."));
            Ok(())
        }
    }
}

async fn set_active(
    client: &crate::client::ApiClient,
    printer: &Printer,
    schedule_id: String,
    active: bool,
) -> Result<(), CliError> {
    let schedule: Schedule = client
        .put(
            &format!("/scan-schedules/{schedule_id}"),
            serde_json::json!({"is_active": active}),
        )
        .await?;
    print_schedule(printer, &schedule)
}

fn print_schedule(printer: &Printer, schedule: &Schedule) -> Result<(), CliError> {
    let display = schedule.clone();
    printer.print(schedule, || {
        let mut table = Printer::table();
        table.set_header(["Field", "Value"]);
        table.add_row(["ID", &display.id]);
        table.add_row(["Name", &display.name]);
        table.add_row(["Target", display.target()]);
        table.add_row(["Branch", display.branch.as_deref().unwrap_or("-")]);
        table.add_row(["Cron", &display.cron_expression]);
        table.add_row(["Timezone", &display.timezone]);
        table.add_row(["Active", &display.is_active.to_string()]);
        table.add_row(["Next run", display.next_run_at.as_deref().unwrap_or("-")]);
        table.add_row(["Last scan", display.last_scan_id.as_deref().unwrap_or("-")]);
        table
    })
}

fn print_schedules(printer: &Printer, response: &ScheduleListResponse) -> Result<(), CliError> {
    let display = response.schedules.clone();
    printer.print_list(response, &response.schedules, || {
        let mut table = Printer::table();
        table.set_header([
            "ID", "Name", "Target", "Cron", "Active", "Next run", "Failures",
        ]);
        for schedule in display {
            let target = schedule.target().to_string();
            table.add_row([
                schedule.id,
                schedule.name,
                target,
                schedule.cron_expression,
                schedule.is_active.to_string(),
                schedule.next_run_at.unwrap_or_else(|| "-".to_string()),
                schedule.failure_count.to_string(),
            ]);
        }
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
