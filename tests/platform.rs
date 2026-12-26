use assert_cmd::Command;
use serde_json::{json, Value};
use tempfile::TempDir;
use wiremock::{
    matchers::{body_json, method, path, query_param},
    Mock, MockServer, ResponseTemplate,
};

const SCAN_ID: &str = "550e8400-e29b-41d4-a716-446655440000";
const FINDING_ID: &str = "770e8400-e29b-41d4-a716-446655440000";
const USER_ID: &str = "990e8400-e29b-41d4-a716-446655440000";
const ORG_ID: &str = "aa0e8400-e29b-41d4-a716-446655440000";
const RESOURCE_ID: &str = "bb0e8400-e29b-41d4-a716-446655440000";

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

fn finding() -> Value {
    json!({
        "id": FINDING_ID,
        "project_key": "project",
        "finding_name": "Unsafe arithmetic",
        "file_path": "src/lib.rs",
        "line_number": 42,
        "category": "security",
        "severity": "high",
        "status": "accepted_risk",
        "disposition": "accepted_risk",
        "regressed": false,
        "note": "Compensating controls",
        "reason_code": "compensating_control",
        "evidence": [{"kind": "ticket", "value": "SEC-123"}],
        "review_state": "current",
        "assessment_version": 2,
        "expires_at": "2099-01-01T00:00:00Z",
        "occurrence_count": 1,
        "first_seen_at": "2026-01-01T00:00:00Z",
        "last_seen_at": "2026-01-01T00:00:00Z",
        "latest_scan": null
    })
}

#[tokio::test]
async fn analytics_commands_use_current_query_contracts() {
    let server = MockServer::start().await;
    let config = TempDir::new().unwrap();
    Mock::given(method("GET"))
        .and(path("/api/scans/stats"))
        .and(query_param("project", "project"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "total_audits": 2, "completed_audits": 1, "total_findings": 3,
            "avg_score": 91.5, "total_schedules": 1
        })))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/scans/trends"))
        .and(query_param("granularity", "month"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"data": []})))
        .expect(1)
        .mount(&server)
        .await;
    cli(&server, &config)
        .args(["scans", "stats", "--project", "project", "--output", "json"])
        .assert()
        .success();
    cli(&server, &config)
        .args([
            "scans",
            "trends",
            "--granularity",
            "month",
            "--output",
            "json",
        ])
        .assert()
        .success();
    server.verify().await;
}

#[tokio::test]
async fn sharing_and_scan_status_commands_send_exact_requests() {
    let server = MockServer::start().await;
    let config = TempDir::new().unwrap();
    let link = json!({
        "id": RESOURCE_ID, "scan_id": SCAN_ID, "slug": "shared",
        "url": "https://example.com/public/audit/shared", "expires_at": null,
        "created_at": "2026-01-01T00:00:00Z"
    });
    Mock::given(method("POST"))
        .and(path(format!("/api/scans/{SCAN_ID}/share")))
        .and(body_json(json!({"expires_in_hours": 2})))
        .respond_with(ResponseTemplate::new(200).set_body_json(link))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("PUT"))
        .and(path(format!("/api/scans/{SCAN_ID}/statuses/finding-key")))
        .and(body_json(
            json!({"status": "acknowledged", "note": "reviewed"}),
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "id": RESOURCE_ID, "scan_id": SCAN_ID, "finding_id": "finding-key",
            "status": "acknowledged", "note": "reviewed", "updated_at": "2026-01-01T00:00:00Z"
        })))
        .expect(1)
        .mount(&server)
        .await;
    cli(&server, &config)
        .args([
            "scans",
            "share",
            SCAN_ID,
            "--expires-in-hours",
            "2",
            "--output",
            "json",
        ])
        .assert()
        .success();
    cli(&server, &config)
        .args([
            "scans",
            "set-finding-status",
            SCAN_ID,
            "finding-key",
            "acknowledged",
            "--note",
            "reviewed",
            "--output",
            "json",
        ])
        .assert()
        .success();
    server.verify().await;
}

