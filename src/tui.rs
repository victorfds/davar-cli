use std::{
    collections::HashSet,
    io::{self, Stdout},
    sync::mpsc,
    thread,
    time::Duration,
};

use crossterm::{
    event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{
    backend::CrosstermBackend,
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style, Stylize},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, List, ListItem, Paragraph, Wrap},
    Frame, Terminal,
};
use throbber_widgets_tui::ThrobberState;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::{
    app::ReaderLayout,
    components::loading::{render_download_progress, render_loading_message},
    config::{self, Config},
    data::{VerseRecord, VerseStore},
    display::render_text_by_direction,
    errors::DavarError,
    search::{self, SearchHit, TempSearchIndex},
    state::AppState,
    texts::{InstallProgress, SetupSelection, TranslationOption},
    verse::{TextDirection, TextScope},
    RunOutput,
};

type AppTerminal = Terminal<CrosstermBackend<Stdout>>;

enum InstallMessage {
    Progress(InstallProgress),
    Done(Result<RunOutput, DavarError>),
}

enum TranslationOptionsMessage {
    Done(Result<Vec<TranslationOption>, DavarError>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScopeChoice {
    Torah,
    Tanakh,
}

#[derive(Debug, Default, Clone)]
struct SearchState {
    active: bool,
    query: String,
    results: Vec<SearchHit>,
    selected: usize,
}

impl SearchState {
    fn open(
        &mut self,
        store: &VerseStore,
        index: Option<&TempSearchIndex>,
        active_translation: &str,
    ) {
        self.active = true;
        self.refresh(store, index, active_translation);
    }

    fn refresh(
        &mut self,
        store: &VerseStore,
        index: Option<&TempSearchIndex>,
        active_translation: &str,
    ) {
        self.results = search::search(store, &self.query, index, active_translation);
        if self.selected >= self.results.len() {
            self.selected = self.results.len().saturating_sub(1);
        }
    }

    fn close(&mut self) {
        self.active = false;
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct TranslationSwitchState {
    selected: usize,
    status: Option<String>,
    delete_confirmation: Option<DeleteConfirmation>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct DeleteConfirmation {
    slug: String,
    title: String,
    step: DeleteConfirmationStep,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DeleteConfirmationStep {
    First,
    Final,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ViewOptionsState {
    selected: usize,
}

struct TranslationSelectorView<'a> {
    scope: TextScope,
    options: &'a [TranslationOption],
    slugs: &'a [String],
    excluded_keys: &'a HashSet<String>,
    filtered: &'a [usize],
    selected: usize,
    selected_slugs: &'a HashSet<String>,
    query: &'a str,
    searching: bool,
    allow_scope_toggle: bool,
}

impl From<ScopeChoice> for TextScope {
    fn from(value: ScopeChoice) -> Self {
        match value {
            ScopeChoice::Torah => Self::Torah,
            ScopeChoice::Tanakh => Self::Tanakh,
        }
    }
}

pub fn choose_scope() -> Result<TextScope, DavarError> {
    with_terminal(|terminal| {
        let mut selected = ScopeChoice::Torah;

        loop {
            terminal
                .draw(|frame| render_scope_selector(frame, selected))
                .map_err(terminal_error)?;

            match read_key()?.code {
                KeyCode::Char('q') | KeyCode::Esc => {
                    return Err(DavarError::Terminal("setup cancelled".to_owned()));
                }
                KeyCode::Char('j') | KeyCode::Down | KeyCode::Char('k') | KeyCode::Up => {
                    selected = match selected {
                        ScopeChoice::Torah => ScopeChoice::Tanakh,
                        ScopeChoice::Tanakh => ScopeChoice::Torah,
                    };
                }
                KeyCode::Enter => return Ok(selected.into()),
                _ => {}
            }
        }
    })
}

pub fn choose_translations(
    initial_scope: TextScope,
) -> Result<(TextScope, Vec<TranslationOption>), DavarError> {
    with_terminal(|terminal| {
        choose_translations_in_terminal(terminal, initial_scope, HashSet::new(), true)
    })
}

fn choose_translations_in_terminal(
    terminal: &mut AppTerminal,
    initial_scope: TextScope,
    excluded_keys: HashSet<String>,
    allow_scope_toggle: bool,
) -> Result<(TextScope, Vec<TranslationOption>), DavarError> {
    let mut scope = initial_scope;
    let mut options = load_translation_options_with_status(terminal, scope)?;
    let mut option_slugs = crate::texts::unique_translation_slugs(&options);
    let mut selected = 0usize;
    let mut selected_slugs = HashSet::new();
    let mut query = String::new();
    let mut searching = false;

    loop {
        if options.is_empty() {
            return Err(DavarError::DownloadFailed {
                url: "Sefaria versions".to_owned(),
                message: "no translations were returned by Sefaria".to_owned(),
            });
        }

        let filtered =
            filtered_translation_indices(&options, &option_slugs, &excluded_keys, &query);
        if selected >= filtered.len() {
            selected = filtered.len().saturating_sub(1);
        }

        terminal
            .draw(|frame| {
                render_translation_selector(
                    frame,
                    TranslationSelectorView {
                        scope,
                        options: &options,
                        slugs: &option_slugs,
                        excluded_keys: &excluded_keys,
                        filtered: &filtered,
                        selected,
                        selected_slugs: &selected_slugs,
                        query: &query,
                        searching,
                        allow_scope_toggle,
                    },
                )
            })
            .map_err(terminal_error)?;

        let Some(key) = poll_key(Duration::from_millis(120))? else {
            continue;
        };
        match key.code {
            KeyCode::Char('q') | KeyCode::Esc if !searching => {
                return Err(DavarError::Terminal(
                    "translation selection cancelled".to_owned(),
                ));
            }
            KeyCode::Esc => {
                searching = false;
                query.clear();
                selected = 0;
            }
            KeyCode::Tab if allow_scope_toggle => {
                scope = toggle_scope(scope);
                options = load_translation_options_with_status(terminal, scope)?;
                option_slugs = crate::texts::unique_translation_slugs(&options);
                selected_slugs.clear();
                query.clear();
                selected = 0;
                searching = false;
            }
            KeyCode::Char('/') if !searching => searching = true,
            KeyCode::Backspace if searching => {
                query.pop();
                selected = 0;
            }
            KeyCode::Down => {
                selected = (selected + 1).min(filtered.len().saturating_sub(1));
            }
            KeyCode::Up => {
                selected = selected.saturating_sub(1);
            }
            KeyCode::Char('j') if !searching => {
                selected = (selected + 1).min(filtered.len().saturating_sub(1));
            }
            KeyCode::Char('k') if !searching => {
                selected = selected.saturating_sub(1);
            }
            KeyCode::Char(' ') => {
                toggle_filtered_selection(&option_slugs, &filtered, selected, &mut selected_slugs)
            }
            KeyCode::Enter => {
                let selected_options =
                    selected_translation_options(&options, &option_slugs, &selected_slugs);
                if !selected_options.is_empty() {
                    return Ok((scope, selected_options));
                }

                toggle_filtered_selection(&option_slugs, &filtered, selected, &mut selected_slugs);
                let selected_options =
                    selected_translation_options(&options, &option_slugs, &selected_slugs);
                if !selected_options.is_empty() {
                    return Ok((scope, selected_options));
                }
            }
            KeyCode::Char(value) if searching && !key.modifiers.contains(KeyModifiers::CONTROL) => {
                query.push(value);
                selected = 0;
            }
            _ => {}
        }
    }
}

pub fn install_with_progress(selection: SetupSelection) -> Result<RunOutput, DavarError> {
    with_terminal(|terminal| {
        let (sender, receiver) = mpsc::channel();
        let worker_selection = selection.clone();
        let handle = thread::spawn(move || {
            let progress_sender = sender.clone();
            let result =
                crate::texts::install_selection_with_progress(&worker_selection, move |progress| {
                    let _ = progress_sender.send(InstallMessage::Progress(progress));
                });
            let _ = sender.send(InstallMessage::Done(result));
        });
        let mut progress = InstallProgress {
            current: 0,
            total: 1,
            message: "Starting download".to_owned(),
            downloaded_bytes: None,
            total_bytes: None,
            eta: None,
        };
        let mut throbber_state = ThrobberState::default();

        loop {
            while let Ok(message) = receiver.try_recv() {
                match message {
                    InstallMessage::Progress(next_progress) => progress = next_progress,
                    InstallMessage::Done(result) => {
                        let _ = handle.join();
                        return result;
                    }
                }
            }

            terminal
                .draw(|frame| render_download_progress(frame, &progress, &mut throbber_state))
                .map_err(terminal_error)?;
            thread::sleep(Duration::from_millis(120));
        }
    })
}

fn install_additional_with_progress_in_terminal(
    terminal: &mut AppTerminal,
    scope: TextScope,
    translations: Vec<TranslationOption>,
) -> Result<RunOutput, DavarError> {
    let (sender, receiver) = mpsc::channel();
    let handle = thread::spawn(move || {
        let progress_sender = sender.clone();
        let result = crate::texts::install_additional_translations_with_progress(
            scope,
            &translations,
            move |progress| {
                let _ = progress_sender.send(InstallMessage::Progress(progress));
            },
        );
        let _ = sender.send(InstallMessage::Done(result));
    });
    let mut progress = InstallProgress {
        current: 0,
        total: 1,
        message: "Starting translation install".to_owned(),
        downloaded_bytes: None,
        total_bytes: None,
        eta: None,
    };
    let mut throbber_state = ThrobberState::default();

    loop {
        while let Ok(message) = receiver.try_recv() {
            match message {
                InstallMessage::Progress(next_progress) => progress = next_progress,
                InstallMessage::Done(result) => {
                    let _ = handle.join();
                    return result;
                }
            }
        }

        terminal
            .draw(|frame| render_download_progress(frame, &progress, &mut throbber_state))
            .map_err(terminal_error)?;
        thread::sleep(Duration::from_millis(120));
    }
}

pub fn run_reader(
    store: &mut VerseStore,
    config: &mut Config,
    initial_index: usize,
    save_initial_focus: bool,
) -> Result<(), DavarError> {
    let mut reader_state = AppState::load_or_default()?;
    with_terminal(|terminal| {
        let initial_focus = initial_index.min(store.len().saturating_sub(1));
        let mut focus = initial_focus;
        let mut save_on_exit = save_initial_focus;
        let mut search_state = SearchState::default();
        let mut search_index = None;
        let mut translation_switch = None;
        let mut view_options = None;

        loop {
            terminal
                .draw(|frame| {
                    render_reader_with_overlays(
                        frame,
                        store,
                        config,
                        focus,
                        &search_state,
                        translation_switch.as_ref(),
                        view_options,
                    )
                })
                .map_err(terminal_error)?;

            let key = read_key()?;
            if let Some(mut state) = translation_switch.take() {
                if state.delete_confirmation.is_some() {
                    match key.code {
                        KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char('n') => {
                            state.delete_confirmation = None;
                            state.status = Some("Removal cancelled".to_owned());
                            translation_switch = Some(state);
                        }
                        KeyCode::Enter | KeyCode::Char('y') => {
                            if let Some(confirmation) = state.delete_confirmation.clone() {
                                match confirmation.step {
                                    DeleteConfirmationStep::First => {
                                        state.delete_confirmation = Some(DeleteConfirmation {
                                            step: DeleteConfirmationStep::Final,
                                            ..confirmation
                                        });
                                        translation_switch = Some(state);
                                    }
                                    DeleteConfirmationStep::Final => {
                                        match crate::texts::remove_installed_translation(
                                            config,
                                            &confirmation.slug,
                                        ) {
                                            Ok(title) => {
                                                let previous_focus = focus;
                                                *store = VerseStore::load(config)?;
                                                focus = focus.min(store.len().saturating_sub(1));
                                                if persist_reader_focus_if_changed(
                                                    &mut reader_state,
                                                    store,
                                                    previous_focus,
                                                    focus,
                                                )? {
                                                    save_on_exit = true;
                                                }
                                                search_index = None;
                                                state.selected = state.selected.min(
                                                    config
                                                        .installed_translations
                                                        .len()
                                                        .saturating_sub(1),
                                                );
                                                state.status = Some(format!("Removed {title}"));
                                            }
                                            Err(error) => {
                                                state.status = Some(error.to_string());
                                            }
                                        }
                                        state.delete_confirmation = None;
                                        translation_switch = Some(state);
                                    }
                                }
                            }
                        }
                        _ => {
                            state.status =
                                Some("Press y/Enter to confirm or n/Esc to cancel".to_owned());
                            translation_switch = Some(state);
                        }
                    }
                    continue;
                }

                match key.code {
                    KeyCode::Esc | KeyCode::Char('q') => {}
                    KeyCode::Char('j') | KeyCode::Down => {
                        let max = config.installed_translations.len().saturating_sub(1);
                        state.selected = (state.selected + 1).min(max);
                        state.status = None;
                        translation_switch = Some(state);
                    }
                    KeyCode::Char('k') | KeyCode::Up => {
                        state.selected = state.selected.saturating_sub(1);
                        state.status = None;
                        translation_switch = Some(state);
                    }
                    KeyCode::Enter => {
                        if let Some(translation) = config.installed_translations.get(state.selected)
                        {
                            let slug = translation.slug.clone();
                            if config.set_active_translation(&slug) {
                                config::write_config(config)?;
                                search_index = None;
                            }
                        }
                    }
                    KeyCode::Char('a') => {
                        let excluded = installed_translation_keys(config);
                        match choose_translations_in_terminal(
                            terminal,
                            config.scope,
                            excluded,
                            false,
                        ) {
                            Ok((scope, translations)) => {
                                let output = install_additional_with_progress_in_terminal(
                                    terminal,
                                    scope,
                                    translations,
                                )?;
                                for warning in output.warnings {
                                    state.status = Some(format!("warning: {warning}"));
                                }
                                *config = Config::load_or_default()?;
                                let previous_focus = focus;
                                *store = VerseStore::load(config)?;
                                focus = focus.min(store.len().saturating_sub(1));
                                if persist_reader_focus_if_changed(
                                    &mut reader_state,
                                    store,
                                    previous_focus,
                                    focus,
                                )? {
                                    save_on_exit = true;
                                }
                                search_index = None;
                                state.selected = active_translation_index(config);
                            }
                            Err(error) => {
                                state.status = Some(error.to_string());
                            }
                        }
                        translation_switch = Some(state);
                    }
                    KeyCode::Char('d') | KeyCode::Delete => {
                        if let Some(translation) = config.installed_translations.get(state.selected)
                        {
                            state.delete_confirmation = Some(DeleteConfirmation {
                                slug: translation.slug.clone(),
                                title: translation.version_title.clone(),
                                step: DeleteConfirmationStep::First,
                            });
                            state.status = None;
                        }
                        translation_switch = Some(state);
                    }
                    _ => {}
                }
                continue;
            }

            if let Some(state) = &mut view_options {
                match key.code {
                    KeyCode::Esc | KeyCode::Char('q') => view_options = None,
                    KeyCode::Char('j') | KeyCode::Down => {
                        state.selected = (state.selected + 1).min(2);
                    }
                    KeyCode::Char('k') | KeyCode::Up => {
                        state.selected = state.selected.saturating_sub(1);
                    }
                    KeyCode::Enter | KeyCode::Char(' ') => {
                        match state.selected {
                            0 => config.cycle_content_mode(),
                            1 => config.cycle_hebrew_marks(),
                            2 => config.cycle_reader_layout(),
                            _ => {}
                        }
                        config::write_config(config)?;
                    }
                    _ => {}
                }
                continue;
            }

            if search_state.active {
                let previous_focus = focus;
                handle_search_key(
                    key,
                    store,
                    search_index.as_ref(),
                    &config.active_translation,
                    &mut focus,
                    &mut search_state,
                );
                if persist_reader_focus_if_changed(&mut reader_state, store, previous_focus, focus)?
                {
                    save_on_exit = true;
                }
                continue;
            }

            match key.code {
                KeyCode::Char('q') | KeyCode::Esc => {
                    if save_on_exit {
                        persist_reader_focus(&mut reader_state, store, focus)?;
                    }
                    return Ok(());
                }
                KeyCode::Char('f') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                    let rebuild_search_index = match search_index.as_ref() {
                        Some(index) => !index.matches_translation(&config.active_translation),
                        None => true,
                    };
                    if rebuild_search_index {
                        search_index =
                            Some(TempSearchIndex::build(store, &config.active_translation)?);
                    }
                    search_state.open(store, search_index.as_ref(), &config.active_translation);
                }
                KeyCode::Char('t') if !config.installed_translations.is_empty() => {
                    translation_switch = Some(TranslationSwitchState {
                        selected: active_translation_index(config),
                        status: None,
                        delete_confirmation: None,
                    });
                }
                KeyCode::Char('v') => {
                    view_options = Some(ViewOptionsState { selected: 0 });
                }
                KeyCode::Char('j') | KeyCode::Down => {
                    let previous_focus = focus;
                    focus = (focus + 1).min(store.len().saturating_sub(1));
                    if persist_reader_focus_if_changed(
                        &mut reader_state,
                        store,
                        previous_focus,
                        focus,
                    )? {
                        save_on_exit = true;
                    }
                }
                KeyCode::Char('k') | KeyCode::Up => {
                    let previous_focus = focus;
                    focus = focus.saturating_sub(1);
                    if persist_reader_focus_if_changed(
                        &mut reader_state,
                        store,
                        previous_focus,
                        focus,
                    )? {
                        save_on_exit = true;
                    }
                }
                KeyCode::Char('d') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                    let previous_focus = focus;
                    focus = (focus + page_step(store.len())).min(store.len().saturating_sub(1));
                    if persist_reader_focus_if_changed(
                        &mut reader_state,
                        store,
                        previous_focus,
                        focus,
                    )? {
                        save_on_exit = true;
                    }
                }
                KeyCode::Char('u') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                    let previous_focus = focus;
                    focus = focus.saturating_sub(page_step(store.len()));
                    if persist_reader_focus_if_changed(
                        &mut reader_state,
                        store,
                        previous_focus,
                        focus,
                    )? {
                        save_on_exit = true;
                    }
                }
                _ => {}
            }
        }
    })
}

pub fn render_reader(frame: &mut Frame<'_>, store: &VerseStore, config: &Config, focus: usize) {
    render_reader_with_overlays(
        frame,
        store,
        config,
        focus,
        &SearchState::default(),
        None,
        None,
    );
}

fn render_reader_with_overlays(
    frame: &mut Frame<'_>,
    store: &VerseStore,
    config: &Config,
    focus: usize,
    search_state: &SearchState,
    translation_switch: Option<&TranslationSwitchState>,
    view_options: Option<ViewOptionsState>,
) {
    let [header, body, footer] = Layout::vertical([
        Constraint::Length(2),
        Constraint::Fill(1),
        Constraint::Length(1),
    ])
    .areas(frame.area());

    let focused = store.verse_at(focus);
    let header_text = focused.map_or_else(
        || "davar-cli".to_owned(),
        |verse| {
            format!(
                "{} | {} | {}",
                config.scope,
                verse.reference,
                config.active_translation_title()
            )
        },
    );
    frame.render_widget(Paragraph::new(header_text).bold(), header);

    let lines = reader_lines(
        store,
        config,
        focus,
        usize::from(body.height),
        usize::from(body.width),
    );
    frame.render_widget(
        Paragraph::new(lines).block(Block::default().borders(Borders::NONE)),
        body,
    );

    frame.render_widget(
        Paragraph::new(
            "j/k move  Ctrl-d/u half page  Ctrl-f search  t translation  v view  q quit",
        )
        .dim(),
        footer,
    );

    if search_state.active {
        render_search_popup(frame, search_state);
    }

    if let Some(state) = translation_switch {
        render_translation_switch_popup(frame, config, state);
    }

    if let Some(state) = view_options {
        render_view_options_popup(frame, config, state);
    }
}

fn render_scope_selector(frame: &mut Frame<'_>, selected: ScopeChoice) {
    let items = [
        ("Torah", "Five books of Moses"),
        ("Tanakh", "Torah, Prophets, and Writings"),
    ]
    .into_iter()
    .map(|(label, description)| {
        let marker = match (label, selected) {
            ("Torah", ScopeChoice::Torah) | ("Tanakh", ScopeChoice::Tanakh) => ">",
            _ => " ",
        };
        ListItem::new(format!("{marker} {label} - {description}"))
    })
    .collect::<Vec<_>>();

    frame.render_widget(
        List::new(items)
            .block(
                Block::default()
                    .title("Select text scope | j/k move, Enter select, q cancel")
                    .borders(Borders::ALL),
            )
            .highlight_style(
                Style::default()
                    .fg(Color::Magenta)
                    .add_modifier(Modifier::BOLD),
            ),
        frame.area(),
    );
}

fn handle_search_key(
    key: KeyEvent,
    store: &VerseStore,
    index: Option<&TempSearchIndex>,
    active_translation: &str,
    focus: &mut usize,
    search_state: &mut SearchState,
) {
    match key.code {
        KeyCode::Esc => search_state.close(),
        KeyCode::Enter => {
            if let Some(hit) = search_state.results.get(search_state.selected) {
                *focus = hit.index.min(store.len().saturating_sub(1));
                search_state.close();
            }
        }
        KeyCode::Backspace => {
            search_state.query.pop();
            search_state.selected = 0;
            search_state.refresh(store, index, active_translation);
        }
        KeyCode::Down => {
            search_state.selected =
                (search_state.selected + 1).min(search_state.results.len().saturating_sub(1));
        }
        KeyCode::Up => {
            search_state.selected = search_state.selected.saturating_sub(1);
        }
        KeyCode::Char(value) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
            search_state.query.push(value);
            search_state.selected = 0;
            search_state.refresh(store, index, active_translation);
        }
        _ => {}
    }
}

fn render_search_popup(frame: &mut Frame<'_>, search_state: &SearchState) {
    let area = centered_rect(80, 14, frame.area());
    let [input, results, footer] = Layout::vertical([
        Constraint::Length(3),
        Constraint::Fill(1),
        Constraint::Length(1),
    ])
    .margin(1)
    .areas(area);

    frame.render_widget(Clear, area);
    frame.render_widget(Block::default().title("Search").borders(Borders::ALL), area);
    frame.render_widget(Block::default().borders(Borders::BOTTOM), input);
    let [label_area, query_area] =
        Layout::horizontal([Constraint::Length(16), Constraint::Fill(1)])
            .margin(1)
            .areas(input);
    frame.render_widget(
        Paragraph::new("Ctrl-f / query:").style(Style::default().fg(Color::White)),
        label_area,
    );
    frame.render_widget(
        Paragraph::new(search_query_for_display(
            &search_state.query,
            usize::from(query_area.width),
        ))
        .style(Style::default().fg(Color::White)),
        query_area,
    );

    let items = if search_state.query.is_empty() {
        vec![ListItem::new(
            "Type to search Hebrew, reference, or translation text",
        )]
    } else if search_state.results.is_empty() {
        vec![ListItem::new("No matches")]
    } else {
        let visible = usize::from(results.height).max(1);
        let start = search_state.selected.saturating_sub(visible / 2);
        let end = (start + visible).min(search_state.results.len());
        search_state
            .results
            .iter()
            .enumerate()
            .skip(start)
            .take(end.saturating_sub(start))
            .map(|(index, hit)| {
                let marker = if index == search_state.selected {
                    ">"
                } else {
                    " "
                };
                ListItem::new(format!("{marker} {} - {}", hit.reference, hit.excerpt))
            })
            .collect()
    };

    frame.render_widget(List::new(items), results);
    frame.render_widget(
        Paragraph::new("Enter jump  Up/Down select  Esc close").dim(),
        footer,
    );
}

fn search_query_for_display(query: &str, width: usize) -> String {
    if query.is_empty() {
        return String::new();
    }

    truncate_to_width(query, width.max(16))
}

fn render_translation_switch_popup(
    frame: &mut Frame<'_>,
    config: &Config,
    state: &TranslationSwitchState,
) {
    let confirming_delete = state.delete_confirmation.is_some();
    let area = centered_rect(76, if confirming_delete { 18 } else { 14 }, frame.area());
    let status_height = if confirming_delete { 6 } else { 1 };
    let [list_area, status_area, footer_area] = Layout::vertical([
        Constraint::Fill(1),
        Constraint::Length(status_height),
        Constraint::Length(1),
    ])
    .margin(1)
    .areas(area);
    let visible = usize::from(list_area.height).max(1);
    let start = state.selected.saturating_sub(visible / 2);
    let end = (start + visible).min(config.installed_translations.len());
    let items = config.installed_translations[start..end]
        .iter()
        .enumerate()
        .map(|(offset, translation)| {
            let index = start + offset;
            let focused = index == state.selected;
            let active = translation.slug == config.active_translation;
            let marker = if active { "●" } else { "○" };
            let style = if focused {
                Style::default()
                    .fg(Color::Magenta)
                    .add_modifier(Modifier::BOLD)
            } else if active {
                Style::default().fg(Color::Rgb(86, 231, 184))
            } else {
                Style::default().fg(Color::Gray)
            };

            ListItem::new(Line::from(vec![
                Span::styled(format!("{} ", if focused { ">" } else { " " }), style),
                Span::styled(format!("{marker} "), style),
                Span::styled(installed_translation_label(translation), style),
            ]))
        })
        .collect::<Vec<_>>();

    frame.render_widget(Clear, area);
    frame.render_widget(
        Block::default().title("Translations").borders(Borders::ALL),
        area,
    );
    frame.render_widget(List::new(items), list_area);
    if let Some(confirmation) = &state.delete_confirmation {
        frame.render_widget(
            Paragraph::new(delete_confirmation_message(confirmation))
                .style(Style::default().fg(Color::Red).add_modifier(Modifier::BOLD))
                .wrap(Wrap { trim: false }),
            status_area,
        );
    } else if let Some(status) = &state.status {
        frame.render_widget(
            Paragraph::new(status.as_str()).style(Style::default().fg(Color::Yellow)),
            status_area,
        );
    }
    let footer = if state.delete_confirmation.is_some() {
        "y/Enter confirm  n/Esc cancel"
    } else {
        "Enter active  a add  d remove  j/k move  Esc close"
    };
    frame.render_widget(Paragraph::new(footer).dim(), footer_area);
}

fn delete_confirmation_message(confirmation: &DeleteConfirmation) -> String {
    match confirmation.step {
        DeleteConfirmationStep::First => {
            format!("Confirm removal 1/2\nTranslation: {}", confirmation.title)
        }
        DeleteConfirmationStep::Final => {
            format!(
                "Final confirmation 2/2\nTranslation: {}",
                confirmation.title
            )
        }
    }
}

fn render_view_options_popup(frame: &mut Frame<'_>, config: &Config, state: ViewOptionsState) {
    let area = centered_rect(64, 9, frame.area());
    let list_area = area.inner(ratatui::layout::Margin {
        horizontal: 1,
        vertical: 1,
    });
    let options = [
        ("Text", config.content_mode.to_string()),
        ("Hebrew", config.hebrew_marks.to_string()),
        ("Layout", config.reader_layout.to_string()),
    ];
    let items = options
        .iter()
        .enumerate()
        .map(|(index, (label, value))| {
            let focused = index == state.selected;
            let style = if focused {
                Style::default()
                    .fg(Color::Magenta)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(Color::Gray)
            };
            ListItem::new(Line::from(vec![
                Span::styled(format!("{} ", if focused { ">" } else { " " }), style),
                Span::styled(format!("{label}: "), style),
                Span::styled(value.clone(), Style::default().fg(Color::Rgb(86, 231, 184))),
            ]))
        })
        .collect::<Vec<_>>();

    frame.render_widget(Clear, area);
    frame.render_widget(
        Block::default()
            .title("View options | j/k move, Space cycle, Esc close")
            .borders(Borders::ALL),
        area,
    );
    frame.render_widget(List::new(items), list_area);
}

fn load_translation_options_with_status(
    terminal: &mut AppTerminal,
    scope: TextScope,
) -> Result<Vec<TranslationOption>, DavarError> {
    let (sender, receiver) = mpsc::channel();
    let handle = thread::spawn(move || {
        let result = crate::texts::discover_translation_options(scope);
        let _ = sender.send(TranslationOptionsMessage::Done(result));
    });
    let mut throbber_state = ThrobberState::default();

    loop {
        match receiver.try_recv() {
            Ok(TranslationOptionsMessage::Done(result)) => {
                let _ = handle.join();
                return result;
            }
            Err(mpsc::TryRecvError::Empty) => {}
            Err(mpsc::TryRecvError::Disconnected) => {
                let _ = handle.join();
                return Err(DavarError::Terminal(
                    "translation discovery stopped before returning a result".to_owned(),
                ));
            }
        }

        terminal
            .draw(|frame| {
                render_loading_message(
                    frame,
                    &format!("Loading Sefaria translations for {scope}..."),
                    &mut throbber_state,
                )
            })
            .map_err(terminal_error)?;
        thread::sleep(Duration::from_millis(120));
    }
}

fn toggle_scope(scope: TextScope) -> TextScope {
    match scope {
        TextScope::Torah => TextScope::Tanakh,
        TextScope::Tanakh => TextScope::Torah,
    }
}

fn toggle_filtered_selection(
    slugs: &[String],
    filtered: &[usize],
    selected: usize,
    selected_slugs: &mut HashSet<String>,
) {
    let Some(slug) = filtered.get(selected).and_then(|index| slugs.get(*index)) else {
        return;
    };
    if !selected_slugs.insert(slug.clone()) {
        selected_slugs.remove(slug.as_str());
    }
}

fn selected_translation_options(
    options: &[TranslationOption],
    slugs: &[String],
    selected_slugs: &HashSet<String>,
) -> Vec<TranslationOption> {
    options
        .iter()
        .zip(slugs)
        .filter(|(_, slug)| selected_slugs.contains(*slug))
        .map(|(option, _)| option)
        .cloned()
        .collect()
}

fn render_translation_selector(frame: &mut Frame<'_>, view: TranslationSelectorView<'_>) {
    let area = frame.area();
    let [list_area, details_area] = Layout::vertical([Constraint::Fill(1), Constraint::Length(6)])
        .margin(1)
        .areas(area);
    let height = usize::from(list_area.height).max(1);
    let start = view.selected.saturating_sub(height / 2);
    let end = (start + height).min(view.filtered.len());
    let items = view.filtered[start..end]
        .iter()
        .enumerate()
        .map(|(offset, option_index)| {
            let index = start + offset;
            let option = &view.options[*option_index];
            let focused = index == view.selected;
            let slug = view.slugs.get(*option_index).map_or("", String::as_str);
            let disabled = view
                .excluded_keys
                .contains(&crate::texts::translation_option_key(option));
            let checkbox = if view.selected_slugs.contains(slug) {
                "●"
            } else {
                "○"
            };
            let completeness = if option.is_complete() {
                "complete"
            } else {
                "partial"
            };
            let style = if disabled {
                Style::default().fg(Color::DarkGray)
            } else if view.selected_slugs.contains(slug) {
                Style::default()
                    .fg(Color::Rgb(86, 231, 184))
                    .add_modifier(Modifier::BOLD)
            } else if focused {
                Style::default().fg(Color::Magenta)
            } else {
                Style::default().fg(Color::Gray)
            };
            ListItem::new(Line::from(vec![
                Span::styled(
                    format!("{} ", if focused { ">" } else { " " }),
                    Style::default().fg(Color::Magenta),
                ),
                Span::styled(format!("{checkbox} "), style),
                Span::styled(
                    format!(
                        "{} [{}; {}; {}]",
                        option.version_title,
                        option.language_label,
                        option.coverage_label(),
                        completeness
                    ),
                    style,
                ),
            ]))
        })
        .collect::<Vec<_>>();
    let filter_state = if view.searching {
        "filtering"
    } else {
        "browse"
    };
    let title = if view.query.is_empty() {
        format!(
            "Select translations | scope: {} | {filter_state}",
            view.scope
        )
    } else {
        format!(
            "Select translations | scope: {} | search: {}",
            view.scope, view.query
        )
    };

    frame.render_widget(Block::default().title(title).borders(Borders::ALL), area);
    frame.render_widget(
        List::new(items).highlight_style(
            Style::default()
                .fg(Color::Magenta)
                .add_modifier(Modifier::BOLD),
        ),
        list_area,
    );

    let details = view
        .filtered
        .get(view.selected)
        .and_then(|index| view.options.get(*index))
        .map_or_else(
            || "No translation matches this search".to_owned(),
            |option| translation_selector_details(option, view.allow_scope_toggle),
        );
    frame.render_widget(Paragraph::new(details).dim(), details_area);
}

fn translation_selector_details(option: &TranslationOption, allow_scope_toggle: bool) -> String {
    let completeness = if option.is_complete() {
        "complete"
    } else {
        "partial"
    };
    let mut lines = vec![
        format!("Language: {}", option.language_label),
        format!("Coverage: {} ({completeness})", option.coverage_label()),
    ];

    lines.push(format!(
        "License: {}",
        if option.license.is_empty() {
            "unknown"
        } else {
            &option.license
        }
    ));
    lines.push(format!(
        "Source: {}",
        if option.version_source.is_empty() {
            "unknown"
        } else {
            &option.version_source
        }
    ));
    lines.push(format!(
        "Keys: {}Space toggle, Enter install, / filter, arrows move, q cancel",
        if allow_scope_toggle {
            "Tab scope, "
        } else {
            ""
        },
    ));

    lines.join("\n")
}

fn installed_translation_label(translation: &config::TranslationConfig) -> String {
    translation.coverage_summary().map_or_else(
        || translation.version_title.clone(),
        |summary| format!("{} [{summary}]", translation.version_title),
    )
}

fn filtered_translation_indices(
    options: &[TranslationOption],
    slugs: &[String],
    excluded_keys: &HashSet<String>,
    query: &str,
) -> Vec<usize> {
    let query = query.trim().to_lowercase();
    options
        .iter()
        .enumerate()
        .filter_map(|(index, option)| {
            if excluded_keys.contains(&crate::texts::translation_option_key(option)) {
                return None;
            }

            let slug = slugs.get(index).map_or("", String::as_str);
            if query.is_empty()
                || option.version_title.to_lowercase().contains(&query)
                || option.language_label.to_lowercase().contains(&query)
                || option.license.to_lowercase().contains(&query)
                || slug.contains(&query)
            {
                return Some(index);
            }

            None
        })
        .collect()
}

fn reader_lines(
    store: &VerseStore,
    config: &Config,
    focus: usize,
    height: usize,
    width: usize,
) -> Vec<Line<'static>> {
    if height == 0 || store.is_empty() {
        return Vec::new();
    }

    let width = width.saturating_sub(2).max(16);
    let center_row = height / 2;
    let Some(focused_verse) = store.verse_at(focus) else {
        return Vec::new();
    };
    let focus_block = verse_lines(focused_verse, config, 0, width);
    let focus_top = center_row.saturating_sub(focus_block.len() / 2);
    let mut above = lines_above_focus(store, config, focus, focus_top, width);
    above.extend(focus_block);

    let remaining = height.saturating_sub(above.len());
    above.extend(lines_below_focus(store, config, focus, remaining, width));

    while above.len() < height {
        above.push(Line::from(""));
    }

    above.truncate(height);
    above
}

fn lines_above_focus(
    store: &VerseStore,
    config: &Config,
    focus: usize,
    capacity: usize,
    width: usize,
) -> Vec<Line<'static>> {
    let mut lines = Vec::new();

