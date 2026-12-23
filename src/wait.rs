use crate::{
    cli::{OutputFormat, Severity, WaitArgs},
    client::ApiClient,
    error::CliError,
    models::Scan,
};
use indicatif::{ProgressBar, ProgressStyle};
use std::{io::IsTerminal, time::Duration};
use tokio::time::Instant;

pub async fn wait_for_scan(
    client: &ApiClient,
    scan_id: &str,
    options: &WaitArgs,
    output: OutputFormat,
    quiet: bool,
) -> Result<Scan, CliError> {
    if options.wait_timeout == 0 {
        return Err(CliError::usage("--wait-timeout must be greater than zero"));
    }
    if !(1..=60).contains(&options.poll_interval) {
        return Err(CliError::usage(
            "--poll-interval must be between 1 and 60 seconds",
        ));
    }
    let deadline = Instant::now() + Duration::from_secs(options.wait_timeout);
    let progress =
        if matches!(output, OutputFormat::Table) && !quiet && std::io::stderr().is_terminal() {
            let bar = ProgressBar::new_spinner();
            bar.set_style(
                ProgressStyle::with_template("{spinner} {msg}")
                    .unwrap_or_else(|_| ProgressStyle::default_spinner()),
            );
            bar.enable_steady_tick(Duration::from_millis(100));
            bar
        } else {
            ProgressBar::hidden()
        };
    let path = format!("/scans/{scan_id}");
    let mut poll_seconds = options.poll_interval;
    let mut transient_failures = 0u8;

    loop {
        if Instant::now() >= deadline {
            progress.finish_and_clear();
            return Err(timeout_error(scan_id));
        }
        let request = client.get::<Scan>(&path, &[]);
        let scan = tokio::select! {
            result = request => result,
            _ = tokio::signal::ctrl_c() => {
                progress.finish_and_clear();
                eprintln!("The scan is still running on Ferriscope. Resume with: ferriscope scans wait {scan_id}");
                return Err(CliError::Interrupted);
            }
        };
        let scan = match scan {
            Ok(scan) => {
                transient_failures = 0;
                scan
            }
            Err(error @ CliError::Operational(_)) if transient_failures < 2 => {
                transient_failures += 1;
                progress.set_message(format!(
                    "Temporary polling failure ({transient_failures}/3); retrying"
                ));
                if !sleep_or_interrupt(poll_seconds, deadline, scan_id).await? {
                    return Err(timeout_error(scan_id));
                }
                continue;
            }
            Err(error) => {
                progress.finish_and_clear();
                return Err(error);
            }
        };

        progress.set_message(format!(
            "Scan {scan_id}: {} ({}%)",
            scan.status, scan.progress
        ));
        match scan.status.as_str() {
            "completed" | "failed" => {
                progress.finish_and_clear();
                return Ok(scan);
            }
            "queued" | "running" => {}
            unknown => {
                progress.set_message(format!(
                    "Unknown scan status '{unknown}'; continuing to poll"
                ));
            }
        }

        if !sleep_or_interrupt(poll_seconds, deadline, scan_id).await? {
            progress.finish_and_clear();
            return Err(timeout_error(scan_id));
        }
        poll_seconds = (poll_seconds * 2).min(10);
    }
}

pub fn evaluate_terminal(scan: &Scan, options: &WaitArgs) -> Result<(), CliError> {
    if scan.status == "failed" {
        return Err(CliError::ScanFailed(
            scan.failure_reason
                .clone()
                .unwrap_or_else(|| "no failure reason was provided".to_string()),
        ));
    }
    if scan.status != "completed" {
        return Err(CliError::operational(format!(
            "cannot evaluate policy for scan status '{}'",
            scan.status
        )));
    }
    evaluate_policy(scan, options)
}

pub fn evaluate_policy(scan: &Scan, options: &WaitArgs) -> Result<(), CliError> {
    let mut failures = Vec::new();
    if let Some(threshold) = options.fail_on_severity {
        let count = severity_count(scan, threshold);
        if count > 0 {
            failures.push(format!(
                "{count} finding(s) at severity {} or higher",
                threshold.as_str()
            ));
        }
    }
    if let Some(minimum) = options.fail_on_score_below {
        match scan.score {
            Some(score) if score < i32::from(minimum) => {
                failures.push(format!("score {score} is below required minimum {minimum}"));
            }
            None => failures.push("score is missing and a minimum score was required".to_string()),
            _ => {}
        }
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(CliError::Policy(failures.join("; ")))
    }
}

