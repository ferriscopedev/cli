use assert_cmd::Command;
use serde_json::{json, Value};
use tempfile::TempDir;
use wiremock::{
    matchers::{body_json, method, path, query_param},
    Mock, MockServer, ResponseTemplate,
};

const ACCOUNT_ID: &str = "990e8400-e29b-41d4-a716-446655440000";
const OTHER_ACCOUNT_ID: &str = "aa0e8400-e29b-41d4-a716-446655440000";
const MONITOR_ID: &str = "bb0e8400-e29b-41d4-a716-446655440000";
const EVENT_ID: &str = "cc0e8400-e29b-41d4-a716-446655440000";
const OTHER_EVENT_ID: &str = "dd0e8400-e29b-41d4-a716-446655440000";
const ADDRESS: &str = "TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA";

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

fn account(id: &str) -> Value {
    json!({
        "id": id,
        "org_id": "ee0e8400-e29b-41d4-a716-446655440000",
        "address": ADDRESS,
        "cluster": "mainnet",
        "rpc_url": "https://api.mainnet-beta.solana.com",
        "name": "treasury",
        "account_kind": "generic",
        "alert_rule_count": 2,
        "last_lamports": "1000000000",
        "last_owner": "11111111111111111111111111111111",
        "last_data_hash": "abc123",
        "last_data_size": 16,
        "last_executable": false,
        "last_rent_epoch": "0",
        "last_observed_slot": 42,
        "decoded_state": null,
        "last_checked_at": "2026-01-01T00:00:00Z",
        "last_changed_at": null,
        "poll_interval_seconds": 60,
        "next_check_at": "2027-01-01T00:00:00Z",
        "closed_at": null,
        "is_active": true,
        "failure_count": 0,
        "last_error": null,
        "created_at": "2026-01-01T00:00:00Z",
        "updated_at": "2026-01-01T00:00:00Z",
        "future_field": "preserved"
    })
}

fn event(id: &str) -> Value {
    json!({
        "id": id,
        "event_type": "account.balance_changed",
        "payload": {"direction": "decrease", "absolute_delta_lamports": "100"},
        "created_at": "2026-01-02T00:00:00Z"
    })
}

