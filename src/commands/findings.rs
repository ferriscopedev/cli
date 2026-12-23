use super::{common, Runtime};
use crate::{
    cli::{FindingDisposition, FindingMetadataArgs, FindingsCommand, GlobalArgs},
    error::CliError,
    models::{EvidenceItem, Finding, FindingListResponse},
    output::Printer,
};
use std::collections::HashSet;

pub async fn run(global: GlobalArgs, command: FindingsCommand) -> Result<(), CliError> {
    let runtime = Runtime::load(global)?;
    let client = runtime.client()?;
    let printer = Printer::new(runtime.output, runtime.global.quiet);
    match command {
        FindingsCommand::List {
            project_key,
            status,
            severity,
            category,
            search,
            tab,
            assignee,
            regressed,
            sort_by,
            sort_direction,
            page,
            limit,
            all,
        } => {
            common::validate_all_pagination(page, limit, all)?;
            let mut query = vec![
                ("page".to_string(), page.to_string()),
                ("limit".to_string(), limit.to_string()),
            ];
            push_optional(&mut query, "project_key", project_key);
            if let Some(status) = status {
                query.push(("status".to_string(), status.as_str().to_string()));
            }
            if let Some(severity) = severity {
                query.push(("severity".to_string(), severity.as_str().to_string()));
            }
            push_optional(&mut query, "category", category);
            push_optional(&mut query, "search", search);
            push_optional(&mut query, "tab", tab);
            if let Some(assignee) = assignee {
                query.push(("assignee".to_string(), assignee));
            }
            if let Some(regressed) = regressed {
                query.push(("regressed".to_string(), regressed.to_string()));
            }
            if let Some(sort_by) = sort_by {
                query.push(("sort_by".to_string(), sort_by.as_str().to_string()));
            }
            if let Some(direction) = sort_direction {
                query.push(("sort_direction".to_string(), direction.as_str().to_string()));
            }

            let mut response: FindingListResponse = client.get("/project-findings", &query).await?;
            if all {
                let original_total = response.total;
                let mut findings = Vec::new();
                let mut seen = HashSet::new();
                loop {
                    let current_page = current_page(&query)?;
                    common::check_page(
                        current_page,
                        response.page,
                        response.findings.iter().map(|finding| finding.id.clone()),
                        &mut seen,
                        response.findings.len(),
                        original_total,
                    )?;
                    findings.extend(response.findings);
                    if findings.len() as u64 >= original_total {
                        break;
                    }
                    set_page(&mut query, response.page + 1);
                    response = client.get("/project-findings", &query).await?;
                }
                response.findings = findings;
                response.total = original_total;
            }
            print_findings(&printer, &response)
        }
        FindingsCommand::Summary { filters } => {
            let summary: serde_json::Value = client
                .get("/project-findings/summary", &metadata_query(filters))
                .await?;
            print_value(&printer, &summary)
        }
        FindingsCommand::Categories { filters } => {
            let categories: serde_json::Value = client
                .get("/project-findings/categories", &metadata_query(filters))
                .await?;
            print_value(&printer, &categories)
        }
        FindingsCommand::ProjectKeys { filters } => {
            let projects: serde_json::Value = client
                .get("/project-findings/project-keys", &metadata_query(filters))
                .await?;
            print_value(&printer, &projects)
        }
        FindingsCommand::Review {
            finding_id,
            disposition,
            note,
            reason_code,
            evidence,
            expires_at,
            expected_version,
        } => {
            if expected_version < 0 {
                return Err(CliError::usage("--expected-version cannot be negative"));
            }
            validate_review(disposition, note.as_deref(), reason_code.as_deref())?;
            let evidence = parse_evidence(&evidence)?;
            let expires_at = expires_at
                .map(|value| {
                    chrono::DateTime::parse_from_rfc3339(&value)
                        .map(|date| date.with_timezone(&chrono::Utc))
                        .map_err(|_| CliError::usage("--expires-at must be an RFC 3339 timestamp"))
                })
                .transpose()?;
            if matches!(disposition, FindingDisposition::AcceptedRisk)
                && expires_at.is_none_or(|expiry| expiry <= chrono::Utc::now())
            {
                return Err(CliError::usage(
                    "accepted-risk requires a future --expires-at timestamp",
                ));
            }
            let finding: Finding = client
                .put(
                    &format!("/project-findings/{finding_id}/assessment"),
                    serde_json::json!({
                        "disposition": disposition.as_str(),
                        "note": note,
                        "reason_code": reason_code,
                        "evidence": evidence,
                        "expires_at": expires_at.map(|value| value.to_rfc3339()),
                        "expected_version": expected_version,
                    }),
                )
                .await?;
            print_finding(&printer, &finding)
        }
        FindingsCommand::Assign {
            finding_id,
            user_id,
            clear,
            github_login,
            github_issue_title,
            github_issue_body,
            jira_account_id,
            jira_display_name,
            jira_avatar_url,
            jira_project_key,
            jira_issue_type,
            jira_priority,
            linear_assignee_id,
            linear_assignee_name,
            linear_assignee_avatar_url,
            linear_team_id,
        } => {
            let targets = [
                user_id.is_some(),
                clear,
                github_login.is_some(),
                jira_account_id.is_some(),
                linear_assignee_id.is_some(),
            ]
            .into_iter()
            .filter(|selected| *selected)
            .count();
            if targets != 1 {
                return Err(CliError::usage(
                    "select exactly one of --user-id, --clear, --github-login, --jira-account-id, or --linear-assignee-id",
                ));
            }
            if jira_account_id.is_some() && jira_project_key.is_none() {
                return Err(CliError::usage(
                    "--jira-project-key is required with --jira-account-id",
                ));
            }
            if linear_assignee_id.is_some() && linear_team_id.is_none() {
                return Err(CliError::usage(
                    "--linear-team-id is required with --linear-assignee-id",
                ));
            }
            let finding: Finding = client
                .post(
                    &format!("/project-findings/{finding_id}/assign"),
                    serde_json::json!({
                        "assignee_user_id": user_id.map(|id| id.to_string()),
                        "github_assignee_login": github_login,
                        "github_issue_title": github_issue_title,
                        "github_issue_body": github_issue_body,
                        "jira_assignee_account_id": jira_account_id,
                        "jira_assignee_display_name": jira_display_name,
                        "jira_assignee_avatar_url": jira_avatar_url,
                        "jira_project_key": jira_project_key,
                        "jira_issue_type": jira_issue_type,
                        "jira_priority": jira_priority,
                        "linear_assignee_id": linear_assignee_id,
                        "linear_assignee_name": linear_assignee_name,
                        "linear_assignee_avatar_url": linear_assignee_avatar_url,
                        "linear_team_id": linear_team_id,
                    }),
                )
                .await?;
            print_finding(&printer, &finding)
        }
        FindingsCommand::PreviewGithubIssue { finding_id } => {
            let preview: serde_json::Value = client
                .post(
                    &format!("/project-findings/{finding_id}/preview-github-issue"),
                    serde_json::json!({}),
                )
                .await?;
            print_value(&printer, &preview)
        }
        FindingsCommand::PreviewJiraIssue {
            finding_id,
            project_key,
            issue_type,
            priority,
        } => {
            let preview: serde_json::Value = client
                .post(
                    &format!("/project-findings/{finding_id}/preview-jira-issue"),
                    serde_json::json!({
                        "project_key": project_key,
                        "issue_type": issue_type,
                        "priority": priority,
                    }),
                )
                .await?;
            print_value(&printer, &preview)
        }
        FindingsCommand::PreviewLinearIssue { finding_id } => {
            let preview: serde_json::Value = client
                .post(
                    &format!("/project-findings/{finding_id}/preview-linear-issue"),
                    serde_json::json!({}),
                )
                .await?;
            print_value(&printer, &preview)
        }
        FindingsCommand::Get { finding_id } => {
            let finding: Finding = client
                .get(&format!("/project-findings/{finding_id}"), &[])
                .await?;
            print_finding(&printer, &finding)
        }
        FindingsCommand::SetStatus {
            finding_id,
            status,
            note,
        } => {
            if !status.supports_legacy_update() {
                return Err(CliError::usage(
                    "use 'findings review' for accepted-risk and review-required states",
                ));
            }
            if note
                .as_ref()
                .is_some_and(|note| note.chars().count() > 10_000)
            {
                return Err(CliError::usage("--note cannot exceed 10,000 characters"));
            }
            let finding: Finding = client
                .put(
                    &format!("/project-findings/{finding_id}/status"),
                    serde_json::json!({"status": status.as_str(), "note": note}),
                )
                .await?;
            print_finding(&printer, &finding)
        }
    }
}