#[tokio::test]
async fn finding_review_serializes_rationale_evidence_and_version() {
    let server = MockServer::start().await;
    let config = TempDir::new().unwrap();
    Mock::given(method("PUT"))
        .and(path(format!(
            "/api/project-findings/{FINDING_ID}/assessment"
        )))
        .and(body_json(json!({
            "disposition": "accepted_risk",
            "note": "Compensating controls are documented.",
            "reason_code": "compensating_control",
            "evidence": [{"kind": "ticket", "value": "SEC-123"}],
            "expires_at": "2099-01-01T00:00:00+00:00",
            "expected_version": 1
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(finding()))
        .expect(1)
        .mount(&server)
        .await;
    cli(&server, &config)
        .args([
            "findings",
            "review",
            FINDING_ID,
            "accepted-risk",
            "--note",
            "Compensating controls are documented.",
            "--reason-code",
            "compensating_control",
            "--evidence",
            "ticket=SEC-123",
            "--expires-at",
            "2099-01-01T00:00:00Z",
            "--expected-version",
            "1",
            "--output",
            "json",
        ])
        .assert()
        .success();
    server.verify().await;
}

#[tokio::test]
async fn finding_assignment_requires_one_target_and_serializes_external_fields() {
    let server = MockServer::start().await;
    let config = TempDir::new().unwrap();
    cli(&server, &config)
        .args(["findings", "assign", FINDING_ID])
        .assert()
        .code(2);
    assert!(server.received_requests().await.unwrap().is_empty());

    Mock::given(method("POST"))
        .and(path(format!("/api/project-findings/{FINDING_ID}/assign")))
        .and(body_json(json!({
            "assignee_user_id": null,
            "github_assignee_login": null,
            "github_issue_title": null,
            "github_issue_body": null,
            "jira_assignee_account_id": "account-1",
            "jira_assignee_display_name": null,
            "jira_assignee_avatar_url": null,
            "jira_project_key": "SEC",
            "jira_issue_type": "Bug",
            "jira_priority": "High",
            "linear_assignee_id": null,
            "linear_assignee_name": null,
            "linear_assignee_avatar_url": null,
            "linear_team_id": null
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(finding()))
        .expect(1)
        .mount(&server)
        .await;
    cli(&server, &config)
        .args([
            "findings",
            "assign",
            FINDING_ID,
            "--jira-account-id",
            "account-1",
            "--jira-project-key",
            "SEC",
            "--jira-issue-type",
            "Bug",
            "--jira-priority",
            "High",
            "--output",
            "json",
        ])
        .assert()
        .success();
    server.verify().await;
}

#[tokio::test]
async fn organization_and_billing_commands_match_request_models() {
    let server = MockServer::start().await;
    let config = TempDir::new().unwrap();
    Mock::given(method("POST"))
        .and(path("/api/organizations"))
        .and(body_json(json!({"name": "Security", "slug": "security"})))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"id": ORG_ID})))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path(format!("/api/organizations/{ORG_ID}/subscribe")))
        .and(body_json(json!({
            "payment_method_id": "pm_123", "tier": "business", "yearly": true,
            "billing_email": "billing@example.com"
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"status": "active"})))
        .expect(1)
        .mount(&server)
        .await;
    cli(&server, &config)
        .args([
            "org", "create", "--name", "Security", "--slug", "security", "--output", "json",
        ])
        .assert()
        .success();
    cli(&server, &config)
        .args([
            "billing",
            "subscribe",
            ORG_ID,
            "--payment-method-id",
            "pm_123",
            "--tier",
            "business",
            "--yearly",
            "--billing-email",
            "billing@example.com",
            "--output",
            "json",
        ])
        .assert()
        .success();
    server.verify().await;
}

#[tokio::test]
async fn webhook_and_alert_commands_preserve_json_payloads() {
    let server = MockServer::start().await;
    let config = TempDir::new().unwrap();
    Mock::given(method("POST"))
        .and(path("/api/webhooks"))
        .and(body_json(
            json!({"url": "https://example.com/hook", "secret": "secret"}),
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"id": RESOURCE_ID})))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/api/alert-rules"))
        .and(body_json(json!({
            "name": "CI failures", "event_types": ["scan.failed"],
            "channels": {"in_app": true},
            "filters": {"repository_urls": ["https://github.com/acme/protocol"]}
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"id": RESOURCE_ID})))
        .expect(1)
        .mount(&server)
        .await;
    cli(&server, &config)
        .args([
            "webhooks",
            "create",
            "--url",
            "https://example.com/hook",
            "--secret",
            "secret",
            "--output",
            "json",
        ])
        .assert()
        .success();
    cli(&server, &config)
        .args([
            "alert-rules",
            "create",
            "--name",
            "CI failures",
            "--event-types",
            "scan.failed",
            "--channels",
            "{\"in_app\":true}",
            "--filters",
            "{\"repository_urls\":[\"https://github.com/acme/protocol\"]}",
            "--output",
            "json",
        ])
        .assert()
        .success();
    server.verify().await;
}