    for index in (0..focus).rev() {
        let Some(verse) = store.verse_at(index) else {
            continue;
        };
        let block = verse_lines(verse, config, distance(index, focus), width);
        if lines.len() + block.len() <= capacity {
            lines.splice(0..0, block);
            continue;
        }

        let remaining = capacity.saturating_sub(lines.len());
        if remaining > 0 {
            let start = block.len().saturating_sub(remaining);
            lines.splice(0..0, block.into_iter().skip(start));
        }
        break;
    }

    while lines.len() < capacity {
        lines.insert(0, Line::from(""));
    }

    lines
}

fn lines_below_focus(
    store: &VerseStore,
    config: &Config,
    focus: usize,
    capacity: usize,
    width: usize,
) -> Vec<Line<'static>> {
    let mut lines = Vec::new();

    for index in (focus + 1)..store.len() {
        let Some(verse) = store.verse_at(index) else {
            continue;
        };
        let block = verse_lines(verse, config, distance(index, focus), width);
        if lines.len() + block.len() <= capacity {
            lines.extend(block);
            continue;
        }

        let remaining = capacity.saturating_sub(lines.len());
        lines.extend(block.into_iter().take(remaining));
        break;
    }

    lines
}

fn verse_lines(
    verse: &VerseRecord,
    config: &Config,
    distance: usize,
    width: usize,
) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    let focused = distance == 0;
    let style = fading_style(distance, false);
    let hebrew_style = fading_style(distance, true);

    if config.show_reference {
        lines.push(Line::from(Span::styled(
            verse.reference.to_string(),
            if focused {
                Style::default().fg(Color::Yellow)
            } else {
                style
            },
        )));
    }

    if let Some(column_lines) = column_verse_lines(verse, config, width, hebrew_style, style) {
        lines.extend(column_lines);
        lines.push(Line::from(""));
        return lines;
    }

    if config.show_hebrew() {
        let hebrew = crate::texts::hebrew_for_display(&verse.hebrew, config.hebrew_marks);
        for line in render_text_by_direction(
            &hebrew,
            verse.hebrew_direction,
            width,
            config.auto_align_by_direction,
        ) {
            lines.push(Line::from(Span::styled(line, hebrew_style)));
        }
    }

    if config.show_translation() {
        if let Some(translation) = verse.translation_for(&config.active_translation) {
            for line in render_text_by_direction(
                &translation.text,
                translation.direction,
                width,
                config.auto_align_by_direction,
            ) {
                lines.push(Line::from(Span::styled(line, style)));
            }
        } else {
            lines.push(Line::from(Span::styled(
                "translation missing for selected Sefaria version",
                style.add_modifier(Modifier::ITALIC),
            )));
        }
    }

    lines.push(Line::from(""));
    lines
}

