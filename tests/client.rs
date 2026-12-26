use ferriscope_cli::{
    client::{ApiClient, ClientOptions},
    error::CliError,
};
use reqwest::Method;
use secrecy::SecretString;
use std::time::Duration;
use wiremock::{
    matchers::{header, method, path, query_param},
    Mock, MockServer, ResponseTemplate,
};

fn client(server: &MockServer, max_retries: u8) -> ApiClient {
    ApiClient::with_options(
        &server.uri(),
        SecretString::new("fsk_test_secret".to_string()),
        ClientOptions {
            timeout_seconds: 2,
            max_retries,
            retry_base: Duration::from_millis(1),
            verbose: false,
        },
    )
    .unwrap()
}

#[tokio::test]
async fn sends_api_key_and_retries_idempotent_server_failures() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/scans"))
        .and(header("X-API-Key", "fsk_test_secret"))
        .respond_with(ResponseTemplate::new(500).set_body_string("temporary"))
        .up_to_n_times(1)
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/scans"))
        .and(query_param("search", "hello world"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"ok": true})))
        .expect(1)
        .mount(&server)
        .await;

    let value: serde_json::Value = client(&server, 2)
        .get(
            "/scans",
            &[("search".to_string(), "hello world".to_string())],
        )
        .await
        .unwrap();
    assert_eq!(value["ok"], true);
    server.verify().await;
}

#[tokio::test]
async fn retries_rate_limits_and_honors_zero_retry_after() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/scans"))
        .respond_with(ResponseTemplate::new(429).insert_header("Retry-After", "0"))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/scans"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"ok": true})))
        .expect(1)
        .mount(&server)
        .await;
    let value: serde_json::Value = client(&server, 1).get("/scans", &[]).await.unwrap();
    assert_eq!(value["ok"], true);
    server.verify().await;
}

#[tokio::test]
async fn never_retries_mutations() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/scans"))
        .respond_with(ResponseTemplate::new(500).set_body_string("failure"))
        .expect(1)
        .mount(&server)
        .await;
    let error = client(&server, 3)
        .post::<serde_json::Value>("/scans", serde_json::json!({"name": "test"}))
        .await
        .unwrap_err();
    assert!(matches!(error, CliError::Operational(_)));
    server.verify().await;
}

#[tokio::test]
async fn maps_http_errors_to_stable_categories() {
    for (status, expected) in [
        (400, 2),
        (409, 2),
        (422, 2),
        (401, 3),
        (402, 3),
        (403, 3),
        (404, 4),
        (429, 7),
        (500, 7),
    ] {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/api/test"))
            .respond_with(
                ResponseTemplate::new(status)
                    .set_body_json(serde_json::json!({"error": "problem"})),
            )
            .mount(&server)
            .await;
        let error = client(&server, 0)
            .get::<serde_json::Value>("/test", &[])
            .await
            .unwrap_err();
        assert_eq!(error.exit_code(), expected, "HTTP {status}");
        assert!(error.to_string().contains("problem"));
    }
}

#[tokio::test]
async fn scan_quota_rate_limits_use_authorization_exit_code() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(429).set_body_json(serde_json::json!({
            "error": "Hourly rate limit exceeded: 1 scan hours per hour"
        })))
        .mount(&server)
        .await;
    let error = client(&server, 0)
        .get::<serde_json::Value>("/scans", &[])
        .await
        .unwrap_err();
    assert_eq!(error.exit_code(), 3);
}

#[tokio::test]
async fn handles_plain_errors_redirects_empty_and_malformed_responses() {
    for (status, body, expected_fragment) in [
        (400, "plain validation error", "plain validation error"),
        (500, "<html>proxy failure</html>", "proxy failure"),
    ] {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(status).set_body_string(body))
            .mount(&server)
            .await;
        let error = client(&server, 0)
            .get::<serde_json::Value>("/test", &[])
            .await
            .unwrap_err();
        assert!(error.to_string().contains(expected_fragment));
    }

    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(
            ResponseTemplate::new(302).insert_header("Location", "https://example.com/stolen"),
        )
        .mount(&server)
        .await;
    let error = client(&server, 2)
        .get::<serde_json::Value>("/test", &[])
        .await
        .unwrap_err();
    assert!(error.to_string().contains("redirects are disabled"));

    for body in ["", "not-json"] {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(200).set_body_string(body))
            .mount(&server)
            .await;
        let error = client(&server, 0)
            .get::<serde_json::Value>("/test", &[])
            .await
            .unwrap_err();
        assert_eq!(error.exit_code(), 7);
    }
}

#[tokio::test]
async fn enforces_json_response_size_limit() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(vec![b' '; 16 * 1024 * 1024 + 1]))
        .mount(&server)
        .await;
    let error = client(&server, 0)
        .get::<serde_json::Value>("/large", &[])
        .await
        .unwrap_err();
    assert!(error.to_string().contains("safety limit"));
}

#[tokio::test]
async fn no_content_is_valid_only_for_empty_requests() {
    let server = MockServer::start().await;
    Mock::given(method("DELETE"))
        .respond_with(ResponseTemplate::new(204))
        .mount(&server)
        .await;
    client(&server, 0)
        .request_empty(Method::DELETE, "/resource")
        .await
        .unwrap();
}