fn metadata_query(filters: FindingMetadataArgs) -> Vec<(String, String)> {
    let mut query = Vec::new();
    push_optional(&mut query, "project_key", filters.project_key);
    if let Some(status) = filters.status {
        query.push(("status".to_string(), status.as_str().to_string()));
    }
    if let Some(severity) = filters.severity {
        query.push(("severity".to_string(), severity.as_str().to_string()));
    }
    push_optional(&mut query, "category", filters.category);
    push_optional(&mut query, "search", filters.search);
    push_optional(&mut query, "tab", filters.tab);
    push_optional(&mut query, "assignee", filters.assignee);
    if let Some(regressed) = filters.regressed {
        query.push(("regressed".to_string(), regressed.to_string()));
    }
    query
}

fn validate_review(
    disposition: FindingDisposition,
    note: Option<&str>,
    reason_code: Option<&str>,
) -> Result<(), CliError> {
    if note.is_some_and(|note| note.len() > 10_000) {
        return Err(CliError::usage("--note cannot exceed 10,000 bytes"));
    }
    if disposition.requires_rationale() {
        let note = note.unwrap_or("").trim();
        if !(10..=5000).contains(&note.len()) {
            return Err(CliError::usage(
                "this disposition requires a --note containing 10 to 5000 bytes",
            ));
        }
        let valid_reason = reason_code.is_some_and(|reason| {
            !reason.is_empty()
                && reason.len() <= 64
                && reason.chars().all(|character| {
                    character.is_ascii_lowercase() || character.is_ascii_digit() || character == '_'
                })
        });
        if !valid_reason {
            return Err(CliError::usage(
                "this disposition requires a lowercase snake_case --reason-code",
            ));
        }
    }
    Ok(())
}