fn column_verse_lines(
    verse: &VerseRecord,
    config: &Config,
    width: usize,
    hebrew_style: Style,
    translation_style: Style,
) -> Option<Vec<Line<'static>>> {
    if !(config.show_hebrew() && config.show_translation()) {
        return None;
    }

    let translation = verse.translation_for(&config.active_translation)?;
    let gap = match config.reader_layout {
        ReaderLayout::Stacked => return None,
        ReaderLayout::CompactColumns => 2,
        ReaderLayout::SeparatedColumns => 8.min(width / 8).max(4),
    };
    if width <= gap {
        return None;
    }

    let column_width = (width - gap) / 2;
    if column_width < 28 {
        return None;
    }

    let hebrew = crate::texts::hebrew_for_display(&verse.hebrew, config.hebrew_marks);
    let hebrew_lines = render_text_by_direction(&hebrew, TextDirection::Rtl, column_width, true);
    let translation_lines = render_text_by_direction(
        &translation.text,
        translation.direction,
        column_width,
        false,
    );

    match config.reader_layout {
        ReaderLayout::Stacked => None,
        ReaderLayout::CompactColumns => Some(join_styled_columns(
            &hebrew_lines,
            hebrew_style,
            &translation_lines,
            translation_style,
            column_width,
            gap,
        )),
        ReaderLayout::SeparatedColumns => Some(join_styled_columns(
            &translation_lines,
            translation_style,
            &hebrew_lines,
            hebrew_style,
            column_width,
            gap,
        )),
    }
}

