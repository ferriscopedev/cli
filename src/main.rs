use clap::Parser;
use ferriscope_cli::{cli::Cli, error::CliError};

#[tokio::main]
async fn main() -> std::process::ExitCode {
    let cli = Cli::parse();
    match ferriscope_cli::run(cli).await {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            if !matches!(error, CliError::Interrupted) {
                eprintln!("error: {error}");
            }
            std::process::ExitCode::from(error.exit_code())
        }
    }
}
