use super::{common, Runtime};
use crate::{
    cli::{GlobalArgs, OutputFormat, ScansCommand},
    client::ApiClient,
    error::CliError,
    models::{
        FindingListResponse, ProjectListResponse, PublicLink, Scan, ScanFindingStatus,
        ScanFindingStatusListResponse, ScanListResponse, ScanStats, TrendResponse,
    },
    output::Printer,
    wait,
};
use futures_util::StreamExt;
use std::{collections::HashSet, io::Write, path::PathBuf};

pub async fn run(global: GlobalArgs, command: ScansCommand) -> Result<(), CliError> {
    let runtime = Runtime::load(global)?;
    let client = runtime.client()?;
    let printer = Printer::new(runtime.output, runtime.global.quiet);
    match command {
        ScansCommand::Create {
            name,
            target,
            no_dependencies,
            wait: should_wait,
            wait_options,
        } => {
            if !should_wait
                && (wait_options.fail_on_severity.is_some()
                    || wait_options.fail_on_score_below.is_some())
            {
                return Err(CliError::usage(
                    "quality-gate options require --wait so they can be evaluated",
                ));
            }
            let name = common::validate_name(&name)?;
            let mut body = common::target_body(&target, Some(!no_dependencies))?;
            body["name"] = serde_json::Value::String(name);
            let scan: Scan = client.post("/scans", body).await?;
            let scan = if should_wait {
                wait::wait_for_scan(
                    &client,
                    &scan.id,
                    &wait_options,
                    runtime.output,
                    runtime.global.quiet,
                )
                .await?
            } else {
                scan
            };
            print_scan(&printer, &scan)?;
            if should_wait {
                wait::evaluate_terminal(&scan, &wait_options)?;
            }
            Ok(())
        }
        ScansCommand::List {
            status,
            search,
            project,
            sort,
            page,
            limit,
            all,
        } => {
            common::validate_all_pagination(page, limit, all)?;
            let mut query = vec![
                ("page".to_string(), page.to_string()),
                ("limit".to_string(), limit.to_string()),
                ("sort".to_string(), sort.as_str().to_string()),
            ];
            if let Some(status) = status {
                query.push(("status".to_string(), format!("{status:?}").to_lowercase()));
            }
            if let Some(search) = search.filter(|value| !value.trim().is_empty()) {
                query.push(("search".to_string(), search));
            }
            if let Some(project) = project.filter(|value| !value.trim().is_empty()) {
                query.push(("project".to_string(), project));
            }
            let mut response: ScanListResponse = client.get("/scans", &query).await?;
            if all {
                let mut scans = Vec::new();
                let mut seen = HashSet::new();
                let original_total = response.total;
                loop {
                    common::check_page(
                        page_number(&query)?,
                        response.page,
                        response.scans.iter().map(|scan| scan.id.clone()),
                        &mut seen,
                        response.scans.len(),
                        original_total,
                    )?;
                    scans.extend(response.scans);
                    if scans.len() as u64 >= original_total {
                        break;
                    }
                    let next_page = response
                        .page
                        .checked_add(1)
                        .ok_or_else(|| CliError::usage("page number overflow"))?;
                    set_page(&mut query, next_page);
                    response = client.get("/scans", &query).await?;
                }
                response.scans = scans;
                response.total = original_total;
            }
            print_scans(&printer, &response)
        }
        ScansCommand::Projects => {
            let projects: ProjectListResponse = client.get("/scans/projects", &[]).await?;
            print_json_table(&printer, &projects)
        }
        ScansCommand::Stats { from, to, project } => {
            let query = optional_query(&[("from", from), ("to", to), ("project", project)]);
            let stats: ScanStats = client.get("/scans/stats", &query).await?;
            print_json_table(&printer, &stats)
        }
        ScansCommand::Trends {
            granularity,
            from,
            to,
            project,
        } => {
            let mut query = vec![("granularity".to_string(), granularity.as_str().to_string())];
            query.extend(optional_query(&[
                ("from", from),
                ("to", to),
                ("project", project),
            ]));
            let trends: TrendResponse = client.get("/scans/trends", &query).await?;
            printer.print_list(&trends, &trends.data, || {
                let mut table = Printer::table();
                table.set_header([
                    "Period",
                    "Scans",
                    "Findings",
                    "Critical",
                    "High",
                    "Medium",
                    "Low",
                    "Info",
                    "Average score",
                ]);
                for point in &trends.data {
                    table.add_row([
                        point.period.clone(),
                        point.scans.to_string(),
                        point.findings.to_string(),
                        point.critical.to_string(),
                        point.high.to_string(),
                        point.medium.to_string(),
                        point.low.to_string(),
                        point.info.to_string(),
                        format!("{:.2}", point.avg_score),
                    ]);
                }
                table
            })
        }
        ScansCommand::BulkDelete { scan_ids, yes } => {
            if scan_ids.len() > 100 {
                return Err(CliError::usage(
                    "bulk deletion accepts at most 100 scan IDs",
                ));
            }
            common::confirm(
                &runtime,
                yes,
                &format!("Delete {} scan(s) and their reports?", scan_ids.len()),
            )?;
            client
                .post_empty("/scans/bulk-delete", serde_json::json!({"ids": scan_ids}))
                .await?;
            printer.message(format!("Deleted {} scan(s).", scan_ids.len()));
            Ok(())
        }
        ScansCommand::Share {
            scan_id,
            expires_in_hours,
        } => {
            if expires_in_hours.is_some_and(|hours| hours <= 0) {
                return Err(CliError::usage(
                    "--expires-in-hours must be greater than zero",
                ));
            }
            let link: PublicLink = client
                .post(
                    &format!("/scans/{scan_id}/share"),
                    serde_json::json!({"expires_in_hours": expires_in_hours}),
                )
                .await?;
            print_public_link(&printer, &link)
        }
        ScansCommand::ShareGet { scan_id } => {
            let link: PublicLink = client.get(&format!("/scans/{scan_id}/share"), &[]).await?;
            print_public_link(&printer, &link)
        }
        ScansCommand::Unshare { scan_id, yes } => {
            common::confirm(
                &runtime,
                yes,
                &format!("Revoke the public link for scan {scan_id}?"),
            )?;
            client.delete(&format!("/scans/{scan_id}/share")).await?;
            printer.message(format!("Revoked public link for scan {scan_id}."));
            Ok(())
        }
        ScansCommand::Statuses { scan_id } => {
            let statuses: ScanFindingStatusListResponse = client
                .get(&format!("/scans/{scan_id}/statuses"), &[])
                .await?;
            printer.print_list(&statuses, &statuses.statuses, || {
                let mut table = Printer::table();
                table.set_header(["Finding", "Status", "Note", "Updated"]);
                for status in &statuses.statuses {
                    table.add_row([
                        status.finding_id.clone(),
                        status.status.clone(),
                        status.note.clone().unwrap_or_else(|| "-".to_string()),
                        status.updated_at.clone(),
                    ]);
                }
                table
            })
        }
        ScansCommand::SetFindingStatus {
            scan_id,
            finding_id,
            status,
            note,
        } => {
            if !status.supports_legacy_update() {
                return Err(CliError::usage(
                    "accepted-risk and review-required are managed with 'findings review'",
                ));
            }
            let updated: ScanFindingStatus = client
                .put(
                    &format!("/scans/{scan_id}/statuses/{finding_id}"),
                    serde_json::json!({"status": status.as_str(), "note": note}),
                )
                .await?;
            print_json_table(&printer, &updated)
        }
        ScansCommand::ClearFindingStatus {
            scan_id,
            finding_id,
            yes,
        } => {
            common::confirm(
                &runtime,
                yes,
                &format!("Clear status override for finding '{finding_id}'?"),
            )?;
            client
                .delete(&format!("/scans/{scan_id}/statuses/{finding_id}"))
                .await?;
            printer.message("Cleared finding status override.");
            Ok(())
        }
        ScansCommand::Get { scan_id } => {
            let scan: Scan = client.get(&format!("/scans/{scan_id}"), &[]).await?;
            print_scan(&printer, &scan)
        }
        ScansCommand::Wait { scan_id, options } => {
            let scan = wait::wait_for_scan(
                &client,
                &scan_id.to_string(),
                &options,
                runtime.output,
                runtime.global.quiet,
            )
            .await?;
            print_scan(&printer, &scan)?;
            wait::evaluate_terminal(&scan, &options)
        }
        ScansCommand::Report { scan_id } => {
            let report: serde_json::Value =
                client.get(&format!("/scans/{scan_id}/report"), &[]).await?;
            let display = serde_json::to_string_pretty(&report)?;
            printer.print(&report, || {
                let mut table = Printer::table();
                table.add_row([display]);
                table
            })
        }
        ScansCommand::Findings { scan_id } => {
            let findings: FindingListResponse = client
                .get(&format!("/scans/{scan_id}/project-findings"), &[])
                .await?;
            super::findings::print_findings(&printer, &findings)
        }
        ScansCommand::Export {
            scan_id,
            format,
            to,
            force,
        } => {
            export(
                &runtime,
                &client,
                &printer,
                &scan_id.to_string(),
                format,
                to,
                force,
            )
            .await
        }
        ScansCommand::Rerun {
            scan_id,
            wait: should_wait,
            wait_options,
        } => {
            if !should_wait
                && (wait_options.fail_on_severity.is_some()
                    || wait_options.fail_on_score_below.is_some())
            {
                return Err(CliError::usage("quality-gate options require --wait"));
            }
            let scan: Scan = client
                .post(
                    &format!("/scans/{scan_id}/retrigger"),
                    serde_json::json!({}),
                )
                .await?;
            let scan = if should_wait {
                wait::wait_for_scan(
                    &client,
                    &scan.id,
                    &wait_options,
                    runtime.output,
                    runtime.global.quiet,
                )
                .await?
            } else {
                scan
            };
            print_scan(&printer, &scan)?;
            if should_wait {
                wait::evaluate_terminal(&scan, &wait_options)?;
            }
            Ok(())
        }
        ScansCommand::Delete { scan_id, yes } => {
            let scan: Scan = client.get(&format!("/scans/{scan_id}"), &[]).await?;
            common::confirm(
                &runtime,
                yes,
                &format!("Delete scan '{}' ({}) and its report?", scan.name, scan.id),
            )?;
            client.delete(&format!("/scans/{scan_id}")).await?;
            printer.message(format!("Deleted scan {scan_id}."));
            Ok(())
        }
    }
}

