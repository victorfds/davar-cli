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

use std::io::{self, BufRead, Write};

use rand::Rng;

use cli::{
    Cli, Command, ConfigClearTranslationArgs, ConfigSetTranslationArgs, HelpTopic, SetupArgs,
    ShowArgs,
};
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
        Command::Help(topic) => Ok(RunOutput {
            stdout: help_text_for_topic(topic).to_owned(),
            warnings: Vec::new(),
        }),
        Command::Version => Ok(RunOutput {
            stdout: format!("davar-cli {}\n", env!("CARGO_PKG_VERSION")),
            warnings: Vec::new(),
        }),
        Command::ConfigShow => show_config(cli.no_color),
        Command::ConfigTranslations => list_installed_translations(),
        Command::ConfigSetTranslation(args) => set_mode_translation(args),
        Command::ConfigClearTranslation(args) => clear_mode_translation(args),
        Command::ConfigChooseTranslations => choose_mode_translations(interactive),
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

fn help_text_for_topic(topic: HelpTopic) -> &'static str {
    match topic {
        HelpTopic::Global => cli::help_text(),
        HelpTopic::Setup => cli::setup_help_text(),
        HelpTopic::Show => cli::show_help_text(),
        HelpTopic::Config => cli::config_help_text(),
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

fn list_installed_translations() -> Result<RunOutput, DavarError> {
    let config = Config::load_or_default()?;

    Ok(RunOutput {
        stdout: format_installed_translations(&config),
        warnings: Vec::new(),
    })
}

fn set_mode_translation(args: ConfigSetTranslationArgs) -> Result<RunOutput, DavarError> {
    let mut config = Config::load_or_default()?;
    let slug = config.set_mode_translation_from_value(args.mode, &args.translation)?;
    config::write_config(&config)?;

    Ok(RunOutput {
        stdout: format!("Set {mode} translation to `{slug}`\n", mode = args.mode),
        warnings: Vec::new(),
    })
}

fn clear_mode_translation(args: ConfigClearTranslationArgs) -> Result<RunOutput, DavarError> {
    let mut config = Config::load_or_default()?;
    config.clear_mode_translation(args.mode);
    config::write_config(&config)?;

    Ok(RunOutput {
        stdout: format!("Cleared {mode} translation\n", mode = args.mode),
        warnings: Vec::new(),
    })
}

fn choose_mode_translations(interactive: bool) -> Result<RunOutput, DavarError> {
    if !interactive {
        return Err(DavarError::InvalidCli(
            "`davar-cli config choose-translations` requires an interactive terminal".to_owned(),
        ));
    }

    let mut config = Config::load_or_default()?;
    if config.installed_translations.is_empty() {
        return Err(DavarError::InvalidCli(
            "no installed translations were found".to_owned(),
        ));
    }

    let stdin = io::stdin();
    let mut reader = stdin.lock();
    let stdout = io::stdout();
    let mut writer = stdout.lock();

    choose_mode_translations_with_io(&mut config, &mut reader, &mut writer)?;
    config::write_config(&config)?;

    Ok(RunOutput {
        stdout: "Mode translations updated\n".to_owned(),
        warnings: Vec::new(),
    })
}

fn choose_mode_translations_with_io<R: BufRead, W: Write>(
    config: &mut Config,
    reader: &mut R,
    writer: &mut W,
) -> Result<(), DavarError> {
    writeln!(writer, "{}", format_installed_translations(config))
        .map_err(|source| terminal_io_error("failed to write prompt", source))?;

    for mode in DisplayMode::ALL {
        choose_mode_translation_with_io(config, mode, reader, writer)?;
    }

    Ok(())
}

fn choose_mode_translation_with_io<R: BufRead, W: Write>(
    config: &mut Config,
    mode: DisplayMode,
    reader: &mut R,
    writer: &mut W,
) -> Result<(), DavarError> {
    loop {
        let current = config
            .mode_translations
            .get(mode)
            .and_then(|slug| config.translation_config_for_slug(slug))
            .map_or("none", |translation| translation.slug.as_str());
        write!(
            writer,
            "Choose translation for {mode} [1-{}, slug/title, 0 clear, Enter keep: {current}]: ",
            config.installed_translations.len()
        )
        .map_err(|source| terminal_io_error("failed to write prompt", source))?;
        writer
            .flush()
            .map_err(|source| terminal_io_error("failed to flush prompt", source))?;

        let mut input = String::new();
        let read = reader
            .read_line(&mut input)
            .map_err(|source| terminal_io_error("failed to read prompt input", source))?;
        if read == 0 {
            return Ok(());
        }

        let value = input.trim();
        if value.is_empty() {
            return Ok(());
        }
        if value == "0" || value.eq_ignore_ascii_case("clear") {
            config.clear_mode_translation(mode);
            return Ok(());
        }
        if let Ok(index) = value.parse::<usize>() {
            if index > 0 {
                if let Some(translation) = config.installed_translations.get(index - 1) {
                    let slug = translation.slug.clone();
                    config.set_mode_translation_from_value(mode, &slug)?;
                    return Ok(());
                }
            }
            writeln!(writer, "Invalid selection `{value}`")
                .map_err(|source| terminal_io_error("failed to write prompt", source))?;
            continue;
        }
        match config.set_mode_translation_from_value(mode, value) {
            Ok(_) => return Ok(()),
            Err(error) => writeln!(writer, "{error}")
                .map_err(|source| terminal_io_error("failed to write prompt", source))?,
        }
    }
}

fn terminal_io_error(context: &str, source: io::Error) -> DavarError {
    DavarError::Terminal(format!("{context}: {source}"))
}

fn format_installed_translations(config: &Config) -> String {
    let mut output = String::from(
        "Installed translations:\nUse the `slug` value for per-mode translation settings.\n",
    );
    if config.installed_translations.is_empty() {
        output.push_str("  none\n");
        return output;
    }

    for (index, translation) in config.installed_translations.iter().enumerate() {
        let coverage = translation
            .coverage_summary()
            .unwrap_or_else(|| format!("{}; coverage unknown", translation.language_label));
        output.push_str(&format!(
            "  {}. {}\n     slug: {}\n     {}\n",
            index + 1,
            translation.version_title,
            translation.slug,
            coverage
        ));
    }

    output.push_str("\nMode translations:\n");
    for mode in DisplayMode::ALL {
        let value = config
            .mode_translations
            .get(mode)
            .and_then(|slug| config.translation_config_for_slug(slug))
            .map_or_else(
                || "active translation".to_owned(),
                |translation| translation.slug.clone(),
            );
        output.push_str(&format!("  {mode}: {value}\n"));
    }

    output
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
    let automatic_mode = args.reference.is_none();
    apply_automatic_mode_translation(&mut config, automatic_mode);
    let store = VerseStore::load(&config)?;
    let mut warnings = Vec::new();
    let translation_filter = automatic_translation_filter(&config, automatic_mode);
    let verse_index = if let Some(reference) = args.reference {
        store.index_for_reference(&reference)?
    } else {
        selected_index_for_mode(&store, config.display_mode, translation_filter)?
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

fn apply_automatic_mode_translation(config: &mut Config, automatic: bool) {
    if !automatic {
        return;
    }

    let mode = config.display_mode;
    if let Some(slug) = config
        .resolved_translation_slug_for_mode(mode)
        .map(ToOwned::to_owned)
    {
        config.set_active_translation(&slug);
    }
}

fn automatic_translation_filter(config: &Config, automatic: bool) -> Option<&str> {
    if !automatic {
        return None;
    }

    let slug = config.active_translation.trim();
    (!slug.is_empty()).then_some(slug)
}

fn selected_index_for_mode(
    store: &VerseStore,
    mode: DisplayMode,
    translation_slug: Option<&str>,
) -> Result<usize, DavarError> {
    match mode {
        DisplayMode::Random => random_index_for_mode(store, translation_slug),
        DisplayMode::Sequential => next_sequential_index(store, translation_slug),
        DisplayMode::Weekly => next_weekly_index(store, translation_slug),
    }
}

fn random_index_for_mode(
    store: &VerseStore,
    translation_slug: Option<&str>,
) -> Result<usize, DavarError> {
    let Some(slug) = translation_slug else {
        return store.random_index();
    };

    let indices = indices_with_translation(store, 0..store.len(), slug);
    let Some(index) = random_index_from_indices(&indices) else {
        return Err(missing_translation_coverage_error(
            DisplayMode::Random,
            slug,
        ));
    };

    Ok(index)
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

fn next_sequential_index(
    store: &VerseStore,
    translation_slug: Option<&str>,
) -> Result<usize, DavarError> {
    let mut state = AppState::load_or_default()?;
    let indices = automatic_mode_indices(store, DisplayMode::Sequential, translation_slug)?;
    let index = next_sequential_index_from_indices(&mut state, &indices)?;
    state.save()?;

    Ok(index)
}

fn next_sequential_index_from_indices(
    state: &mut AppState,
    indices: &[usize],
) -> Result<usize, DavarError> {
    if indices.is_empty() {
        return Err(DavarError::EmptyDataset);
    }

    let position = state.sequential_index % indices.len();
    state.sequential_index = (position + 1) % indices.len();

    Ok(indices[position])
}

fn next_weekly_index(
    store: &VerseStore,
    translation_slug: Option<&str>,
) -> Result<usize, DavarError> {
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
    let indices =
        filter_indices_for_translation(store, indices, DisplayMode::Weekly, translation_slug)?;

    let index = indices[state.weekly_index % indices.len()];
    state.weekly_index = (state.weekly_index + 1) % indices.len();
    state.save()?;

    Ok(index)
}

fn automatic_mode_indices(
    store: &VerseStore,
    mode: DisplayMode,
    translation_slug: Option<&str>,
) -> Result<Vec<usize>, DavarError> {
    filter_indices_for_translation(store, 0..store.len(), mode, translation_slug)
}

fn filter_indices_for_translation<I>(
    store: &VerseStore,
    indices: I,
    mode: DisplayMode,
    translation_slug: Option<&str>,
) -> Result<Vec<usize>, DavarError>
where
    I: IntoIterator<Item = usize>,
{
    let Some(slug) = translation_slug else {
        return Ok(indices.into_iter().collect());
    };

    let covered = indices_with_translation(store, indices, slug);
    if covered.is_empty() {
        return Err(missing_translation_coverage_error(mode, slug));
    }

    Ok(covered)
}

fn indices_with_translation<I>(store: &VerseStore, indices: I, slug: &str) -> Vec<usize>
where
    I: IntoIterator<Item = usize>,
{
    indices
        .into_iter()
        .filter(|&index| {
            store
                .verse_at(index)
                .is_some_and(|verse| verse.has_translation(slug))
        })
        .collect()
}

fn random_index_from_indices(indices: &[usize]) -> Option<usize> {
    if indices.is_empty() {
        return None;
    }

    Some(indices[rand::thread_rng().gen_range(0..indices.len())])
}

fn missing_translation_coverage_error(mode: DisplayMode, slug: &str) -> DavarError {
    DavarError::InvalidCli(format!(
        "translation `{slug}` does not cover any verses available for {mode} mode"
    ))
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
        app::ContentMode,
        apply_automatic_mode_translation, automatic_translation_filter,
        cli::{Cli, Command},
        config::{Config, ModeTranslationConfig, TranslationConfig},
        data::VerseStore,
        filter_indices_for_translation, format_installed_translations, indices_for_range,
        next_sequential_index_from_indices, reader_index_from_state, selected_index_for_mode,
        state::AppState,
        texts::{NormalizedBook, NormalizedChapter, NormalizedText, NormalizedVerse},
        verse::{parse_reference_range, DisplayMode, Reference, TextDirection, TextScope},
    };

    #[test]
    fn run_should_return_help_without_requiring_installed_texts() {
        let output = crate::run(
            Cli {
                command: Command::Help(crate::cli::HelpTopic::Global),
                no_color: true,
                style: None,
            },
            false,
        )
        .expect("help should succeed");

        assert!(output.stdout.contains("davar-cli setup"));
    }

    #[test]
    fn format_installed_translations_should_show_slug_values() {
        let config = Config {
            installed_translations: vec![TranslationConfig {
                slug: "jps".to_owned(),
                language_label: "english".to_owned(),
                version_title: "JPS".to_owned(),
                covered_books: 5,
                total_books: 5,
                ..TranslationConfig::default()
            }],
            mode_translations: ModeTranslationConfig {
                random: Some("jps".to_owned()),
                ..ModeTranslationConfig::default()
            },
            ..Config::default()
        };

        let output = format_installed_translations(&config);

        assert!(output.contains("slug: jps"));
        assert!(output.contains("random: jps"));
    }

    #[test]
    fn apply_automatic_mode_translation_should_use_mode_translation() {
        let mut config = Config {
            active_translation: "active".to_owned(),
            display_mode: DisplayMode::Random,
            installed_translations: vec![
                TranslationConfig {
                    slug: "active".to_owned(),
                    version_title: "Active".to_owned(),
                    ..TranslationConfig::default()
                },
                TranslationConfig {
                    slug: "mode".to_owned(),
                    version_title: "Mode".to_owned(),
                    ..TranslationConfig::default()
                },
            ],
            mode_translations: ModeTranslationConfig {
                random: Some("mode".to_owned()),
                ..ModeTranslationConfig::default()
            },
            ..Config::default()
        };

        apply_automatic_mode_translation(&mut config, true);

        assert_eq!(config.active_translation, "mode");
    }

    #[test]
    fn apply_automatic_mode_translation_should_keep_reference_translation() {
        let mut config = Config {
            active_translation: "active".to_owned(),
            display_mode: DisplayMode::Random,
            installed_translations: vec![
                TranslationConfig {
                    slug: "active".to_owned(),
                    version_title: "Active".to_owned(),
                    ..TranslationConfig::default()
                },
                TranslationConfig {
                    slug: "mode".to_owned(),
                    version_title: "Mode".to_owned(),
                    ..TranslationConfig::default()
                },
            ],
            mode_translations: ModeTranslationConfig {
                random: Some("mode".to_owned()),
                ..ModeTranslationConfig::default()
            },
            ..Config::default()
        };

        apply_automatic_mode_translation(&mut config, false);

        assert_eq!(config.active_translation, "active");
    }

    #[test]
    fn automatic_translation_filter_should_apply_when_source_only() {
        let config = Config {
            active_translation: "jps".to_owned(),
            content_mode: ContentMode::Source,
            ..Config::default()
        };

        assert_eq!(automatic_translation_filter(&config, true), Some("jps"));
    }

    #[test]
    fn selected_index_for_mode_should_return_random_index() {
        let store = VerseStore::from_normalized_texts(
            &sample_text("he", TextDirection::Rtl),
            &[sample_text("en", TextDirection::Ltr)],
            &Config::default(),
        )
        .expect("store should load");

        let index = selected_index_for_mode(&store, DisplayMode::Random, None)
            .expect("random index should exist");

        assert_eq!(index, 0);
    }

    #[test]
    fn selected_index_for_mode_should_limit_random_to_translation_coverage() {
        let store = VerseStore::from_normalized_texts(
            &sample_texts("he", TextDirection::Rtl, &["first", "second"]),
            &[sample_texts("en", TextDirection::Ltr, &["", "covered"])],
            &Config::default(),
        )
        .expect("store should load");

        let index = selected_index_for_mode(&store, DisplayMode::Random, Some("en-version"))
            .expect("covered random index should exist");

        assert_eq!(index, 1);
    }

    #[test]
    fn selected_index_for_mode_should_error_when_translation_has_no_coverage() {
        let store = VerseStore::from_normalized_texts(
            &sample_texts("he", TextDirection::Rtl, &["first", "second"]),
            &[sample_texts("en", TextDirection::Ltr, &["", ""])],
            &Config::default(),
        )
        .expect("store should load");

        let error = selected_index_for_mode(&store, DisplayMode::Random, Some("en-version"))
            .expect_err("missing coverage should fail");

        assert!(error.to_string().contains("does not cover any verses"));
    }

    #[test]
    fn next_sequential_index_from_indices_should_advance_through_covered_indices() {
        let mut state = AppState::default();
        let indices = [2, 5];

        let first = next_sequential_index_from_indices(&mut state, &indices)
            .expect("first index should resolve");
        let second = next_sequential_index_from_indices(&mut state, &indices)
            .expect("second index should resolve");

        assert_eq!((first, second, state.sequential_index), (2, 5, 0));
    }

    #[test]
    fn filter_indices_for_translation_should_limit_weekly_range_to_coverage() {
        let store = VerseStore::from_normalized_texts(
            &sample_texts("he", TextDirection::Rtl, &["first", "second", "third"]),
            &[sample_texts(
                "en",
                TextDirection::Ltr,
                &["", "covered", "covered"],
            )],
            &Config::default(),
        )
        .expect("store should load");
        let range = parse_reference_range("Genesis 1:1-1:2").expect("range should parse");
        let indices = indices_for_range(&store, &range);

        let covered = filter_indices_for_translation(
            &store,
            indices,
            DisplayMode::Weekly,
            Some("en-version"),
        )
        .expect("covered weekly range should resolve");

        assert_eq!(covered, vec![1]);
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
