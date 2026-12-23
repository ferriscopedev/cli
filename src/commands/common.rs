use super::Runtime;
use crate::{
    cli::{Cluster, TargetArgs, TimingArgs},
    error::CliError,
};
use chrono::Utc;
use cron::Schedule;
use std::{collections::HashSet, io::Write, str::FromStr};
use url::Url;

pub const MAX_ALL_ITEMS: usize = 10_000;

pub fn validate_name(name: &str) -> Result<String, CliError> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 200 {
        return Err(CliError::usage(
            "--name must contain between 1 and 200 characters",
        ));
    }
    Ok(name.to_string())
}

pub fn validate_pagination(page: u64, limit: u64) -> Result<(), CliError> {
    if page == 0 {
        return Err(CliError::usage("--page must be at least 1"));
    }
    if !(1..=100).contains(&limit) {
        return Err(CliError::usage("--limit must be between 1 and 100"));
    }
    Ok(())
}

pub fn validate_all_pagination(page: u64, limit: u64, all: bool) -> Result<(), CliError> {
    validate_pagination(page, limit)?;
    if all && page != 1 {
        return Err(CliError::usage("--all requires --page 1"));
    }
    Ok(())
}

pub fn target_body(
    target: &TargetArgs,
    include_dependencies: Option<bool>,
) -> Result<serde_json::Value, CliError> {
    match (&target.repo, &target.program_id) {
        (Some(repo), None) => {
            if target.rpc_url.is_some() || !matches!(target.cluster, Cluster::Mainnet) {
                return Err(CliError::usage(
                    "--cluster and --rpc-url are valid only with --program-id",
                ));
            }
            validate_repo_url(repo)?;
            let mut body = serde_json::json!({
                "repo_url": repo.trim(),
                "branch": target.branch.as_deref().map(str::trim).filter(|value| !value.is_empty()),
            });
            if let Some(include_dependencies) = include_dependencies {
                body["include_dependencies"] = serde_json::Value::Bool(include_dependencies);
            }
            Ok(body)
        }
        (None, Some(program_id)) => {
            if target.branch.is_some() {
                return Err(CliError::usage("--branch is valid only with --repo"));
            }
            validate_program_id(program_id)?;
            let rpc_url = resolve_rpc_url(target.cluster, target.rpc_url.as_deref())?;
            let mut body = serde_json::json!({
                "program_id": program_id.trim(),
                "cluster": target.cluster.as_str(),
                "include_dependencies": include_dependencies.unwrap_or(true),
            });
            if let Some(include_dependencies) = include_dependencies {
                body["include_dependencies"] = serde_json::Value::Bool(include_dependencies);
            }
            if let Some(rpc_url) = rpc_url {
                body["rpc_url"] = serde_json::Value::String(rpc_url);
            }
            Ok(body)
        }
        (Some(_), Some(_)) => Err(CliError::usage(
            "provide exactly one of --repo or --program-id, not both",
        )),
        (None, None) => Err(CliError::usage(
            "provide exactly one target: --repo or --program-id",
        )),
    }
}

pub fn resolve_rpc_url(
    cluster: Cluster,
    rpc_url: Option<&str>,
) -> Result<Option<String>, CliError> {
    match cluster {
        Cluster::Custom => {
            let value = rpc_url.ok_or_else(|| {
                CliError::usage("--rpc-url is required when --cluster custom is used")
            })?;
            let url = Url::parse(value)
                .map_err(|error| CliError::usage(format!("invalid RPC URL: {error}")))?;
            if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
                return Err(CliError::usage("RPC URL must be an absolute HTTP(S) URL"));
            }
            Ok(Some(value.trim().to_string()))
        }
        _ if rpc_url.is_some() => Err(CliError::usage("--rpc-url requires --cluster custom")),
        _ => Ok(None),
    }
}

pub fn validate_program_id(program_id: &str) -> Result<(), CliError> {
    validate_solana_address(program_id, "--program-id")
}

