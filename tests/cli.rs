use assert_cmd::Command;
use serde_json::Value;
use tempfile::TempDir;
use wiremock::{
    matchers::{body_json, header, method, path, query_param},
    Mock, MockServer, ResponseTemplate,
};

const SCAN_ID: &str = "550e8400-e29b-41d4-a716-446655440000";
const OTHER_SCAN_ID: &str = "660e8400-e29b-41d4-a716-446655440000";
const FINDING_ID: &str = "770e8400-e29b-41d4-a716-446655440000";
const SCHEDULE_ID: &str = "880e8400-e29b-41d4-a716-446655440000";
const MONITOR_ID: &str = "990e8400-e29b-41d4-a716-446655440000";
const PROGRAM_ID: &str = "TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA";

fn cli(server: &MockServer, config: &TempDir) -> Command {
    let mut command = Command::cargo_bin("ferriscope").unwrap();
    command
        .env("FERRISCOPE_API_URL", server.uri())
        .env("FERRISCOPE_API_KEY", "fsk_test_secret")
        .env("FERRISCOPE_CONFIG_DIR", config.path())
        .env_remove("FERRISCOPE_API_KEY_FILE")
        .env_remove("FERRISCOPE_OUTPUT")
        .env_remove("FERRISCOPE_PROFILE");
    command
}

fn scan(id: &str, status: &str) -> Value {
    serde_json::json!({
        "id": id,
        "name": "protocol",
        "schedule_id": null,
        "repo_url": "https://github.com/acme/protocol",
        "branch": "main",
        "program_id": null,
        "cluster": null,
        "rpc_url": null,
        "status": status,
        "progress": if status == "completed" { 100 } else { 0 },
        "score": if status == "completed" { Value::from(80) } else { Value::Null },
        "findings": {"critical": 1, "high": 2, "medium": 0, "low": 0, "info": 0},
        "failure_reason": if status == "failed" { Value::from("scanner failed") } else { Value::Null },
        "project_type": "anchor",
        "project_profiles": null,
        "created_at": "2026-01-01 00:00:00",
        "updated_at": "2026-01-01 00:00:00",
        "completed_at": null,
        "future_field": "ignored but preserved"
    })
}

fn finding() -> Value {
    serde_json::json!({
        "id": FINDING_ID,
        "project_key": "https://github.com/acme/protocol",
        "finding_name": "Unsafe arithmetic",
        "file_path": "src/lib.rs",
        "line_number": 42,
        "category": "security",
        "severity": "high",
        "status": "acknowledged",
        "regressed": false,
        "occurrence_count": 2,
        "first_seen_at": "2026-01-01 00:00:00",
        "last_seen_at": "2026-01-02 00:00:00",
        "latest_scan": {"id": SCAN_ID, "name": "protocol", "completed_at": null},
        "assignee": null
    })
}

fn schedule() -> Value {
    serde_json::json!({
        "id": SCHEDULE_ID,
        "name": "nightly",
        "repo_url": "https://github.com/acme/protocol",
        "program_id": null,
        "cluster": null,
        "rpc_url": null,
        "branch": "main",
        "cron_expression": "0 0 2 * * *",
        "timezone": "UTC",
        "is_active": true,
        "last_run_at": null,
        "next_run_at": "2027-01-01 02:00:00",
        "last_scan_id": null,
        "failure_count": 0,
        "created_at": "2026-01-01 00:00:00",
        "updated_at": "2026-01-01 00:00:00"
    })
}

fn monitor() -> Value {
    serde_json::json!({
        "id": MONITOR_ID,
        "program_id": PROGRAM_ID,
        "cluster": "mainnet",
        "rpc_url": "https://api.mainnet-beta.solana.com",
        "name": "token",
        "last_audited_bytecode_hash": null,
        "last_bytecode_hash": "abc",
        "last_bytecode_size": 100,
        "last_checked_at": null,
        "last_changed_at": null,
        "poll_interval_seconds": 60,
        "next_check_at": "2027-01-01T00:00:00+00:00",
        "is_active": true,
        "failure_count": 0,
        "created_at": "2026-01-01T00:00:00+00:00",
        "updated_at": "2026-01-01T00:00:00+00:00"
    })
}

