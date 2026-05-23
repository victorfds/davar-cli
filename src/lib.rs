pub mod app;
pub mod cli;
pub mod components;
pub mod config;
pub mod data;
pub mod display;
pub mod errors;
pub mod search;
pub mod state;
pub mod texts;
pub mod tui;
pub mod verse;
pub mod weekly;

use cli::{Cli, Command, SetupArgs, ShowArgs};
use config::Config;
use data::VerseStore;
use display::{current_terminal_width, render_verse, RenderOptions};
use errors::DavarError;
use state::AppState;
use texts::{SetupSelection, TranslationOption};
use verse::{DisplayMode, Reference, ReferenceRange};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunOutput {
    pub stdout: String,
    pub warnings: Vec<String>,
}

pub fn run(cli: Cli, interactive: bool) -> Result<RunOutput, DavarError> {
    match cli.command {
        Command::Help => Ok(RunOutput {
            stdout: cli::help_text().to_owned(),
            warnings: Vec::new(),
        }),
        Command::Version => Ok(RunOutput {
            stdout: format!("davar-cli {}\n", env!("CARGO_PKG_VERSION")),
            warnings: Vec::new(),
        }),
        Command::ConfigShow => show_config(cli.no_color),
        Command::Setup(args) => setup_from_args(args, interactive),
        Command::Show(args) => display_selected_verse(args, cli.no_color, cli.style),
        Command::Read(args) => {
            ensure_setup(interactive)?;
            let mut config = Config::load_or_default()?;
            config.apply_show_overrides(cli.style, None);
            let mut store = VerseStore::load(&config)?;
            let (initial_index, save_initial_focus) =
                initial_reader_index(&store, args.reference.as_ref())?;
            tui::run_reader(&mut store, &mut config, initial_index, save_initial_focus)?;
            Ok(empty_output())
        }
        Command::Default => {
            ensure_setup(interactive)?;
            let mut config = Config::load_or_default()?;
            config.apply_show_overrides(cli.style, None);
            let mut store = VerseStore::load(&config)?;
            let (initial_index, save_initial_focus) = initial_reader_index(&store, None)?;
            tui::run_reader(&mut store, &mut config, initial_index, save_initial_focus)?;
            Ok(empty_output())
        }
    }
}

fn show_config(no_color: bool) -> Result<RunOutput, DavarError> {
    let config = Config::load_or_default()?;
    let stdout = format!(
        "{}{}",
        components::logo::render_cli_logo(current_terminal_width(), !no_color),
        config.to_toml_string()?
    );

    Ok(RunOutput {
        stdout,
        warnings: Vec::new(),
    })
}

fn setup_from_args(args: SetupArgs, interactive: bool) -> Result<RunOutput, DavarError> {
    if args.list {
        let options = texts::discover_translation_options(args.scope)?;
        return Ok(RunOutput {
            stdout: texts::format_translation_options(&options),
            warnings: Vec::new(),
        });
    }

    let (scope, translations) = selected_translations(args.scope, args.translations, interactive)?;
    install_selection(
        SetupSelection {
            scope,
            translations,
            force: args.force,
        },
        interactive,
    )
}

fn install_selection(
    selection: SetupSelection,
    interactive: bool,
) -> Result<RunOutput, DavarError> {
    if interactive {
        return tui::install_with_progress(selection);
    }

    texts::install_selection(&selection)
}

fn selected_translations(
    scope: verse::TextScope,
    titles: Vec<String>,
    interactive: bool,
) -> Result<(verse::TextScope, Vec<TranslationOption>), DavarError> {
    if interactive && titles.is_empty() {
        return tui::choose_translations(scope);
    }

    let options = texts::discover_translation_options(scope)?;

    if !titles.is_empty() {
        let mut selected = Vec::new();
        for title in titles {
            let Some(option) = options
                .iter()
                .find(|option| option.version_title.eq_ignore_ascii_case(&title))
            else {
                return Err(DavarError::InvalidCli(format!(
                    "translation `{title}` was not returned by Sefaria for {scope}"
                )));
            };
            selected.push(option.clone());
        }

        return Ok((scope, selected));
    }

    options
        .into_iter()
        .next()
        .map(|translation| (scope, vec![translation]))
        .ok_or_else(|| DavarError::DownloadFailed {
            url: "Sefaria versions".to_owned(),
            message: "no translations were returned by Sefaria".to_owned(),
        })
}

