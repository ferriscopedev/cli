use super::Runtime;
use crate::{
    cli::{GlobalArgs, OrgCommand},
    error::CliError,
    models::Session,
    output::Printer,
};

pub async fn run(global: GlobalArgs, command: OrgCommand) -> Result<(), CliError> {
    let runtime = Runtime::load(global)?;
    match command {
        OrgCommand::Show => {
            let session: Session = runtime.client()?.get("/cli/session", &[]).await?;
            let printer = Printer::new(runtime.output, runtime.global.quiet);
            let display = session.clone();
            printer.print(&session, || {
                let mut table = Printer::table();
                table.set_header(["Field", "Value"]);
                table.add_row(["ID", &display.organization.id]);
                table.add_row(["Name", &display.organization.name]);
                table.add_row(["Slug", &display.organization.slug]);
                table.add_row(["Plan", &display.organization.plan]);
                table.add_row(["Role", &display.role]);
                table.add_row(["Key permissions", &display.permissions]);
                table
            })
        }
    }
}
