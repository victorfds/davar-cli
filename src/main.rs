use anyhow::Result;
use davar_cli::cli::Cli;
use std::io::{self, IsTerminal};

fn main() -> Result<()> {
    let cli = Cli::parse_env()?;
    let interactive = io::stdin().is_terminal() && io::stderr().is_terminal();
    let output = davar_cli::run(cli, interactive)?;

    for warning in output.warnings {
        eprintln!("warning: {warning}");
    }

    print!("{}", output.stdout);

    Ok(())
}