fn optional_query(values: &[(&str, Option<String>)]) -> Vec<(String, String)> {
    values
        .iter()
        .filter_map(|(key, value)| {
            value
                .as_ref()
                .map(|value| value.trim())
                .filter(|value| !value.is_empty())
                .map(|value| ((*key).to_string(), value.to_string()))
        })
        .collect()
}

fn print_json_table<T: serde::Serialize>(printer: &Printer, value: &T) -> Result<(), CliError> {
    let display = serde_json::to_string_pretty(value)?;
    printer.print(value, || {
        let mut table = Printer::table();
        table.add_row([display]);
        table
    })
}

fn print_public_link(printer: &Printer, link: &PublicLink) -> Result<(), CliError> {
    let display = link.clone();
    printer.print(link, || {
        let mut table = Printer::table();
        table.set_header(["Field", "Value"]);
        table.add_row(["ID", &display.id]);
        table.add_row(["Scan", &display.scan_id]);
        table.add_row(["URL", &display.url]);
        table.add_row(["Expires", display.expires_at.as_deref().unwrap_or("never")]);
        table
    })
}

pub fn print_scan(printer: &Printer, scan: &Scan) -> Result<(), CliError> {
    let display = scan.clone();
    printer.print(scan, || {
        let mut table = Printer::table();
        table.set_header(["Field", "Value"]);
        table.add_row(["ID", &display.id]);
        table.add_row(["Name", &display.name]);
        table.add_row(["Status", &display.status]);
        table.add_row(["Progress", &format!("{}%", display.progress)]);
        table.add_row(["Target", display.target()]);
        table.add_row(["Branch", display.branch.as_deref().unwrap_or("-")]);
        table.add_row([
            "Score",
            &display
                .score
                .map_or_else(|| "-".to_string(), |score| score.to_string()),
        ]);
        table.add_row(["Findings", &display.findings.total().to_string()]);
        if let Some(reason) = display.failure_reason {
            table.add_row(["Failure", &reason]);
        }
        table
    })
}

