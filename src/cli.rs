use std::{env, str::FromStr};

use crate::{
    config::DisplayStyle,
    errors::DavarError,
    verse::{parse_reference_args, DisplayMode, Reference, TextScope},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cli {
    pub command: Command,
    pub no_color: bool,
    pub style: Option<DisplayStyle>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Default,
    Setup(SetupArgs),
    Read(ReadArgs),
    Show(ShowArgs),
    ConfigShow,
    Help,
    Version,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetupArgs {
    pub scope: TextScope,
    pub translations: Vec<String>,
    pub list: bool,
    pub force: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadArgs {
    pub reference: Option<Reference>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShowArgs {
    pub reference: Option<Reference>,
    pub mode: Option<DisplayMode>,
}

impl Cli {
    pub fn parse_env() -> Result<Self, DavarError> {
        Self::parse_from(env::args().skip(1))
    }

    pub fn parse_from<I, S>(args: I) -> Result<Self, DavarError>
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let mut raw = args.into_iter().map(Into::into).collect::<Vec<_>>();
        let no_color = take_flag(&mut raw, "--no-color");
        let style = take_option(&mut raw, "--style")?
            .map(|value| DisplayStyle::from_str(&value))
            .transpose()?;

        if raw.is_empty() {
            return Ok(Self {
                command: Command::Default,
                no_color,
                style,
            });
        }

        let command = match raw[0].as_str() {
            "-h" | "--help" | "help" => Command::Help,
            "-V" | "--version" | "version" => Command::Version,
            "setup" => Command::Setup(parse_setup_args(&raw[1..])?),
            "read" => Command::Read(ReadArgs {
                reference: parse_reference_args(&raw[1..])?,
            }),
            "show" => Command::Show(parse_show_args(&raw[1..])?),
            "config" if raw.get(1).map(String::as_str) == Some("show") => Command::ConfigShow,
            _ => Command::Show(parse_show_args(&raw)?),
        };

        Ok(Self {
            command,
            no_color,
            style,
        })
    }
}

pub fn help_text() -> &'static str {
    r#"davar-cli

USAGE:
  davar-cli
  davar-cli setup --scope torah|tanakh [--translation TITLE ...] [--list] [--force]
  davar-cli read [REFERENCE]
  davar-cli show [REFERENCE] [--mode random|sequential|weekly]
  davar-cli config show

GLOBAL OPTIONS:
  --style simple|boxed|minimal|colorful
  --no-color

NOTES:
  Running without arguments opens the setup wizard when texts are missing,
  otherwise it opens the interactive Ratatui reader.
"#
}

fn parse_setup_args(args: &[String]) -> Result<SetupArgs, DavarError> {
    let mut raw = args.to_vec();
    let list = take_flag(&mut raw, "--list");
    let force = take_flag(&mut raw, "--force");
    let scope = take_option(&mut raw, "--scope")?
        .map(|value| TextScope::from_str(&value))
        .transpose()?
        .unwrap_or(TextScope::Torah);
    let translations = take_options(&mut raw, "--translation")?;

    reject_unparsed(&raw)?;

    Ok(SetupArgs {
        scope,
        translations,
        list,
        force,
    })
}

fn parse_show_args(args: &[String]) -> Result<ShowArgs, DavarError> {
    let mut raw = args.to_vec();
    let mode = take_option(&mut raw, "--mode")?
        .map(|value| DisplayMode::from_str(&value))
        .transpose()?;

    Ok(ShowArgs {
        reference: parse_reference_args(&raw)?,
        mode,
    })
}

fn take_flag(args: &mut Vec<String>, flag: &str) -> bool {
    let Some(index) = args.iter().position(|value| value == flag) else {
        return false;
    };

    args.remove(index);
    true
}

fn take_option(args: &mut Vec<String>, flag: &str) -> Result<Option<String>, DavarError> {
    let Some(index) = args.iter().position(|value| value == flag) else {
        return Ok(None);
    };

    args.remove(index);
    if index >= args.len() {
        return Err(DavarError::InvalidCli(format!(
            "missing value for `{flag}`"
        )));
    }

    Ok(Some(args.remove(index)))
}

fn take_options(args: &mut Vec<String>, flag: &str) -> Result<Vec<String>, DavarError> {
    let mut values = Vec::new();

    while let Some(index) = args.iter().position(|value| value == flag) {
        args.remove(index);
        if index >= args.len() {
            return Err(DavarError::InvalidCli(format!(
                "missing value for `{flag}`"
            )));
        }
        values.push(args.remove(index));
    }

    Ok(values)
}

fn reject_unparsed(args: &[String]) -> Result<(), DavarError> {
    if args.is_empty() {
        return Ok(());
    }

    Err(DavarError::InvalidCli(format!(
        "unexpected argument `{}`",
        args.join(" ")
    )))
}

#[cfg(test)]
mod tests {
    use super::{Cli, Command};
    use crate::verse::{DisplayMode, Reference, TextScope};

    #[test]
    fn parse_should_default_to_interactive_command() {
        let cli = Cli::parse_from(Vec::<String>::new()).expect("cli should parse");

        assert_eq!(cli.command, Command::Default);
    }

    #[test]
    fn parse_should_accept_setup_scope() {
        let cli = Cli::parse_from(["setup", "--scope", "tanakh"]).expect("cli should parse");

        assert_eq!(
            cli.command,
            Command::Setup(super::SetupArgs {
                scope: TextScope::Tanakh,
                translations: Vec::new(),
                list: false,
                force: false,
            })
        );
    }

    #[test]
    fn parse_should_accept_show_mode_and_reference() {
        let cli = Cli::parse_from(["show", "Genesis", "1:1", "--mode", "weekly"])
            .expect("cli should parse");

        assert_eq!(
            cli.command,
            Command::Show(super::ShowArgs {
                reference: Some(Reference::new("Genesis", 1, 1)),
                mode: Some(DisplayMode::Weekly),
            })
        );
    }

    #[test]
    fn parse_should_accept_repeated_setup_translations() {
        let cli = Cli::parse_from([
            "setup",
            "--translation",
            "JPS",
            "--translation",
            "King James Version",
        ])
        .expect("cli should parse");

        let Command::Setup(args) = cli.command else {
            panic!("setup should parse");
        };

        assert_eq!(
            args.translations,
            vec!["JPS".to_owned(), "King James Version".to_owned()]
        );
    }
}