pub fn validate_account_address(address: &str) -> Result<(), CliError> {
    validate_solana_address(address, "--address")
}

fn validate_solana_address(address: &str, argument: &str) -> Result<(), CliError> {
    let decoded = bs58::decode(address.trim()).into_vec().map_err(|_| {
        CliError::usage(format!("{argument} must be a valid base58 Solana address"))
    })?;
    if decoded.len() != 32 {
        return Err(CliError::usage(format!(
            "{argument} must decode to a 32-byte Solana address"
        )));
    }
    Ok(())
}

pub fn cron_expression(timing: &TimingArgs) -> Result<String, CliError> {
    let supplied = [
        timing.cron.is_some(),
        timing.every_hours.is_some(),
        timing.daily_at.is_some(),
        timing.weekly.is_some(),
    ]
    .into_iter()
    .filter(|supplied| *supplied)
    .count();
    if supplied != 1 {
        return Err(CliError::usage(
            "provide exactly one of --cron, --every-hours, --daily-at, or --weekly",
        ));
    }
    let expression = if let Some(cron) = &timing.cron {
        cron.trim().to_string()
    } else if let Some(hours) = timing.every_hours {
        if !(1..=24).contains(&hours) {
            return Err(CliError::usage("--every-hours must be between 1 and 24"));
        }
        format!("0 0 */{hours} * * *")
    } else if let Some(time) = &timing.daily_at {
        let (hour, minute) = parse_time(time)?;
        format!("0 {minute} {hour} * * *")
    } else if let Some(weekly) = &timing.weekly {
        let (day, time) = weekly.split_once('@').ok_or_else(|| {
            CliError::usage("--weekly must use DAY@HH:MM, for example monday@02:00")
        })?;
        let (hour, minute) = parse_time(time)?;
        let day = parse_weekday(day)?;
        format!("0 {minute} {hour} * * {day}")
    } else {
        unreachable!()
    };
    validate_cron(&expression)?;
    Ok(expression)
}

pub fn validate_cron(expression: &str) -> Result<(), CliError> {
    if expression.is_empty() || expression.chars().count() > 100 {
        return Err(CliError::usage(
            "cron expression must contain 1 to 100 characters",
        ));
    }
    let schedule = Schedule::from_str(expression).map_err(|error| {
        CliError::usage(format!(
            "invalid cron expression: {error}; use six fields including seconds"
        ))
    })?;
    if schedule.after(&Utc::now()).next().is_none() {
        return Err(CliError::usage("cron expression has no future occurrences"));
    }
    Ok(())
}

pub fn check_page(
    requested_page: u64,
    response_page: u64,
    ids: impl IntoIterator<Item = String>,
    seen: &mut HashSet<String>,
    item_count: usize,
    total: u64,
) -> Result<(), CliError> {
    if response_page != requested_page {
        return Err(CliError::operational(format!(
            "pagination changed unexpectedly: requested page {requested_page}, received {response_page}"
        )));
    }
    if item_count == 0 && (seen.len() as u64) < total {
        return Err(CliError::operational(
            "API returned an empty page before all results were fetched",
        ));
    }
    for id in ids {
        if !seen.insert(id) {
            return Err(CliError::operational(
                "pagination returned a duplicate resource; use a narrower filter or single-page output",
            ));
        }
    }
    if seen.len() as u64 > total {
        return Err(CliError::operational(
            "pagination returned more resources than the reported total",
        ));
    }
    if seen.len() > MAX_ALL_ITEMS {
        return Err(CliError::operational(format!(
            "--all exceeded the {} item safety limit; use filters or explicit pages",
            MAX_ALL_ITEMS
        )));
    }
    Ok(())
}

