pub mod cli;
pub mod client;
pub mod commands;
pub mod config;
pub mod credentials;
pub mod error;
pub mod models;
pub mod output;
pub mod wait;

use cli::{Cli, Commands};
use error::CliError;

pub async fn run(cli: Cli) -> Result<(), CliError> {
    match cli.command {
        Commands::Auth(command) => commands::auth::run(cli.global, command).await,
        Commands::Org(command) => commands::admin::run_org(cli.global, command).await,
        Commands::User(command) => commands::platform::run_user(cli.global, command).await,
        Commands::Usage(command) => commands::usage::run(cli.global, command).await,
        Commands::Scans(command) => commands::scans::run(cli.global, command).await,
        Commands::Findings(command) => commands::findings::run(cli.global, command).await,
        Commands::Schedules(command) => commands::schedules::run(cli.global, command).await,
        Commands::Monitors(command) => commands::monitors::run(cli.global, command).await,
        Commands::AccountWatch(command) => commands::account_watch::run(cli.global, command).await,
        Commands::Keys(command) => commands::admin::run_keys(cli.global, command).await,
        Commands::Billing(command) => commands::admin::run_billing(cli.global, command).await,
        Commands::Repos(command) => commands::platform::run_repositories(cli.global, command).await,
        Commands::Notifications(command) => {
            commands::platform::run_notifications(cli.global, command).await
        }
        Commands::Webhooks(command) => commands::platform::run_webhooks(cli.global, command).await,
        Commands::AlertRules(command) => {
            commands::platform::run_alert_rules(cli.global, command).await
        }
        Commands::AlertGroups(command) => {
            commands::platform::run_alert_groups(cli.global, command).await
        }
        Commands::Integrations(command) => {
            commands::platform::run_integrations(cli.global, command).await
        }
        Commands::Rpc(command) => commands::platform::run_rpc(cli.global, command).await,
        Commands::Feedback(command) => commands::platform::run_feedback(cli.global, command).await,
        Commands::Completions { shell } => {
            commands::completions(shell);
            Ok(())
        }
        Commands::Version => {
            println!("ferriscope {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
    }
}