fn join_styled_columns(
    left: &[String],
    left_style: Style,
    right: &[String],
    right_style: Style,
    width: usize,
    gap: usize,
) -> Vec<Line<'static>> {
    let len = left.len().max(right.len());
    let mut lines = Vec::with_capacity(len);

    for index in 0..len {
        let left_line = left.get(index).map_or("", String::as_str);
        let right_line = right.get(index).map_or("", String::as_str);
        lines.push(Line::from(vec![
            Span::styled(pad_to_width(left_line, width), left_style),
            Span::raw(" ".repeat(gap)),
            Span::styled(pad_to_width(right_line, width), right_style),
        ]));
    }

    lines
}

fn pad_to_width(value: &str, width: usize) -> String {
    let line_width = UnicodeWidthStr::width(value);
    format!("{}{}", value, " ".repeat(width.saturating_sub(line_width)))
}

fn truncate_to_width(value: &str, width: usize) -> String {
    let mut output = String::new();
    let mut used_width = 0usize;

    for character in value.chars() {
        let character_width = character.width().unwrap_or(0);
        if used_width + character_width > width {
            break;
        }
        output.push(character);
        used_width += character_width;
    }

    output
}

fn fading_style(distance: usize, hebrew: bool) -> Style {
    if distance == 0 {
        return if hebrew {
            Style::default()
                .fg(Color::Rgb(255, 64, 210))
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(Color::Rgb(210, 214, 220))
        };
    }

    let value = match distance {
        1 => 52,
        2 => 36,
        3 => 26,
        _ => 18,
    };
    Style::default().fg(Color::Rgb(value, value, value))
}