#[tokio::test]
async fn preview_and_create_account_use_exact_api_contracts() {
    let server = MockServer::start().await;
    let config = TempDir::new().unwrap();
    Mock::given(method("POST"))
        .and(path("/api/monitored-accounts/preview"))
        .and(body_json(json!({
            "address": ADDRESS,
            "name": "treasury",
            "cluster": "custom",
            "rpc_url": "https://rpc.example.com"
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "address": ADDRESS,
            "account_kind": "generic",
            "owner": "11111111111111111111111111111111",
            "lamports": "1000000000",
            "decoded_state": null
        })))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/api/monitored-accounts"))
        .and(body_json(json!({
            "address": ADDRESS,
            "name": "treasury",
            "cluster": "mainnet",
            "rpc_url": null
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(account(ACCOUNT_ID)))
        .expect(1)
        .mount(&server)
        .await;

    let preview = cli(&server, &config)
        .args([
            "account-watch",
            "preview",
            "--address",
            ADDRESS,
            "--name",
            "treasury",
            "--cluster",
            "custom",
            "--rpc-url",
            "https://rpc.example.com",
            "--output",
            "json",
        ])
        .output()
        .unwrap();
    assert!(
        preview.status.success(),
        "{}",
        String::from_utf8_lossy(&preview.stderr)
    );
    assert_eq!(
        serde_json::from_slice::<Value>(&preview.stdout).unwrap()["lamports"],
        "1000000000"
    );

    let created = cli(&server, &config)
        .args([
            "account-watch",
            "create",
            "--address",
            ADDRESS,
            "--name",
            "treasury",
            "--output",
            "json",
        ])
        .output()
        .unwrap();
    assert!(
        created.status.success(),
        "{}",
        String::from_utf8_lossy(&created.stderr)
    );
    let value: Value = serde_json::from_slice(&created.stdout).unwrap();
    assert_eq!(value["alert_rule_count"], 2);
    assert_eq!(value["future_field"], "preserved");
    server.verify().await;
}

#[tokio::test]
async fn lists_all_account_pages_with_filters_and_clean_json() {
    let server = MockServer::start().await;
    let config = TempDir::new().unwrap();
    for (page, id) in [(1, ACCOUNT_ID), (2, OTHER_ACCOUNT_ID)] {
        Mock::given(method("GET"))
            .and(path("/api/monitored-accounts"))
            .and(query_param("page", page.to_string()))
            .and(query_param("limit", "1"))
            .and(query_param("active", "true"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "accounts": [account(id)],
                "total": 2,
                "page": page,
                "limit": 1
            })))
            .expect(1)
            .mount(&server)
            .await;
    }
    let output = cli(&server, &config)
        .args([
            "account-watch",
            "list",
            "--active",
            "true",
            "--all",
            "--limit",
            "1",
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
    assert_eq!(value["accounts"].as_array().unwrap().len(), 2);
    assert_eq!(value["page"], 2);
    server.verify().await;
}

#[tokio::test]
async fn account_lifecycle_sends_explicit_update_values() {
    let server = MockServer::start().await;
    let config = TempDir::new().unwrap();
    for body in [
        json!({"name": "renamed", "is_active": true}),
        json!({"is_active": false}),
        json!({"is_active": true}),
    ] {
        Mock::given(method("PUT"))
            .and(path(format!("/api/monitored-accounts/{ACCOUNT_ID}")))
            .and(body_json(body))
            .respond_with(ResponseTemplate::new(200).set_body_json(account(ACCOUNT_ID)))
            .expect(1)
            .mount(&server)
            .await;
    }
    for arguments in [
        vec![
            "update", ACCOUNT_ID, "--name", "renamed", "--active", "true",
        ],
        vec!["pause", ACCOUNT_ID],
        vec!["resume", ACCOUNT_ID],
    ] {
        cli(&server, &config)
            .args(["account-watch"])
            .args(arguments)
            .args(["--output", "json"])
            .assert()
            .success();
    }
    server.verify().await;
}

#[tokio::test]
async fn fetches_account_events_and_linked_rules_for_both_watch_types() {
    let server = MockServer::start().await;
    let config = TempDir::new().unwrap();
    for (page, id) in [(1, EVENT_ID), (2, OTHER_EVENT_ID)] {
        Mock::given(method("GET"))
            .and(path(format!("/api/monitored-accounts/{ACCOUNT_ID}/events")))
            .and(query_param("page", page.to_string()))
            .and(query_param("limit", "1"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "events": [event(id)], "total": 2, "page": page, "limit": 1
            })))
            .expect(1)
            .mount(&server)
            .await;
    }
    let rules = json!([{
        "id": "ff0e8400-e29b-41d4-a716-446655440000",
        "name": "watch changes",
        "detection_configs": {
            ACCOUNT_ID: [{"type": "balance_change", "direction": "decrease"}]
        }
    }]);
    for resource_id in [ACCOUNT_ID, MONITOR_ID] {
        let collection = if resource_id == ACCOUNT_ID {
            "monitored-accounts"
        } else {
            "monitored-programs"
        };
        Mock::given(method("GET"))
            .and(path(format!("/api/{collection}/{resource_id}/alert-rules")))
            .respond_with(ResponseTemplate::new(200).set_body_json(rules.clone()))
            .expect(1)
            .mount(&server)
            .await;
    }

    let events = cli(&server, &config)
        .args([
            "account-watch",
            "events",
            ACCOUNT_ID,
            "--all",
            "--limit",
            "1",
            "--output",
            "json",
        ])
        .output()
        .unwrap();
    assert!(
        events.status.success(),
        "{}",
        String::from_utf8_lossy(&events.stderr)
    );
    assert_eq!(
        serde_json::from_slice::<Value>(&events.stdout).unwrap()["events"]
            .as_array()
            .unwrap()
            .len(),
        2
    );

    for (group, id) in [("account-watch", ACCOUNT_ID), ("monitors", MONITOR_ID)] {
        let output = cli(&server, &config)
            .args([group, "alert-rules", id, "--output", "json"])
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(
            serde_json::from_slice::<Value>(&output.stdout).unwrap()[0]["name"],
            "watch changes"
        );
    }
    server.verify().await;
}

#[tokio::test]
async fn account_deletion_requires_confirmation_and_uses_resource_identity() {
    let server = MockServer::start().await;
    let config = TempDir::new().unwrap();
    Mock::given(method("GET"))
        .and(path(format!("/api/monitored-accounts/{ACCOUNT_ID}")))
        .respond_with(ResponseTemplate::new(200).set_body_json(account(ACCOUNT_ID)))
        .expect(2)
        .mount(&server)
        .await;
    Mock::given(method("DELETE"))
        .and(path(format!("/api/monitored-accounts/{ACCOUNT_ID}")))
        .respond_with(ResponseTemplate::new(204))
        .expect(1)
        .mount(&server)
        .await;
    cli(&server, &config)
        .args(["account-watch", "delete", ACCOUNT_ID, "--no-input"])
        .assert()
        .code(2);
    cli(&server, &config)
        .args(["account-watch", "delete", ACCOUNT_ID, "--yes"])
        .assert()
        .success();
    server.verify().await;
}

#[tokio::test]
async fn account_watch_rejects_invalid_arguments_before_network_io() {
    let server = MockServer::start().await;
    let config = TempDir::new().unwrap();
    for arguments in [
        vec!["account-watch", "create", "--address", "invalid"],
        vec![
            "account-watch",
            "preview",
            "--address",
            ADDRESS,
            "--rpc-url",
            "https://rpc.example.com",
        ],
        vec!["account-watch", "update", ACCOUNT_ID],
        vec!["account-watch", "events", ACCOUNT_ID, "--page", "0"],
        vec!["account-watch", "list", "--all", "--page", "2"],
    ] {
        cli(&server, &config).args(arguments).assert().code(2);
    }
    assert!(server.received_requests().await.unwrap().is_empty());
}
