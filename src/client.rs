use crate::error::CliError;
use chrono::{DateTime, Utc};
use futures_util::StreamExt;
use rand::Rng;
use reqwest::{header, Method, Response, StatusCode, Url};
use secrecy::{ExposeSecret, SecretString};
use serde::de::DeserializeOwned;
use std::time::Duration;

const MAX_JSON_BYTES: usize = 16 * 1024 * 1024;
const DEFAULT_API_PATH: &str = "/api";

#[derive(Debug, Clone, Copy)]
pub struct ClientOptions {
    pub timeout_seconds: u64,
    pub max_retries: u8,
    pub retry_base: Duration,
    pub verbose: bool,
}

pub struct ApiClient {
    base_url: Url,
    api_key: SecretString,
    http: reqwest::Client,
    options: ClientOptions,
}

impl ApiClient {
    pub fn new(
        api_url: &str,
        api_key: SecretString,
        timeout_seconds: u64,
        verbose: bool,
    ) -> Result<Self, CliError> {
        Self::with_options(
            api_url,
            api_key,
            ClientOptions {
                timeout_seconds,
                max_retries: 2,
                retry_base: Duration::from_millis(250),
                verbose,
            },
        )
    }

    pub fn with_options(
        api_url: &str,
        api_key: SecretString,
        options: ClientOptions,
    ) -> Result<Self, CliError> {
        if options.timeout_seconds == 0 {
            return Err(CliError::usage("--timeout must be greater than zero"));
        }
        let base_url = normalize_api_url(api_url)?;
        let timeout = Duration::from_secs(options.timeout_seconds);
        let http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(timeout.min(Duration::from_secs(10)))
            .user_agent(concat!("ferriscope-cli/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|error| {
                CliError::operational(format!("cannot initialize HTTP client: {error}"))
            })?;
        Ok(Self {
            base_url,
            api_key,
            http,
            options,
        })
    }

    pub async fn get<T: DeserializeOwned>(
        &self,
        path: &str,
        query: &[(String, String)],
    ) -> Result<T, CliError> {
        self.request(Method::GET, path, query, None).await
    }

    pub async fn post<T: DeserializeOwned>(
        &self,
        path: &str,
        body: serde_json::Value,
    ) -> Result<T, CliError> {
        self.request(Method::POST, path, &[], Some(body)).await
    }

    pub async fn put<T: DeserializeOwned>(
        &self,
        path: &str,
        body: serde_json::Value,
    ) -> Result<T, CliError> {
        self.request(Method::PUT, path, &[], Some(body)).await
    }

    pub async fn patch<T: DeserializeOwned>(
        &self,
        path: &str,
        body: serde_json::Value,
    ) -> Result<T, CliError> {
        self.request(Method::PATCH, path, &[], Some(body)).await
    }

    pub async fn put_empty(&self, path: &str, body: serde_json::Value) -> Result<(), CliError> {
        let response = self.send(Method::PUT, path, &[], Some(body)).await?;
        let _ = read_limited(response, MAX_JSON_BYTES).await?;
        Ok(())
    }

    pub async fn post_empty(&self, path: &str, body: serde_json::Value) -> Result<(), CliError> {
        let response = self.send(Method::POST, path, &[], Some(body)).await?;
        let _ = read_limited(response, MAX_JSON_BYTES).await?;
        Ok(())
    }

    pub async fn delete(&self, path: &str) -> Result<(), CliError> {
        self.request_empty(Method::DELETE, path).await
    }

    pub async fn request<T: DeserializeOwned>(
        &self,
        method: Method,
        path: &str,
        query: &[(String, String)],
        body: Option<serde_json::Value>,
    ) -> Result<T, CliError> {
        let response = self.send(method, path, query, body).await?;
        let bytes = read_limited(response, MAX_JSON_BYTES).await?;
        if bytes.is_empty() {
            return Err(CliError::operational(
                "API returned an empty response where JSON was expected",
            ));
        }
        serde_json::from_slice(&bytes).map_err(Into::into)
    }