fn distance(left: usize, right: usize) -> usize {
    left.max(right) - left.min(right)
}

fn page_step(len: usize) -> usize {
    (len / 20).clamp(5, 40)
}

fn persist_reader_focus_if_changed(
    state: &mut AppState,
    store: &VerseStore,
    previous_focus: usize,
    focus: usize,
) -> Result<bool, DavarError> {
    if focus == previous_focus {
        return Ok(false);
    }

    persist_reader_focus(state, store, focus)?;
    Ok(true)
}

fn persist_reader_focus(
    state: &mut AppState,
    store: &VerseStore,
    focus: usize,
) -> Result<(), DavarError> {
    let Some(verse) = store.verse_at(focus) else {
        return Ok(());
    };

    state.reader_reference = Some(verse.reference.to_string());
    state.save()
}

fn active_translation_index(config: &Config) -> usize {
    config
        .installed_translations
        .iter()
        .position(|translation| translation.slug == config.active_translation)
        .unwrap_or(0)
}

fn installed_translation_keys(config: &Config) -> HashSet<String> {
    config
        .installed_translations
        .iter()
        .map(|translation| {
            format!(
                "{}\t{}",
                translation.actual_language.trim().to_lowercase(),
                translation.version_title.trim().to_lowercase()
            )
        })
        .collect()
}