#[tokio::test]
async fn get_scan_emits_clean_json_and_authenticates() {
    let server = MockServer::start().await;
    let config = TempDir::new().unwrap();
    Mock::given(method("GET"))
        .and(path(format!("/api/scans/{SCAN_ID}")))
        .and(header("X-API-Key", "fsk_test_secret"))
        .respond_with(ResponseTemplate::new(200).set_body_json(scan(SCAN_ID, "completed")))
        .expect(1)
        .mount(&server)
        .await;
    let output = cli(&server, &config)
        .args(["scans", "get", SCAN_ID, "--output", "json"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(value["id"], SCAN_ID);
    assert_eq!(value["future_field"], "ignored but preserved");
    server.verify().await;
}

#[tokio::test]
async fn creates_repository_scan_with_exact_request_body() {
    let server = MockServer::start().await;
    let config = TempDir::new().unwrap();
    Mock::given(method("POST"))
        .and(path("/api/scans"))
        .and(body_json(serde_json::json!({
            "name": "protocol",
            "repo_url": "https://github.com/acme/protocol",
            "branch": "main",
            "include_dependencies": false
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(scan(SCAN_ID, "queued")))
        .expect(1)
        .mount(&server)
        .await;
    cli(&server, &config)
        .args([
            "scans",
            "create",
            "--name",
            "protocol",
            "--repo",
            "https://github.com/acme/protocol",
            "--branch",
            "main",
            "--no-dependencies",
            "--output",
            "json",
        ])
        .assert()
        .success();
    server.verify().await;
}

#[tokio::test]
async fn rejects_invalid_target_combinations_without_network_io() {
    let server = MockServer::start().await;
    let config = TempDir::new().unwrap();
    for arguments in [
        vec!["scans", "create", "--name", "test"],
        vec![
            "scans",
            "create",
            "--name",
            "test",
            "--repo",
            "https://github.com/a/b",
            "--program-id",
            PROGRAM_ID,
        ],
        vec![
            "scans",
            "create",
            "--name",
            "test",
            "--repo",
            "https://gitlab.com/a/b",
        ],
        vec!["scans", "create", "--name", "test", "--program-id", "bad"],
    ] {
        cli(&server, &config).args(arguments).assert().code(2);
    }
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn waits_prints_final_scan_and_enforces_policy_exit_codes() {
    let server = MockServer::start().await;
    let config = TempDir::new().unwrap();
    Mock::given(method("GET"))
        .and(path(format!("/api/scans/{SCAN_ID}")))
        .respond_with(ResponseTemplate::new(200).set_body_json(scan(SCAN_ID, "completed")))
        .mount(&server)
        .await;
    let output = cli(&server, &config)
        .args([
            "scans",
            "wait",
            SCAN_ID,
            "--fail-on-severity",
            "high",
            "--fail-on-score-below",
            "90",
            "--output",
            "json",
        ])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    let final_scan: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(final_scan["status"], "completed");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("critical or higher") || stderr.contains("high or higher"));
    assert!(stderr.contains("below required minimum"));
}

#[tokio::test]
async fn failed_scan_has_exit_code_five_and_final_output() {
    let server = MockServer::start().await;
    let config = TempDir::new().unwrap();
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200).set_body_json(scan(SCAN_ID, "failed")))
        .mount(&server)
        .await;
    let output = cli(&server, &config)
        .args(["scans", "wait", SCAN_ID, "--output", "json"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(5));
    assert!(String::from_utf8_lossy(&output.stderr).contains("scanner failed"));
    assert_eq!(
        serde_json::from_slice::<Value>(&output.stdout).unwrap()["status"],
        "failed"
    );
}

#[tokio::test]
async fn fetches_all_pages_and_detects_duplicate_pages() {
    let server = MockServer::start().await;
    let config = TempDir::new().unwrap();
    Mock::given(method("GET"))
        .and(path("/api/scans"))
        .and(query_param("page", "1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "scans": [scan(SCAN_ID, "completed")], "total": 2, "page": 1, "limit": 1
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/scans"))
        .and(query_param("page", "2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "scans": [scan(OTHER_SCAN_ID, "completed")], "total": 2, "page": 2, "limit": 1
        })))
        .mount(&server)
        .await;
    let output = cli(&server, &config)
        .args(["scans", "list", "--all", "--limit", "1", "--output", "json"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(value["scans"].as_array().unwrap().len(), 2);

    let duplicate_server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/scans"))
        .and(query_param("page", "1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "scans": [scan(SCAN_ID, "completed")], "total": 2, "page": 1, "limit": 1
        })))
        .mount(&duplicate_server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/scans"))
        .and(query_param("page", "2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "scans": [scan(SCAN_ID, "completed")], "total": 2, "page": 2, "limit": 1
        })))
        .mount(&duplicate_server)
        .await;
    cli(&duplicate_server, &config)
        .args(["scans", "list", "--all", "--limit", "1"])
        .assert()
        .code(7)
        .stderr(predicates::str::contains("duplicate resource"));
}

#[tokio::test]
async fn jsonl_outputs_one_resource_per_line() {
    let server = MockServer::start().await;
    let config = TempDir::new().unwrap();
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "scans": [scan(SCAN_ID, "completed"), scan(OTHER_SCAN_ID, "queued")],
            "total": 2, "page": 1, "limit": 50
        })))
        .mount(&server)
        .await;
    let output = cli(&server, &config)
        .args(["scans", "list", "--output", "jsonl"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let lines: Vec<_> = output
        .stdout
        .split(|byte| *byte == b'\n')
        .filter(|line| !line.is_empty())
        .collect();
    assert_eq!(lines.len(), 2);
    for line in lines {
        assert!(serde_json::from_slice::<Value>(line).is_ok());
    }
}

#[tokio::test]
async fn updates_finding_status_including_false_positive_spelling() {
    let server = MockServer::start().await;
    let config = TempDir::new().unwrap();
    Mock::given(method("PUT"))
        .and(path(format!("/api/project-findings/{FINDING_ID}/status")))
        .and(body_json(
            serde_json::json!({"status": "false_positive", "note": "verified"}),
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(finding()))
        .expect(1)
        .mount(&server)
        .await;
    cli(&server, &config)
        .args([
            "findings",
            "set-status",
            FINDING_ID,
            "false-positive",
            "--note",
            "verified",
            "--output",
            "json",
        ])
        .assert()
        .success();
    server.verify().await;
}

#[tokio::test]
async fn creates_schedule_with_utc_preset_and_no_scan_only_fields() {
    let server = MockServer::start().await;
    let config = TempDir::new().unwrap();
    Mock::given(method("POST"))
        .and(path("/api/scan-schedules"))
        .and(body_json(serde_json::json!({
            "name": "nightly",
            "repo_url": "https://github.com/acme/protocol",
            "branch": "main",
            "cron_expression": "0 0 2 * * *"
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(schedule()))
        .expect(1)
        .mount(&server)
        .await;
    cli(&server, &config)
        .args([
            "schedules",
            "create",
            "--name",
            "nightly",
            "--repo",
            "https://github.com/acme/protocol",
            "--branch",
            "main",
            "--daily-at",
            "02:00",
            "--output",
            "json",
        ])
        .assert()
        .success();
    server.verify().await;
}

#[tokio::test]
async fn pause_resume_use_explicit_active_values() {
    for (command, active) in [("pause", false), ("resume", true)] {
        let server = MockServer::start().await;
        let config = TempDir::new().unwrap();
        Mock::given(method("PUT"))
            .and(path(format!("/api/scan-schedules/{SCHEDULE_ID}")))
            .and(body_json(serde_json::json!({"is_active": active})))
            .respond_with(ResponseTemplate::new(200).set_body_json(schedule()))
            .mount(&server)
            .await;
        cli(&server, &config)
            .args(["schedules", command, SCHEDULE_ID, "--output", "json"])
            .assert()
            .success();
    }
}

#[tokio::test]
async fn creates_monitor_with_current_api_contract() {
    let server = MockServer::start().await;
    let config = TempDir::new().unwrap();
    Mock::given(method("POST"))
        .and(path("/api/monitored-programs"))
        .and(body_json(serde_json::json!({
            "program_id": PROGRAM_ID,
            "name": "token",
            "cluster": "mainnet",
            "rpc_url": null
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(monitor()))
        .expect(1)
        .mount(&server)
        .await;
    let output = cli(&server, &config)
        .args([
            "monitors",
            "create",
            "--program-id",
            PROGRAM_ID,
            "--name",
            "token",
            "--output",
            "json",
        ])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(value["poll_interval_seconds"], 60);
    assert!(value["last_audited_bytecode_hash"].is_null());
    server.verify().await;
}

#[tokio::test]
async fn export_writes_bytes_atomically_and_protects_existing_files() {
    let server = MockServer::start().await;
    let config = TempDir::new().unwrap();
    Mock::given(method("GET"))
        .and(path(format!("/api/scans/{SCAN_ID}/export")))
        .and(query_param("format", "pdf"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("Content-Type", "application/pdf")
                .set_body_bytes(b"%PDF-test".to_vec()),
        )
        .expect(1)
        .mount(&server)
        .await;
    let destination = config.path().join("report.pdf");
    cli(&server, &config)
        .args([
            "scans",
            "export",
            SCAN_ID,
            "--format",
            "pdf",
            "--to",
            destination.to_str().unwrap(),
            "--output",
            "json",
        ])
        .assert()
        .success();
    assert_eq!(std::fs::read(&destination).unwrap(), b"%PDF-test");

    cli(&server, &config)
        .args([
            "scans",
            "export",
            SCAN_ID,
            "--format",
            "pdf",
            "--to",
            destination.to_str().unwrap(),
        ])
        .assert()
        .code(2);
    assert_eq!(std::fs::read(&destination).unwrap(), b"%PDF-test");
    server.verify().await;
}

#[tokio::test]
async fn destructive_commands_require_confirmation_but_yes_works() {
    let server = MockServer::start().await;
    let config = TempDir::new().unwrap();
    Mock::given(method("GET"))
        .and(path(format!("/api/scans/{SCAN_ID}")))
        .respond_with(ResponseTemplate::new(200).set_body_json(scan(SCAN_ID, "completed")))
        .expect(2)
        .mount(&server)
        .await;
    cli(&server, &config)
        .args(["scans", "delete", SCAN_ID, "--no-input"])
        .assert()
        .code(2);
    Mock::given(method("DELETE"))
        .and(path(format!("/api/scans/{SCAN_ID}")))
        .respond_with(ResponseTemplate::new(204))
        .expect(1)
        .mount(&server)
        .await;
    cli(&server, &config)
        .args(["scans", "delete", SCAN_ID, "--yes"])
        .assert()
        .success();
    server.verify().await;
}

#[tokio::test]
async fn auth_status_verifies_session_without_leaking_key() {
    let server = MockServer::start().await;
    let config = TempDir::new().unwrap();
    Mock::given(method("GET"))
        .and(path("/api/cli/session"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "user": {"id": "u", "email": "user@example.com", "name": "User"},
            "organization": {"id": "o", "name": "Org", "slug": "org", "plan": "pro"},
            "role": "developer",
            "permissions": "readwrite"
        })))
        .mount(&server)
        .await;
    let output = cli(&server, &config)
        .args(["auth", "status", "--verify", "--output", "json"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(!text.contains("fsk_test_secret"));
    let value: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(value["session"]["organization"]["name"], "Org");
}

#[tokio::test]
async fn verbose_errors_never_print_api_key() {
    let server = MockServer::start().await;
    let config = TempDir::new().unwrap();
    Mock::given(method("GET"))
        .respond_with(
            ResponseTemplate::new(401).set_body_json(serde_json::json!({"error": "revoked"})),
        )
        .mount(&server)
        .await;
    let output = cli(&server, &config)
        .args(["scans", "get", SCAN_ID, "--verbose", "--output", "json"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(3));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("revoked"));
    assert!(!stderr.contains("fsk_test_secret"));
}

#[test]
fn completions_and_local_validation_work_without_a_server() {
    let config = TempDir::new().unwrap();
    let mut command = Command::cargo_bin("ferriscope").unwrap();
    command
        .env("FERRISCOPE_CONFIG_DIR", config.path())
        .args(["completions", "bash"])
        .assert()
        .success()
        .stdout(predicates::str::contains("ferriscope"));
}

#[tokio::test]
async fn file_backed_login_persists_nonsecret_config_and_private_key() {
    let server = MockServer::start().await;
    let config = TempDir::new().unwrap();
    Mock::given(method("GET"))
        .and(path("/api/cli/session"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "user": {"id": "u", "email": "user@example.com", "name": "User"},
            "organization": {"id": "o", "name": "Org", "slug": "org", "plan": "pro"},
            "role": "developer",
            "permissions": "readwrite"
        })))
        .expect(1)
        .mount(&server)
        .await;
    let mut login = Command::cargo_bin("ferriscope").unwrap();
    login
        .env("FERRISCOPE_API_URL", server.uri())
        .env("FERRISCOPE_CONFIG_DIR", config.path())
        .env_remove("FERRISCOPE_API_KEY")
        .env_remove("FERRISCOPE_API_KEY_FILE")
        .args(["auth", "login", "--api-key-stdin", "--store", "file"])
        .write_stdin("fsk_file_secret\n")
        .assert()
        .success();

    let key_path = config.path().join("credentials/production.key");
    assert_eq!(
        std::fs::read_to_string(&key_path).unwrap(),
        "fsk_file_secret"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(&key_path).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
    let config_text = std::fs::read_to_string(config.path().join("config.toml")).unwrap();
    assert!(!config_text.contains("fsk_file_secret"));

    let mut status = Command::cargo_bin("ferriscope").unwrap();
    status
        .env("FERRISCOPE_API_URL", server.uri())
        .env("FERRISCOPE_CONFIG_DIR", config.path())
        .env_remove("FERRISCOPE_API_KEY")
        .env_remove("FERRISCOPE_API_KEY_FILE")
        .args(["auth", "status", "--output", "json"])
        .assert()
        .success()
        .stdout(predicates::str::contains("credential file"));
    server.verify().await;
}

#[tokio::test]
async fn wait_timeout_does_not_cancel_remote_scan() {
    let server = MockServer::start().await;
    let config = TempDir::new().unwrap();
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200).set_body_json(scan(SCAN_ID, "queued")))
        .mount(&server)
        .await;
    cli(&server, &config)
        .args([
            "scans",
            "wait",
            SCAN_ID,
            "--wait-timeout",
            "1",
            "--poll-interval",
            "1",
        ])
        .assert()
        .code(6)
        .stderr(predicates::str::contains("was not cancelled"))
        .stderr(predicates::str::contains("Resume with"));
}

#[tokio::test]
async fn invalid_environment_output_is_an_error_not_silently_ignored() {
    let server = MockServer::start().await;
    let config = TempDir::new().unwrap();
    cli(&server, &config)
        .env("FERRISCOPE_OUTPUT", "yaml")
        .args(["scans", "list"])
        .assert()
        .code(2)
        .stderr(predicates::str::contains("invalid output format"));
    assert!(server.received_requests().await.unwrap().is_empty());
}