    pub async fn request_empty(&self, method: Method, path: &str) -> Result<(), CliError> {
        let response = self.send(method, path, &[], None).await?;
        let _ = read_limited(response, MAX_JSON_BYTES).await?;
        Ok(())
    }

    pub async fn download(
        &self,
        path: &str,
        query: &[(String, String)],
    ) -> Result<Response, CliError> {
        self.send(Method::GET, path, query, None).await
    }

    pub async fn upload_avatar(
        &self,
        path: &str,
        file_path: &std::path::Path,
    ) -> Result<serde_json::Value, CliError> {
        let bytes = std::fs::read(file_path)?;
        if bytes.len() > 2 * 1024 * 1024 {
            return Err(CliError::usage("avatar must be under 2 MiB"));
        }
        let content_type = match file_path
            .extension()
            .and_then(|extension| extension.to_str())
            .map(str::to_ascii_lowercase)
            .as_deref()
        {
            Some("png") => "image/png",
            Some("jpg" | "jpeg") => "image/jpeg",
            _ => {
                return Err(CliError::usage(
                    "avatar filename must end in .png, .jpg, or .jpeg",
                ))
            }
        };
        let file_name = file_path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| CliError::usage("avatar filename is not valid UTF-8"))?
            .to_string();
        let part = reqwest::multipart::Part::bytes(bytes)
            .file_name(file_name)
            .mime_str(content_type)
            .map_err(|error| CliError::usage(format!("invalid avatar content type: {error}")))?;
        let form = reqwest::multipart::Form::new().part("avatar", part);
        let response = self
            .http
            .post(self.endpoint(path)?)
            .header("X-API-Key", self.api_key.expose_secret())
            .header(header::ACCEPT, "application/json")
            .multipart(form)
            .timeout(Duration::from_secs(self.options.timeout_seconds))
            .send()
            .await
            .map_err(|error| {
                CliError::operational(format!(
                    "avatar upload failed: {error}; the operation may have reached the server"
                ))
            })?;
        if !response.status().is_success() {
            return Err(api_error(response).await);
        }
        let bytes = read_limited(response, MAX_JSON_BYTES).await?;
        serde_json::from_slice(&bytes).map_err(Into::into)
    }

    async fn send(
        &self,
        method: Method,
        path: &str,
        query: &[(String, String)],
        body: Option<serde_json::Value>,
    ) -> Result<Response, CliError> {
        let url = self.endpoint(path)?;
        let idempotent = method == Method::GET || method == Method::HEAD;
        let mut attempt = 0u8;
        loop {
            let mut request = self
                .http
                .request(method.clone(), url.clone())
                .header("X-API-Key", self.api_key.expose_secret())
                .header(header::ACCEPT, "application/json")
                .query(query)
                .timeout(Duration::from_secs(self.options.timeout_seconds));
            if let Some(ref body) = body {
                request = request.json(body);
            }
            if self.options.verbose {
                eprintln!("> {method} {path}");
            }

            let result = request.send().await;
            match result {
                Ok(response) => {
                    let status = response.status();
                    if self.options.verbose {
                        eprintln!("< {status}");
                    }
                    if status.is_success() {
                        return Ok(response);
                    }
                    if status.is_redirection() {
                        return Err(CliError::operational(format!(
                            "API returned {status}; check the configured API URL (automatic redirects are disabled)"
                        )));
                    }
                    let retryable = matches!(
                        status,
                        StatusCode::REQUEST_TIMEOUT | StatusCode::TOO_MANY_REQUESTS
                    ) || status.is_server_error();
                    if idempotent && retryable && attempt < self.options.max_retries {
                        let delay =
                            retry_delay(Some(response.headers()), attempt, self.options.retry_base);
                        let _ = read_limited(response, 1024 * 1024).await;
                        tokio::time::sleep(delay).await;
                        attempt += 1;
                        continue;
                    }
                    return Err(api_error(response).await);
                }
                Err(error) if idempotent && attempt < self.options.max_retries => {
                    let delay = retry_delay(None, attempt, self.options.retry_base);
                    if self.options.verbose {
                        eprintln!(
                            "request failed ({error}); retrying in {}ms",
                            delay.as_millis()
                        );
                    }
                    tokio::time::sleep(delay).await;
                    attempt += 1;
                }
                Err(error) => {
                    return Err(CliError::operational(format!(
                        "request failed: {error}{}",
                        if idempotent {
                            ""
                        } else {
                            "; the operation may have reached the server, so verify its state before retrying"
                        }
                    )))
                }
            }
        }
    }

    fn endpoint(&self, path: &str) -> Result<Url, CliError> {
        if !path.starts_with('/') || path.contains("..") {
            return Err(CliError::operational("invalid internal API path"));
        }
        Url::parse(&format!(
            "{}{}",
            self.base_url.as_str().trim_end_matches('/'),
            path
        ))
        .map_err(|error| CliError::operational(format!("cannot construct API URL: {error}")))
    }
}