fn centered_rect(percent_x: u16, height: u16, area: Rect) -> Rect {
    let vertical = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Min(0),
            Constraint::Length(height.min(area.height)),
            Constraint::Min(0),
        ])
        .split(area);
    let width = area.width.saturating_mul(percent_x).saturating_div(100);
    let horizontal = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Min(0),
            Constraint::Length(width.max(20).min(area.width)),
            Constraint::Min(0),
        ])
        .split(vertical[1]);

    horizontal[1]
}

fn read_key() -> Result<KeyEvent, DavarError> {
    loop {
        let event = event::read().map_err(terminal_error)?;
        if let Event::Key(key) = event {
            if key.kind == KeyEventKind::Press {
                return Ok(key);
            }
        }
    }
}

fn poll_key(timeout: Duration) -> Result<Option<KeyEvent>, DavarError> {
    if !event::poll(timeout).map_err(terminal_error)? {
        return Ok(None);
    }

    let event = event::read().map_err(terminal_error)?;
    let Event::Key(key) = event else {
        return Ok(None);
    };
    if key.kind != KeyEventKind::Press {
        return Ok(None);
    }

    Ok(Some(key))
}

fn with_terminal<T>(
    run: impl FnOnce(&mut AppTerminal) -> Result<T, DavarError>,
) -> Result<T, DavarError> {
    enable_raw_mode().map_err(terminal_error)?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen).map_err(terminal_error)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend).map_err(terminal_error)?;

    let result = run(&mut terminal);
    let restore_result = restore_terminal(&mut terminal);

    match (result, restore_result) {
        (Ok(value), Ok(())) => Ok(value),
        (Err(error), _) => Err(error),
        (Ok(_), Err(error)) => Err(error),
    }
}

