use crate::{cli::OutputFormat, error::CliError};
use comfy_table::{presets::UTF8_FULL, Table};
use serde::Serialize;
use std::io::Write;

#[derive(Debug, Clone, Copy)]
pub struct Printer {
    pub format: OutputFormat,
    pub quiet: bool,
}

impl Printer {
    pub fn new(format: OutputFormat, quiet: bool) -> Self {
        Self { format, quiet }
    }

    pub fn print<T: Serialize>(
        &self,
        value: &T,
        table: impl FnOnce() -> Table,
    ) -> Result<(), CliError> {
        match self.format {
            OutputFormat::Table => self.write(format!("{}\n", table())),
            OutputFormat::Json => self.write(format!("{}\n", serde_json::to_string_pretty(value)?)),
            OutputFormat::Jsonl => self.write(format!("{}\n", serde_json::to_string(value)?)),
        }
    }

    pub fn print_list<T: Serialize>(
        &self,
        envelope: &impl Serialize,
        items: &[T],
        table: impl FnOnce() -> Table,
    ) -> Result<(), CliError> {
        match self.format {
            OutputFormat::Table => self.write(format!("{}\n", table())),
            OutputFormat::Json => {
                self.write(format!("{}\n", serde_json::to_string_pretty(envelope)?))
            }
            OutputFormat::Jsonl => {
                let mut output = String::new();
                for item in items {
                    output.push_str(&serde_json::to_string(item)?);
                    output.push('\n');
                }
                self.write(output)
            }
        }
    }

    pub fn message(&self, message: impl AsRef<str>) {
        if !self.quiet {
            eprintln!("{}", message.as_ref());
        }
    }

    pub fn table() -> Table {
        let mut table = Table::new();
        table.load_preset(UTF8_FULL);
        table
    }

    fn write(&self, output: String) -> Result<(), CliError> {
        let mut stdout = std::io::stdout().lock();
        stdout.write_all(output.as_bytes()).map_err(|error| {
            if error.kind() == std::io::ErrorKind::BrokenPipe {
                CliError::Interrupted
            } else {
                CliError::operational(format!("cannot write output: {error}"))
            }
        })
    }
}

pub fn hours(seconds: i64) -> String {
    format!("{:.2}h", seconds as f64 / 3600.0)
}