fn print_scans(printer: &Printer, response: &ScanListResponse) -> Result<(), CliError> {
    let display = response.scans.clone();
    printer.print_list(response, &response.scans, || {
        let mut table = Printer::table();
        table.set_header([
            "ID", "Name", "Status", "Score", "Critical", "High", "Findings", "Created",
        ]);
        for scan in display {
            table.add_row([
                scan.id,
                scan.name,
                scan.status,
                scan.score
                    .map_or_else(|| "-".to_string(), |score| score.to_string()),
                scan.findings.critical.to_string(),
                scan.findings.high.to_string(),
                scan.findings.total().to_string(),
                scan.created_at,
            ]);
        }
        table
    })
}

async fn export(
    runtime: &Runtime,
    client: &ApiClient,
    printer: &Printer,
    scan_id: &str,
    format: crate::cli::ExportFormat,
    to: Option<String>,
    force: bool,
) -> Result<(), CliError> {
    if to.as_deref() != Some("-") {
        let candidate = PathBuf::from(
            to.clone()
                .unwrap_or_else(|| format!("scan-{scan_id}.{}", format.extension())),
        );
        if candidate.exists() && !force {
            return Err(CliError::usage(format!(
                "{} already exists; use --force to overwrite it",
                candidate.display()
            )));
        }
    }
    let response = client
        .download(
            &format!("/scans/{scan_id}/export"),
            &[("format".to_string(), format.as_str().to_string())],
        )
        .await?;
    if response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.contains("text/html"))
    {
        return Err(CliError::operational(
            "export returned HTML instead of report data",
        ));
    }

    if to.as_deref() == Some("-") {
        let mut stream = response.bytes_stream();
        let mut stdout = std::io::stdout().lock();
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.map_err(|error| {
                CliError::operational(format!("export download failed: {error}"))
            })?;
            stdout.write_all(&chunk)?;
        }
        stdout.flush()?;
        return Ok(());
    }

    let path =
        PathBuf::from(to.unwrap_or_else(|| format!("scan-{scan_id}.{}", format.extension())));
    if path.exists() && !force {
        return Err(CliError::usage(format!(
            "{} already exists; use --force to overwrite it",
            path.display()
        )));
    }
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| std::path::Path::new("."));
    if !parent.is_dir() {
        return Err(CliError::operational(format!(
            "output directory {} does not exist",
            parent.display()
        )));
    }
    let mut temporary = tempfile::NamedTempFile::new_in(parent)?;
    let mut stream = response.bytes_stream();
    loop {
        let next = tokio::select! {
            chunk = stream.next() => chunk,
            _ = tokio::signal::ctrl_c() => return Err(CliError::Interrupted),
        };
        match next {
            Some(chunk) => {
                let chunk = chunk.map_err(|error| {
                    CliError::operational(format!("export download failed: {error}"))
                })?;
                temporary.write_all(&chunk)?;
            }
            None => break,
        }
    }
    temporary.flush()?;
    if force {
        temporary
            .persist(&path)
            .map_err(|error| CliError::operational(error.error.to_string()))?;
    } else {
        temporary
            .persist_noclobber(&path)
            .map_err(|error| CliError::operational(error.error.to_string()))?;
    }
    if !matches!(runtime.output, OutputFormat::Jsonl) {
        printer.message(format!("Exported {}.", path.display()));
    }
    Ok(())
}

fn page_number(query: &[(String, String)]) -> Result<u64, CliError> {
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