fn restore_terminal(terminal: &mut AppTerminal) -> Result<(), DavarError> {
    disable_raw_mode().map_err(terminal_error)?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen).map_err(terminal_error)?;
    terminal.show_cursor().map_err(terminal_error)
}

fn terminal_error(source: io::Error) -> DavarError {
    DavarError::Terminal(source.to_string())
}

#[cfg(test)]
mod tests {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use ratatui::{backend::TestBackend, style::Color, Terminal};

    use super::{
        delete_confirmation_message, handle_search_key, installed_translation_label, reader_lines,
        render_reader, render_search_popup, search_query_for_display, translation_selector_details,
        verse_lines, DeleteConfirmation, DeleteConfirmationStep, SearchState,
    };
    use crate::{
        config::Config,
        data::VerseStore,
        search::SearchHit,
        texts::{
            NormalizedBook, NormalizedChapter, NormalizedText, NormalizedVerse, TranslationOption,
        },
        verse::{TextDirection, TextScope},
    };

    #[test]
    fn render_reader_should_include_navigation_footer() {
        let store = VerseStore::from_normalized_texts(
            &sample_text("he", TextDirection::Rtl, "בְּרֵאשִׁית"),
            &[sample_text("en", TextDirection::Ltr, "In the beginning")],
            &Config::default(),
        )
        .expect("store should load");
        let backend = TestBackend::new(80, 20);
        let mut terminal = Terminal::new(backend).expect("terminal should build");

        terminal
            .draw(|frame| render_reader(frame, &store, &Config::default(), 0))
            .expect("render should succeed");

        let buffer = terminal.backend().buffer();
        let text = buffer
            .content()
            .iter()
            .map(|cell| cell.symbol())
            .collect::<String>();

        assert!(text.contains("j/k move"));
        assert!(!text.contains("gg/G"));
    }