fn severity_count(scan: &Scan, threshold: Severity) -> i64 {
    [
        (Severity::Critical, scan.findings.critical),
        (Severity::High, scan.findings.high),
        (Severity::Medium, scan.findings.medium),
        (Severity::Low, scan.findings.low),
        (Severity::Info, scan.findings.info),
    ]
    .into_iter()
    .filter(|(severity, _)| severity.rank() >= threshold.rank())
    .map(|(_, count)| count)
    .sum()
}

async fn sleep_or_interrupt(
    seconds: u64,
    deadline: Instant,
    scan_id: &str,
) -> Result<bool, CliError> {
    let now = Instant::now();
    if now >= deadline {
        return Ok(false);
    }
    let duration = Duration::from_secs(seconds).min(deadline - now);
    tokio::select! {
        _ = tokio::time::sleep(duration) => Ok(Instant::now() < deadline),
        _ = tokio::signal::ctrl_c() => {
            eprintln!("The scan is still running on Ferriscope. Resume with: ferriscope scans wait {scan_id}");
            Err(CliError::Interrupted)
        }
    }
}

fn timeout_error(scan_id: &str) -> CliError {
    CliError::WaitTimeout(format!(
        "wait deadline exceeded; the scan was not cancelled. Resume with: ferriscope scans wait {scan_id}"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::WaitArgs;

    fn scan(status: &str) -> Scan {
        Scan {
            id: uuid::Uuid::new_v4().to_string(),
            name: "test".to_string(),
            schedule_id: None,
            repo_url: Some("https://github.com/acme/protocol".to_string()),
            branch: Some("main".to_string()),
            program_id: None,
            cluster: None,
            rpc_url: None,
            status: status.to_string(),
            progress: 100,
            score: Some(80),
            findings: crate::models::FindingsSummary {
                critical: 1,
                high: 2,
                medium: 3,
                low: 4,
                info: 5,
            },
            failure_reason: (status == "failed").then(|| "scanner crashed".to_string()),
            project_type: None,
            project_profiles: None,
            created_at: "2026-01-01 00:00:00".to_string(),
            updated_at: "2026-01-01 00:00:00".to_string(),
            completed_at: None,
            extra: Default::default(),
        }
    }

    fn options() -> WaitArgs {
        WaitArgs {
            wait_timeout: 30,
            poll_interval: 1,
            fail_on_severity: None,
            fail_on_score_below: None,
        }
    }

    #[test]
    fn severity_threshold_includes_all_more_severe_levels() {
        let scan = scan("completed");
        for (severity, expected) in [
            (Severity::Critical, 1),
            (Severity::High, 3),
            (Severity::Medium, 6),
            (Severity::Low, 10),
            (Severity::Info, 15),
        ] {
            assert_eq!(severity_count(&scan, severity), expected);
        }
    }

    #[test]
    fn policy_boundaries_and_missing_scores_are_strict() {
        let mut scan = scan("completed");
        scan.findings.critical = 0;
        scan.findings.high = 0;
        let mut options = options();
        options.fail_on_severity = Some(Severity::High);
        options.fail_on_score_below = Some(80);
        assert!(evaluate_policy(&scan, &options).is_ok());
        options.fail_on_score_below = Some(81);
        assert_eq!(evaluate_policy(&scan, &options).unwrap_err().exit_code(), 1);
        scan.score = None;
        options.fail_on_score_below = Some(0);
        assert!(evaluate_policy(&scan, &options).is_err());
    }

    #[test]
    fn failed_and_nonterminal_scans_are_not_policy_successes() {
        let options = options();
        assert_eq!(
            evaluate_terminal(&scan("failed"), &options)
                .unwrap_err()
                .exit_code(),
            5
        );
        assert!(evaluate_terminal(&scan("running"), &options).is_err());
        assert!(evaluate_terminal(&scan("completed"), &options).is_ok());
    }
}
