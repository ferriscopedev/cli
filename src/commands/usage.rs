use super::Runtime;
use crate::{
    cli::{GlobalArgs, UsageCommand},
    error::CliError,
    models::Usage,
    output::{hours, Printer},
};

pub async fn run(global: GlobalArgs, command: UsageCommand) -> Result<(), CliError> {
    let runtime = Runtime::load(global)?;
    match command {
        UsageCommand::Show => {
            let usage: Usage = runtime.client()?.get("/usage", &[]).await?;
            let printer = Printer::new(runtime.output, runtime.global.quiet);
            let display = usage.clone();
            printer.print(&usage, || {
                let mut table = Printer::table();
                table.set_header(["Period", "Used", "Quota", "Remaining"]);
                table.add_row([
                    "Hourly".to_string(),
                    hours(display.hourly_used_seconds),
                    hours(display.hourly_quota_seconds),
                    hours(display.hourly_remaining_seconds),
                ]);
                table.add_row([
                    "Monthly".to_string(),
                    hours(display.monthly_used_seconds),
                    hours(display.monthly_quota_seconds),
                    hours(display.monthly_remaining_seconds),
                ]);
                table.add_row([
                    "Purchased credits",
                    &hours(display.credit_seconds),
                    "-",
                    "-",
                ]);
                table
            })
        }
    }
}