fn display_selected_verse(
    args: ShowArgs,
    no_color: bool,
    style: Option<config::DisplayStyle>,
) -> Result<RunOutput, DavarError> {
    let mut config = Config::load_or_default()?;
    config.apply_show_overrides(style, args.mode);
    let store = VerseStore::load(&config)?;
    let mut warnings = Vec::new();
    let verse_index = if let Some(reference) = args.reference {
        store.index_for_reference(&reference)?
    } else {
        selected_index_for_mode(&store, config.display_mode)?
    };
    let verse = store
        .verse_at(verse_index)
        .ok_or(DavarError::EmptyDataset)?;

    if config.show_translation() && verse.translation_for(&config.active_translation).is_none() {
        warnings.push(format!(
            "translation `{}` is missing for {}",
            config.active_translation_title(),
            verse.reference
        ));
    }

    let options = RenderOptions {
        color_enabled: !no_color,
        terminal_width: current_terminal_width(),
    };

    Ok(RunOutput {
        stdout: render_verse(verse, &config, options),
        warnings,
    })
}

fn selected_index_for_mode(store: &VerseStore, mode: DisplayMode) -> Result<usize, DavarError> {
    match mode {
        DisplayMode::Random => store.random_index(),
        DisplayMode::Sequential => next_sequential_index(store),
        DisplayMode::Weekly => next_weekly_index(store),
    }
}

fn initial_reader_index(
    store: &VerseStore,
    explicit_reference: Option<&Reference>,
) -> Result<(usize, bool), DavarError> {
    if let Some(reference) = explicit_reference {
        return Ok((store.index_for_reference(reference)?, false));
    }

    let state = AppState::load_or_default()?;
    Ok((reader_index_from_state(store, &state).unwrap_or(0), true))
}

fn reader_index_from_state(store: &VerseStore, state: &AppState) -> Option<usize> {
    let reference = state.reader_reference.as_ref()?;
    let reference = verse::parse_reference_args(std::slice::from_ref(reference))
        .ok()
        .flatten()?;

    store.index_for_reference(&reference).ok()
}

fn next_sequential_index(store: &VerseStore) -> Result<usize, DavarError> {
    let mut state = AppState::load_or_default()?;
    let index = state.sequential_index % store.len();
    state.sequential_index = (index + 1) % store.len();
    state.save()?;

    Ok(index)
}

fn next_weekly_index(store: &VerseStore) -> Result<usize, DavarError> {
    let mut state = AppState::load_or_default()?;
    let range = match weekly::fetch_weekly_reading(&Config::load_or_default()?) {
        Ok(reading) => {
            if state.weekly_ref.as_deref() != Some(reading.reference.as_str()) {
                state.weekly_ref = Some(reading.reference.clone());
                state.weekly_index = 0;
            }
            reading.range
        }
        Err(error) => {
            let Some(reference) = state.weekly_ref.clone() else {
                return Err(error);
            };
            verse::parse_reference_range(&reference)?
        }
    };

    let indices = indices_for_range(store, &range);
    if indices.is_empty() {
        return Err(DavarError::InvalidCli(format!(
            "weekly range {} is not available in installed texts",
            state.weekly_ref.as_deref().unwrap_or("unknown")
        )));
    }

    let index = indices[state.weekly_index % indices.len()];
    state.weekly_index = (state.weekly_index + 1) % indices.len();
    state.save()?;

    Ok(index)
}

fn indices_for_range(store: &VerseStore, range: &ReferenceRange) -> Vec<usize> {
    store
        .all()
        .iter()
        .enumerate()
        .filter_map(|(index, verse)| range.contains(&verse.reference).then_some(index))
        .collect()
}

fn ensure_setup(interactive: bool) -> Result<(), DavarError> {
    if texts::has_installed_texts()? {
        return Ok(());
    }

    if !interactive {
        return Err(DavarError::MissingInstalledTexts);
    }

    let scope = tui::choose_scope()?;
    let (scope, translations) = tui::choose_translations(scope)?;
    let output = install_selection(
        SetupSelection {
            scope,
            translations,
            force: false,
        },
        true,
    )?;

    for warning in output.warnings {
        eprintln!("warning: {warning}");
    }

    Ok(())
}