#[tokio::test]
async fn integration_and_profile_mutations_allow_empty_success_responses() {
    let server = MockServer::start().await;
    let config = TempDir::new().unwrap();
    Mock::given(method("PUT"))
        .and(path("/api/integrations/jira"))
        .and(body_json(json!({"default_project_key": "SEC"})))
        .respond_with(ResponseTemplate::new(204))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("PUT"))
        .and(path("/api/users/me"))
        .and(body_json(json!({
            "username": null, "firstname": null, "lastname": null, "email": null,
            "job_title": "Security Engineer", "company": null, "use_case": null
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"id": USER_ID})))
        .expect(1)
        .mount(&server)
        .await;
    cli(&server, &config)
        .args([
            "integrations",
            "jira-update",
            "--default-project-key",
            "SEC",
        ])
        .assert()
        .success();
    cli(&server, &config)
        .args([
            "user",
            "update",
            "--job-title",
            "Security Engineer",
            "--output",
            "json",
        ])
        .assert()
        .success();
    server.verify().await;
}

#[tokio::test]
async fn alert_rules_preserve_account_detection_configs() {
    let server = MockServer::start().await;
    let config = TempDir::new().unwrap();
    let filters = json!({"monitored_account_ids": [RESOURCE_ID]});
    let detection_configs = json!({
        RESOURCE_ID: [
            {
                "type": "balance_change",
                "direction": "decrease",
                "min_lamports": "1000",
                "min_percent": 1.5
            },
            {"type": "owner_change"}
        ]
    });
    Mock::given(method("POST"))
        .and(path("/api/alert-rules"))
        .and(body_json(json!({
            "name": "Account changes",
            "event_types": ["account.balance_changed", "account.owner_changed"],
            "channels": {"in_app": true},
            "filters": filters,
            "detection_configs": detection_configs
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"id": RESOURCE_ID})))
        .expect(1)
        .mount(&server)
        .await;
    let updated_configs = json!({RESOURCE_ID: [{"type": "outflow", "min_lamports": "5000"}]});
    Mock::given(method("PUT"))
        .and(path(format!("/api/alert-rules/{RESOURCE_ID}")))
        .and(body_json(json!({
            "name": null,
            "event_types": null,
            "channels": null,
            "filters": null,
            "active": null,
            "detection_configs": updated_configs
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"id": RESOURCE_ID})))
        .expect(1)
        .mount(&server)
        .await;

    cli(&server, &config)
        .args([
            "alert-rules",
            "create",
            "--name",
            "Account changes",
            "--event-types",
            "account.balance_changed,account.owner_changed",
            "--channels",
            "{\"in_app\":true}",
            "--filters",
            &filters.to_string(),
            "--detection-configs",
            &detection_configs.to_string(),
            "--output",
            "json",
        ])
        .assert()
        .success();
    cli(&server, &config)
        .args([
            "alert-rules",
            "update",
            RESOURCE_ID,
            "--detection-configs",
            &updated_configs.to_string(),
            "--output",
            "json",
        ])
        .assert()
        .success();
    server.verify().await;
}
