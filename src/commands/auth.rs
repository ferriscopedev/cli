use super::Runtime;
use crate::{
    cli::{AuthCommand, GlobalArgs},
    client::ApiClient,
    credentials,
    error::CliError,
    models::Session,
    output::Printer,
};
use secrecy::SecretString;
use std::io::{IsTerminal, Read};

pub async fn run(global: GlobalArgs, command: AuthCommand) -> Result<(), CliError> {
    let mut runtime = Runtime::load(global)?;
    let printer = Printer::new(runtime.output, runtime.global.quiet);
    match command {
        AuthCommand::Login {
            api_key_stdin,
            store,
        } => {
            let value = if api_key_stdin {
                let mut value = String::new();
                std::io::stdin().read_to_string(&mut value)?;
                value
            } else {
                if runtime.global.no_input || !std::io::stdin().is_terminal() {
                    return Err(CliError::usage(
                        "interactive login requires a terminal; use --api-key-stdin or FERRISCOPE_API_KEY",
                    ));
                }
                rpassword::prompt_password("API key: ")?
            };
            if value.trim().is_empty() {
                return Err(CliError::Auth("API key cannot be empty".to_string()));
            }
            let client = ApiClient::new(
                &runtime.api_url,
                SecretString::new(value.trim().to_string()),
                runtime.global.timeout,
                runtime.global.verbose > 0,
            )?;
            let session: Session = client.get("/cli/session", &[]).await?;
            let source = credentials::store(&runtime.profile, &runtime.api_url, &value, store)?;
            runtime
                .config
                .set_profile(&runtime.profile, runtime.api_url.clone());
            runtime.config.save()?;
            printer.message(format!(
                "Authenticated as {} in {} ({}). Key stored in {}.",
                session.user.email,
                session.organization.name,
                session.permissions,
                source.as_str()
            ));
            Ok(())
        }
        AuthCommand::Status { verify } => {
            let credential = credentials::resolve(&runtime.profile, &runtime.api_url)?;
            let session = if verify {
                let client = ApiClient::new(
                    &runtime.api_url,
                    credential.secret,
                    runtime.global.timeout,
                    runtime.global.verbose > 0,
                )?;
                Some(client.get::<Session>("/cli/session", &[]).await?)
            } else {
                None
            };
            let redacted = if session.is_some() {
                "verified (redacted)".to_string()
            } else {
                let credential = credentials::resolve(&runtime.profile, &runtime.api_url)?;
                credentials::redacted(&credential.secret)
            };
            let value = serde_json::json!({
                "profile": runtime.profile,
                "api_url": runtime.api_url,
                "credential": redacted,
                "source": credential.source.as_str(),
                "session": session,
            });
            let table_value = value.clone();
            printer.print(&value, || {
                let mut table = Printer::table();
                table.set_header(["Field", "Value"]);
                for (key, value) in table_value.as_object().into_iter().flatten() {
                    let value = match value {
                        serde_json::Value::String(value) => value.clone(),
                        serde_json::Value::Null => "not verified".to_string(),
                        other => other.to_string(),
                    };
                    table.add_row([key, &value]);
                }
                table
            })
        }
        AuthCommand::Logout => {
            credentials::remove(&runtime.profile, &runtime.api_url)?;
            printer.message(format!(
                "Removed locally stored credentials for profile '{}'. The API key was not revoked.",
                runtime.profile
            ));
            if std::env::var_os("FERRISCOPE_API_KEY").is_some()
                || std::env::var_os("FERRISCOPE_API_KEY_FILE").is_some()
            {
                printer.message("An environment-provided API key is still active.");
            }
            Ok(())
        }
    }
}