pub fn confirm(runtime: &Runtime, yes: bool, prompt: &str) -> Result<(), CliError> {
    if yes {
        return Ok(());
    }
    runtime.ensure_interactive_allowed()?;
    eprint!("{prompt} [y/N] ");
    std::io::stderr().flush()?;
    let mut answer = String::new();
    std::io::stdin().read_line(&mut answer)?;
    if matches!(answer.trim().to_ascii_lowercase().as_str(), "y" | "yes") {
        Ok(())
    } else {
        Err(CliError::usage("operation cancelled"))
    }
}

pub(crate) fn validate_repo_url(repo: &str) -> Result<(), CliError> {
    let url = Url::parse(repo.trim())
        .map_err(|error| CliError::usage(format!("invalid GitHub repository URL: {error}")))?;
    if !matches!(url.scheme(), "https" | "http")
        || !matches!(url.host_str(), Some("github.com" | "www.github.com"))
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(CliError::usage(
            "--repo must be an HTTP(S) GitHub repository URL without credentials, query, or fragment",
        ));
    }
    let segments: Vec<_> = url
        .path_segments()
        .into_iter()
        .flatten()
        .filter(|segment| !segment.is_empty())
        .collect();
    if segments.len() != 2
        || segments
            .iter()
            .any(|segment| *segment == "." || *segment == "..")
    {
        return Err(CliError::usage(
            "--repo must use https://github.com/OWNER/REPOSITORY",
        ));
    }
    Ok(())
}

fn parse_time(value: &str) -> Result<(u8, u8), CliError> {
    let (hour, minute) = value
        .split_once(':')
        .ok_or_else(|| CliError::usage("time must use 24-hour HH:MM format"))?;
    let hour: u8 = hour
        .parse()
        .map_err(|_| CliError::usage("invalid hour in time"))?;
    let minute: u8 = minute
        .parse()
        .map_err(|_| CliError::usage("invalid minute in time"))?;
    if hour > 23 || minute > 59 || value.len() != 5 {
        return Err(CliError::usage("time must use 24-hour HH:MM format"));
    }
    Ok((hour, minute))
}

