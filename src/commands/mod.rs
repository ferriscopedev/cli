pub mod account_watch;
pub mod admin;
pub mod auth;
pub mod common;
pub mod findings;
pub mod monitors;
pub mod platform;
pub mod scans;
pub mod schedules;
pub mod usage;

use crate::{
    cli::{GlobalArgs, OutputFormat},
    client::ApiClient,
    config::LoadedConfig,
    credentials,
    error::CliError,
};
use clap::CommandFactory;

pub fn completions(shell: clap_complete::Shell) {
    let mut command = crate::cli::Cli::command();
    clap_complete::generate(shell, &mut command, "ferriscope", &mut std::io::stdout());
}

pub struct Runtime {
    pub global: GlobalArgs,
    pub config: LoadedConfig,
    pub profile: String,
    pub api_url: String,
    pub output: OutputFormat,
}

impl Runtime {
    pub fn load(global: GlobalArgs) -> Result<Self, CliError> {
        let config = LoadedConfig::load()?;
        let profile = global
            .profile
            .clone()
            .or_else(|| std::env::var("FERRISCOPE_PROFILE").ok())
            .unwrap_or_else(|| config.default_profile().to_string());
        credentials::validate_profile(&profile)?;
        let profile_config = config.profile(&profile);
        let api_url = global
            .api_url
            .clone()
            .or_else(|| std::env::var("FERRISCOPE_API_URL").ok())
            .and_then(|value| nonempty(&value))
            .or_else(|| profile_config.and_then(|profile| profile.api_url.clone()))
            .unwrap_or_else(|| "https://api.ferriscope.dev".to_string());
        let environment_output = match std::env::var("FERRISCOPE_OUTPUT") {
            Ok(value) => Some(value.parse().map_err(CliError::usage)?),
            Err(std::env::VarError::NotPresent) => None,
            Err(std::env::VarError::NotUnicode(_)) => {
                return Err(CliError::usage("FERRISCOPE_OUTPUT is not valid UTF-8"))
            }
        };
        let output = global
            .output
            .or(environment_output)
            .or_else(|| profile_config.and_then(|profile| profile.output))
            .unwrap_or(OutputFormat::Table);
        Ok(Self {
            global,
            config,
            profile,
            api_url,
            output,
        })
    }

    pub fn client(&self) -> Result<ApiClient, CliError> {
        let credential = credentials::resolve(&self.profile, &self.api_url)?;
        ApiClient::new(
            &self.api_url,
            credential.secret,
            self.global.timeout,
            self.global.verbose > 0,
        )
    }

    pub fn ensure_interactive_allowed(&self) -> Result<(), CliError> {
        if self.global.no_input || !std::io::IsTerminal::is_terminal(&std::io::stdin()) {
            Err(CliError::usage(
                "confirmation required; rerun with --yes in noninteractive mode",
            ))
        } else {
            Ok(())
        }
    }
}

fn nonempty(value: &str) -> Option<String> {
    let trimmed = value.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}