fn empty_output() -> RunOutput {
    RunOutput {
        stdout: String::new(),
        warnings: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        cli::{Cli, Command},
        config::Config,
        data::VerseStore,
        reader_index_from_state, selected_index_for_mode,
        state::AppState,
        texts::{NormalizedBook, NormalizedChapter, NormalizedText, NormalizedVerse},
        verse::{DisplayMode, Reference, TextDirection, TextScope},
    };

    #[test]
    fn run_should_return_help_without_requiring_installed_texts() {
        let output = crate::run(
            Cli {
                command: Command::Help,
                no_color: true,
                style: None,
            },
            false,
        )
        .expect("help should succeed");

        assert!(output.stdout.contains("davar-cli setup"));
    }

    #[test]
    fn selected_index_for_mode_should_return_random_index() {
        let store = VerseStore::from_normalized_texts(
            &sample_text("he", TextDirection::Rtl),
            &[sample_text("en", TextDirection::Ltr)],
            &Config::default(),
        )
        .expect("store should load");

        let index = selected_index_for_mode(&store, DisplayMode::Random)
            .expect("random index should exist");

        assert_eq!(index, 0);
    }

    #[test]
    fn reader_index_from_state_should_restore_saved_reference() {
        let store = VerseStore::from_normalized_texts(
            &sample_texts("he", TextDirection::Rtl, &["first", "second"]),
            &[sample_texts("en", TextDirection::Ltr, &["first", "second"])],
            &Config::default(),
        )
        .expect("store should load");
        let state = AppState {
            reader_reference: Some("Genesis 1:2".to_owned()),
            ..AppState::default()
        };

        assert_eq!(reader_index_from_state(&store, &state), Some(1));
    }

    #[test]
    fn reader_index_from_state_should_ignore_missing_reference() {
        let store = VerseStore::from_normalized_texts(
            &sample_text("he", TextDirection::Rtl),
            &[sample_text("en", TextDirection::Ltr)],
            &Config::default(),
        )
        .expect("store should load");
        let state = AppState {
            reader_reference: Some("Joshua 1:9".to_owned()),
            ..AppState::default()
        };

        assert_eq!(reader_index_from_state(&store, &state), None);
    }

    #[test]
    fn initial_reader_index_should_use_explicit_reference_without_initial_save() {
        let store = VerseStore::from_normalized_texts(
            &sample_text("he", TextDirection::Rtl),
            &[sample_text("en", TextDirection::Ltr)],
            &Config::default(),
        )
        .expect("store should load");
        let reference = Reference::new("Genesis", 1, 1);

        assert_eq!(
            super::initial_reader_index(&store, Some(&reference))
                .expect("reference should resolve"),
            (0, false)
        );
    }

    fn sample_text(language: &str, direction: TextDirection) -> NormalizedText {
        sample_texts(language, direction, &["Text"])
    }

    fn sample_texts(language: &str, direction: TextDirection, texts: &[&str]) -> NormalizedText {
        NormalizedText {
            slug: format!("{language}-version"),
            source: "Sefaria".to_owned(),
            source_id: "sefaria".to_owned(),
            source_url: "https://www.sefaria.org".to_owned(),
            version_title: "Version".to_owned(),
            version_source: "https://www.sefaria.org".to_owned(),
            license: "Public Domain".to_owned(),
            language: language.to_owned(),
            actual_language: language.to_owned(),
            direction,
            scope: TextScope::Torah,
            allow_missing_segments: language != "he",
            books: vec![NormalizedBook {
                name: "Genesis".to_owned(),
                hebrew_name: "בראשית".to_owned(),
                chapters: vec![NormalizedChapter {
                    number: 1,
                    verses: texts
                        .iter()
                        .enumerate()
                        .map(|(index, text)| NormalizedVerse {
                            number: (index + 1) as u32,
                            text: (*text).to_owned(),
                        })
                        .collect(),
                }],
            }],
        }
    }
}