fn parse_weekday(value: &str) -> Result<u8, CliError> {
    match value.to_ascii_lowercase().as_str() {
        "sunday" | "sun" | "0" => Ok(0),
        "monday" | "mon" | "1" => Ok(1),
        "tuesday" | "tue" | "2" => Ok(2),
        "wednesday" | "wed" | "3" => Ok(3),
        "thursday" | "thu" | "4" => Ok(4),
        "friday" | "fri" | "5" => Ok(5),
        "saturday" | "sat" | "6" => Ok(6),
        _ => Err(CliError::usage(
            "invalid weekday; use monday through sunday or 0 through 6",
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(repo: Option<&str>, program: Option<&str>) -> TargetArgs {
        TargetArgs {
            repo: repo.map(str::to_string),
            program_id: program.map(str::to_string),
            branch: None,
            cluster: Cluster::Mainnet,
            rpc_url: None,
        }
    }

    #[test]
    fn validates_names_and_pagination() {
        assert_eq!(validate_name(" test ").unwrap(), "test");
        for name in ["", "   ", &"x".repeat(201)] {
            assert!(validate_name(name).is_err());
        }
        assert!(validate_pagination(1, 1).is_ok());
        assert!(validate_pagination(1, 100).is_ok());
        for (page, limit) in [(0, 50), (1, 0), (1, 101)] {
            assert!(validate_pagination(page, limit).is_err());
        }
        assert!(validate_all_pagination(1, 50, true).is_ok());
        assert!(validate_all_pagination(2, 50, true).is_err());
        assert!(validate_all_pagination(2, 50, false).is_ok());
    }

    #[test]
    fn validates_repo_targets_and_conflicting_options() {
        assert!(target_body(
            &target(Some("https://github.com/acme/protocol"), None),
            None
        )
        .is_ok());
        for repo in [
            "https://gitlab.com/acme/protocol",
            "https://github.com/acme",
            "https://github.com/acme/protocol/issues",
            "https://user:pass@github.com/acme/protocol",
            "https://github.com/acme/protocol?tab=readme",
            "file:///tmp/repo",
        ] {
            assert!(
                target_body(&target(Some(repo), None), None).is_err(),
                "{repo}"
            );
        }
        let both = target(
            Some("https://github.com/acme/protocol"),
            Some("TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA"),
        );
        assert!(target_body(&both, None).is_err());
        assert!(target_body(&target(None, None), None).is_err());
        let mut repo_with_branch = target(Some("https://github.com/acme/protocol"), None);
        repo_with_branch.cluster = Cluster::Devnet;
        assert!(target_body(&repo_with_branch, None).is_err());
    }

    #[test]
    fn validates_program_targets_and_rpc_rules() {
        let program = "TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA";
        assert!(target_body(&target(None, Some(program)), Some(false)).is_ok());
        assert!(validate_program_id("not-base58!!!").is_err());
        assert!(validate_program_id("1111").is_err());
        let mut custom = target(None, Some(program));
        custom.cluster = Cluster::Custom;
        assert!(target_body(&custom, None).is_err());
        custom.rpc_url = Some("https://rpc.example.com".to_string());
        assert!(target_body(&custom, None).is_ok());
        custom.rpc_url = Some("file:///tmp/socket".to_string());
        assert!(target_body(&custom, None).is_err());
        let mut mainnet = target(None, Some(program));
        mainnet.rpc_url = Some("https://rpc.example.com".to_string());
        assert!(target_body(&mainnet, None).is_err());
        mainnet.rpc_url = None;
        mainnet.branch = Some("main".to_string());
        assert!(target_body(&mainnet, None).is_err());
    }

    #[test]
    fn builds_and_validates_utc_schedules() {
        let cases = [
            (
                TimingArgs {
                    cron: None,
                    every_hours: Some(6),
                    daily_at: None,
                    weekly: None,
                },
                "0 0 */6 * * *",
            ),
            (
                TimingArgs {
                    cron: None,
                    every_hours: None,
                    daily_at: Some("02:05".to_string()),
                    weekly: None,
                },
                "0 5 2 * * *",
            ),
            (
                TimingArgs {
                    cron: None,
                    every_hours: None,
                    daily_at: None,
                    weekly: Some("monday@02:00".to_string()),
                },
                "0 0 2 * * 1",
            ),
        ];
        for (timing, expected) in cases {
            assert_eq!(cron_expression(&timing).unwrap(), expected);
        }
        for timing in [
            TimingArgs {
                cron: None,
                every_hours: None,
                daily_at: None,
                weekly: None,
            },
            TimingArgs {
                cron: Some("0 0 * * * *".to_string()),
                every_hours: Some(2),
                daily_at: None,
                weekly: None,
            },
            TimingArgs {
                cron: None,
                every_hours: Some(0),
                daily_at: None,
                weekly: None,
            },
            TimingArgs {
                cron: None,
                every_hours: None,
                daily_at: Some("24:00".to_string()),
                weekly: None,
            },
            TimingArgs {
                cron: None,
                every_hours: None,
                daily_at: None,
                weekly: Some("funday@02:00".to_string()),
            },
            TimingArgs {
                cron: Some("not cron".to_string()),
                every_hours: None,
                daily_at: None,
                weekly: None,
            },
        ] {
            assert!(cron_expression(&timing).is_err());
        }
    }

    #[test]
    fn detects_pagination_cycles_and_early_empty_pages() {
        let mut seen = HashSet::new();
        assert!(check_page(1, 1, ["a".to_string()], &mut seen, 1, 2).is_ok());
        assert!(check_page(2, 2, ["a".to_string()], &mut seen, 1, 2).is_err());
        assert!(check_page(3, 2, ["b".to_string()], &mut seen, 1, 2).is_err());
        let mut empty = HashSet::new();
        assert!(check_page(1, 1, [], &mut empty, 0, 1).is_err());
    }
}