pub fn normalize_api_url(value: &str) -> Result<Url, CliError> {
    let value = value.trim();
    let mut url = Url::parse(value)
        .map_err(|error| CliError::usage(format!("invalid API URL '{value}': {error}")))?;
    if url.host_str().is_none() || !matches!(url.scheme(), "http" | "https") {
        return Err(CliError::usage("API URL must be an absolute HTTP(S) URL"));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(CliError::usage("API URL must not contain credentials"));
    }
    if url.query().is_some() || url.fragment().is_some() {
        return Err(CliError::usage(
            "API URL must not contain a query or fragment",
        ));
    }
    let loopback = match url.host() {
        Some(url::Host::Domain(domain)) => domain == "localhost",
        Some(url::Host::Ipv4(address)) => address.is_loopback(),
        Some(url::Host::Ipv6(address)) => address.is_loopback(),
        None => false,
    };
    if url.scheme() == "http" && !loopback {
        return Err(CliError::usage(
            "plain HTTP is allowed only for loopback development URLs",
        ));
    }
    let path = url.path().trim_end_matches('/').to_string();
    let path = if path.is_empty() {
        DEFAULT_API_PATH
    } else {
        &path
    };
    url.set_path(path);
    Ok(url)
}

async fn read_limited(response: Response, limit: usize) -> Result<Vec<u8>, CliError> {
    if response
        .content_length()
        .is_some_and(|length| length > limit as u64)
    {
        return Err(CliError::operational(format!(
            "API response exceeds the {} MiB safety limit",
            limit / (1024 * 1024)
        )));
    }
    let mut stream = response.bytes_stream();
    let mut bytes = Vec::new();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|error| {
            CliError::operational(format!("failed reading API response: {error}"))
        })?;
        if bytes.len().saturating_add(chunk.len()) > limit {
            return Err(CliError::operational(format!(
                "API response exceeds the {} MiB safety limit",
                limit / (1024 * 1024)
            )));
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

async fn api_error(response: Response) -> CliError {
    let status = response.status();
    let bytes = read_limited(response, 1024 * 1024)
        .await
        .unwrap_or_default();
    let parsed = serde_json::from_slice::<serde_json::Value>(&bytes).ok();
    let message = parsed
        .as_ref()
        .and_then(|value| value.get("error"))
        .and_then(serde_json::Value::as_str)
        .map(str::to_string)
        .or_else(|| {
            let text = String::from_utf8_lossy(&bytes);
            let text = text.trim();
            (!text.is_empty()).then(|| text.chars().take(500).collect())
        })
        .unwrap_or_else(|| {
            status
                .canonical_reason()
                .unwrap_or("API request failed")
                .to_string()
        });
    let message = format!("HTTP {}: {message}", status.as_u16());
    match status {
        StatusCode::TOO_MANY_REQUESTS
            if message.to_ascii_lowercase().contains("scan hours")
                || message.to_ascii_lowercase().contains("quota") =>
        {
            CliError::Auth(message)
        }
        StatusCode::UNAUTHORIZED | StatusCode::PAYMENT_REQUIRED | StatusCode::FORBIDDEN => {
            CliError::Auth(message)
        }
        StatusCode::NOT_FOUND => CliError::NotFound(message),
        StatusCode::BAD_REQUEST | StatusCode::UNPROCESSABLE_ENTITY | StatusCode::CONFLICT => {
            CliError::Usage(message)
        }
        _ => CliError::Operational(message),
    }
}

fn retry_delay(headers: Option<&header::HeaderMap>, attempt: u8, base: Duration) -> Duration {
    if let Some(value) = headers
        .and_then(|headers| headers.get(header::RETRY_AFTER))
        .and_then(|value| value.to_str().ok())
    {
        let seconds = value.parse::<u64>().ok().or_else(|| {
            DateTime::parse_from_rfc2822(value)
                .ok()
                .map(|date| (date.with_timezone(&Utc) - Utc::now()).num_seconds().max(0) as u64)
        });
        if let Some(seconds) = seconds {
            return Duration::from_secs(seconds.min(60));
        }
    }
    let multiplier = 1u32 << attempt.min(5);
    let cap = base.saturating_mul(multiplier);
    let jitter = rand::thread_rng().gen_range(0..=cap.as_millis().min(u64::MAX as u128) as u64);
    Duration::from_millis(jitter).min(Duration::from_secs(60))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_api_urls() {
        assert_eq!(
            normalize_api_url("https://api.ferriscope.dev")
                .unwrap()
                .as_str(),
            "https://api.ferriscope.dev/api"
        );
        assert_eq!(
            normalize_api_url("https://api.ferriscope.dev/api/")
                .unwrap()
                .as_str(),
            "https://api.ferriscope.dev/api"
        );
        assert_eq!(
            normalize_api_url("http://localhost:3000").unwrap().as_str(),
            "http://localhost:3000/api"
        );
        assert_eq!(
            normalize_api_url("http://[::1]:3000/").unwrap().as_str(),
            "http://[::1]:3000/api"
        );
        assert_eq!(
            normalize_api_url("https://example.com/proxy/api/")
                .unwrap()
                .as_str(),
            "https://example.com/proxy/api"
        );
    }

    #[test]
    fn rejects_unsafe_api_urls() {
        for value in [
            "http://api.ferriscope.dev",
            "https://user:password@example.com",
            "https://example.com/api?token=secret",
            "https://example.com/api#fragment",
            "ftp://example.com",
            "not a URL",
            "",
        ] {
            assert!(normalize_api_url(value).is_err(), "{value}");
        }
    }

    #[test]
    fn retry_after_is_bounded_and_supports_http_dates() {
        let mut headers = header::HeaderMap::new();
        headers.insert(header::RETRY_AFTER, header::HeaderValue::from_static("120"));
        assert_eq!(
            retry_delay(Some(&headers), 0, Duration::from_millis(1)),
            Duration::from_secs(60)
        );
        headers.insert(header::RETRY_AFTER, header::HeaderValue::from_static("0"));
        assert_eq!(
            retry_delay(Some(&headers), 0, Duration::from_millis(1)),
            Duration::ZERO
        );
        headers.insert(
            header::RETRY_AFTER,
            header::HeaderValue::from_str(&chrono::DateTime::to_rfc2822(
                &(Utc::now() + chrono::Duration::seconds(2)),
            ))
            .unwrap(),
        );
        assert!(retry_delay(Some(&headers), 0, Duration::from_millis(1)) <= Duration::from_secs(2));
    }

    #[test]
    fn exponential_delay_never_exceeds_one_minute() {
        for attempt in 0..20 {
            assert!(retry_delay(None, attempt, Duration::from_secs(60)) <= Duration::from_secs(60));
        }
    }
}