    #[test]
    fn reader_lines_should_keep_focused_verse_centered() {
        let store = VerseStore::from_normalized_texts(
            &sample_texts("he", TextDirection::Rtl, &["ראשון", "שני", "שלישי"]),
            &[sample_texts(
                "en",
                TextDirection::Ltr,
                &["first", "second", "third"],
            )],
            &Config::default(),
        )
        .expect("store should load");

        let lines = reader_lines(&store, &Config::default(), 1, 13, 80);
        let reference_row = lines
            .iter()
            .position(|line| line_text(line).contains("Genesis 1:2"))
            .expect("focused reference should be visible");

        assert_eq!(reference_row, 4);
    }

    #[test]
    fn focused_multiline_hebrew_should_keep_highlight_on_all_wrapped_lines() {
        let store = VerseStore::from_normalized_texts(
            &sample_text("he", TextDirection::Rtl, "שמע ישראל יהוה אלהינו יהוה אחד"),
            &[sample_text("en", TextDirection::Ltr, "Hear, O Israel")],
            &Config::default(),
        )
        .expect("store should load");
        let verse = store.verse_at(0).expect("verse should exist");

        let lines = verse_lines(verse, &Config::default(), 0, 12);
        let highlighted_hebrew_lines = lines
            .iter()
            .filter(|line| {
                line.spans.first().and_then(|span| span.style.fg) == Some(Color::Rgb(255, 64, 210))
            })
            .count();

        assert!(highlighted_hebrew_lines > 1);
    }

    #[test]
    fn search_input_should_accept_j_and_k_as_query_text() {
        let store = VerseStore::from_normalized_texts(
            &sample_text("he", TextDirection::Rtl, "בראשית"),
            &[sample_text("en", TextDirection::Ltr, "In the beginning")],
            &Config::default(),
        )
        .expect("store should load");
        let mut search_state = SearchState {
            active: true,
            ..SearchState::default()
        };
        let mut focus = 0usize;

        handle_search_key(
            KeyEvent::new(KeyCode::Char('j'), KeyModifiers::NONE),
            &store,
            None,
            "en-version",
            &mut focus,
            &mut search_state,
        );
        handle_search_key(
            KeyEvent::new(KeyCode::Char('k'), KeyModifiers::NONE),
            &store,
            None,
            "en-version",
            &mut focus,
            &mut search_state,
        );

        assert_eq!(search_state.query, "jk");
    }

    #[test]
    fn search_query_for_display_should_keep_hebrew_input_in_logical_order() {
        let displayed = search_query_for_display("ישראל", 16);

        assert_eq!(displayed, "ישראל");
    }

    #[test]
    fn render_search_popup_should_use_plain_title() {
        let backend = TestBackend::new(90, 20);
        let mut terminal = Terminal::new(backend).expect("terminal should build");
        let search_state = SearchState {
            active: true,
            query: "joshua 1:9".to_owned(),
            results: vec![SearchHit {
                index: 0,
                reference: "Joshua 1:9".to_owned(),
                excerpt: "Have not I commanded thee?".to_owned(),
            }],
            selected: 0,
        };

        terminal
            .draw(|frame| render_search_popup(frame, &search_state))
            .expect("render should succeed");

        let text = terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|cell| cell.symbol())
            .collect::<String>();

        assert!(text.contains("Search"));
        assert!(!text.contains("temporary ripgrep index"));
    }

    #[test]
    fn delete_confirmation_message_should_require_two_steps() {
        let title = "Tanakh: The Holy Scriptures, published by JPS";
        let confirmation = DeleteConfirmation {
            slug: "jps".to_owned(),
            title: title.to_owned(),
            step: DeleteConfirmationStep::First,
        };
        let first = delete_confirmation_message(&confirmation);
        let second = delete_confirmation_message(&DeleteConfirmation {
            step: DeleteConfirmationStep::Final,
            ..confirmation
        });

        assert!(first.contains("1/2"));
        assert!(second.contains("2/2"));
        assert!(first.contains(title));
        assert!(second.contains(title));
    }

    #[test]
    fn translation_selector_details_should_omit_missing_size() {
        let details = translation_selector_details(&sample_translation_option(), true);

        assert!(!details.contains("Size:"));
    }

    #[test]
    fn installed_translation_label_should_render_coverage_summary() {
        let translation = crate::config::TranslationConfig {
            language_label: "english".to_owned(),
            version_title: "JPS".to_owned(),
            covered_books: 6,
            total_books: 39,
            ..crate::config::TranslationConfig::default()
        };
        let label = installed_translation_label(&translation);

        assert_eq!(label, "JPS [english; 6/39 books; partial]");
    }

    fn sample_translation_option() -> TranslationOption {
        TranslationOption {
            language: "en".to_owned(),
            actual_language: "en".to_owned(),
            language_label: "english".to_owned(),
            version_title: "JPS".to_owned(),
            license: "Public Domain".to_owned(),
            version_source: "https://www.sefaria.org".to_owned(),
            priority: 1.0,
            covered_books: 5,
            total_books: 5,
        }
    }

    fn sample_text(language: &str, direction: TextDirection, text: &str) -> NormalizedText {
        sample_texts(language, direction, &[text])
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

    fn line_text(line: &ratatui::text::Line<'_>) -> String {
        line.spans
            .iter()
            .map(|span| span.content.as_ref())
            .collect::<String>()
    }
}