fn parse_evidence(values: &[String]) -> Result<Vec<EvidenceItem>, CliError> {
    if values.len() > 10 {
        return Err(CliError::usage("at most 10 --evidence items are allowed"));
    }
    values
        .iter()
        .map(|value| {
            let (kind, value) = value.split_once('=').ok_or_else(|| {
                CliError::usage("--evidence must use KIND=VALUE")
            })?;
            if kind.trim().is_empty()
                || kind.len() > 64
                || value.trim().is_empty()
                || value.len() > 2048
            {
                return Err(CliError::usage(
                    "evidence requires a nonempty kind of at most 64 bytes and value of at most 2048 bytes",
                ));
            }
            Ok(EvidenceItem {
                kind: kind.to_string(),
                value: value.to_string(),
            })
        })
        .collect()
}

fn print_value(printer: &Printer, value: &serde_json::Value) -> Result<(), CliError> {
    let display = serde_json::to_string_pretty(value)?;
    printer.print(value, || {
        let mut table = Printer::table();
        table.add_row([display]);
        table
    })
}

pub(crate) fn print_findings(
    printer: &Printer,
    response: &FindingListResponse,
) -> Result<(), CliError> {
    let display = response.findings.clone();
    printer.print_list(response, &response.findings, || {
        let mut table = Printer::table();
        table.set_header([
            "ID",
            "Finding",
            "Severity",
            "Status",
            "Project",
            "Location",
            "Occurrences",
        ]);
        for finding in display {
            let location = match (finding.file_path, finding.line_number) {
                (Some(path), Some(line)) => format!("{path}:{line}"),
                (Some(path), None) => path,
                (None, _) => "-".to_string(),
            };
            table.add_row([
                finding.id,
                finding.finding_name,
                finding.severity,
                finding.status,
                finding.project_key,
                location,
                finding.occurrence_count.to_string(),
            ]);
        }
        table
    })
}

fn print_finding(printer: &Printer, finding: &Finding) -> Result<(), CliError> {
    let display = finding.clone();
    printer.print(finding, || {
        let mut table = Printer::table();
        table.set_header(["Field", "Value"]);
        table.add_row(["ID", &display.id]);
        table.add_row(["Finding", &display.finding_name]);
        table.add_row(["Project", &display.project_key]);
        table.add_row(["Severity", &display.severity]);
        table.add_row(["Status", &display.status]);
        table.add_row(["Disposition", display.disposition.as_deref().unwrap_or("-")]);
        table.add_row([
            "Review state",
            display.review_state.as_deref().unwrap_or("-"),
        ]);
        table.add_row([
            "Assessment version",
            &display.assessment_version.to_string(),
        ]);
        table.add_row(["Reason", display.reason_code.as_deref().unwrap_or("-")]);
        table.add_row([
            "Review expires",
            display.expires_at.as_deref().unwrap_or("-"),
        ]);
        table.add_row(["Regressed", &display.regressed.to_string()]);
        table.add_row(["Occurrences", &display.occurrence_count.to_string()]);
        table.add_row([
            "Location",
            &match (display.file_path, display.line_number) {
                (Some(path), Some(line)) => format!("{path}:{line}"),
                (Some(path), None) => path,
                _ => "-".to_string(),
            },
        ]);
        table
    })
}

fn push_optional(query: &mut Vec<(String, String)>, key: &str, value: Option<String>) {
    if let Some(value) = value
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
    {
        query.push((key.to_string(), value));
    }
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
