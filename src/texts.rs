use std::{
    collections::{HashMap, HashSet},
    fs,
    io::Read,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use reqwest::{
    blocking::{Client, Response},
    header::CONTENT_LENGTH,
    Url,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{
    app::HebrewMarks,
    config::{self, Config},
    errors::DavarError,
    verse::{books_for_scope, TextDirection, TextScope},
    RunOutput,
};

const SEFARIA_BASE_URL: &str = "https://www.sefaria.org";
const REQUEST_TIMEOUT_SECONDS: u64 = 45;
const HEBREW_VERSION_TITLE: &str = "Tanach with Ta'amei Hamikra";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TranslationOption {
    pub language: String,
    pub actual_language: String,
    pub language_label: String,
    pub version_title: String,
    pub license: String,
    pub version_source: String,
    pub priority: f64,
    pub covered_books: usize,
    pub total_books: usize,
}

impl TranslationOption {
    pub fn coverage_label(&self) -> String {
        format!("{}/{} books", self.covered_books, self.total_books)
    }

    pub fn is_complete(&self) -> bool {
        self.covered_books == self.total_books
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SetupSelection {
    pub scope: TextScope,
    pub translations: Vec<TranslationOption>,
    pub force: bool,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct InstallProgress {
    pub current: usize,
    pub total: usize,
    pub message: String,
    pub downloaded_bytes: Option<u64>,
    pub total_bytes: Option<u64>,
    pub eta: Option<Duration>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NormalizedText {
    #[serde(default)]
    pub slug: String,
    pub source: String,
    pub source_id: String,
    pub source_url: String,
    pub version_title: String,
    pub version_source: String,
    pub license: String,
    pub language: String,
    pub actual_language: String,
    pub direction: TextDirection,
    pub scope: TextScope,
    pub allow_missing_segments: bool,
    pub books: Vec<NormalizedBook>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NormalizedBook {
    pub name: String,
    pub hebrew_name: String,
    pub chapters: Vec<NormalizedChapter>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NormalizedChapter {
    pub number: u32,
    pub verses: Vec<NormalizedVerse>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NormalizedVerse {
    pub number: u32,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
struct SefariaVersion {
    #[serde(rename = "versionTitle")]
    version_title: String,
    language: String,
    #[serde(rename = "actualLanguage")]
    actual_language: Option<String>,
    license: Option<String>,
    #[serde(rename = "versionSource")]
    version_source: Option<String>,
    #[serde(default)]
    priority: Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MarkPolicy {
    KeepCantillation,
    StripCantillation,
}

#[derive(Debug, Clone, Deserialize)]
struct SefariaTextResponse {
    title: Option<String>,
    book: Option<String>,
    #[serde(rename = "heTitle")]
    he_title: Option<String>,
    he: Option<Value>,
    text: Option<Value>,
    #[serde(rename = "heVersionTitle")]
    he_version_title: Option<String>,
    #[serde(rename = "versionTitle")]
    version_title: Option<String>,
    #[serde(rename = "heVersionSource")]
    he_version_source: Option<String>,
    #[serde(rename = "heLicense")]
    he_license: Option<String>,
}

pub fn text_data_dir() -> Result<PathBuf, DavarError> {
    let Some(config_dir) = dirs::config_dir() else {
        return Err(DavarError::ConfigDirectoryUnavailable);
    };

    Ok(config_dir.join("davar-cli").join("texts"))
}

pub fn installed_hebrew_path() -> Result<PathBuf, DavarError> {
    Ok(text_data_dir()?.join("hebrew.json"))
}

pub fn translations_dir() -> Result<PathBuf, DavarError> {
    Ok(text_data_dir()?.join("translations"))
}

pub fn installed_translation_path(slug: &str) -> Result<PathBuf, DavarError> {
    Ok(translations_dir()?.join(format!("{slug}.json")))
}

pub fn legacy_installed_translation_path() -> Result<PathBuf, DavarError> {
    Ok(text_data_dir()?.join("translation.json"))
}

pub fn legacy_search_index_path() -> Result<PathBuf, DavarError> {
    Ok(text_data_dir()?.join("search-index.tsv"))
}

pub fn remove_legacy_search_index() -> Result<(), DavarError> {
    let path = legacy_search_index_path()?;
    if path.exists() {
        fs::remove_file(&path).map_err(|source| DavarError::WriteTextData {
            path: path.clone(),
            source,
        })?;
    }

    Ok(())
}

pub fn has_installed_texts() -> Result<bool, DavarError> {
    Ok(installed_hebrew_path()?.exists() && has_installed_translation()?)
}

pub fn load_installed_hebrew() -> Result<Option<NormalizedText>, DavarError> {
    load_installed_text(&installed_hebrew_path()?, "hebrew")
}

pub fn load_installed_translations(config: &Config) -> Result<Vec<NormalizedText>, DavarError> {
    let mut translations = Vec::new();
    let mut seen_paths = HashSet::new();
    let mut seen_slugs = HashSet::new();

    for translation in &config.installed_translations {
        let path = installed_translation_path(&translation.slug)?;
        if let Some(mut text) = load_installed_text(&path, &translation.version_title)? {
            let original_slug = text.slug.clone();
            text = align_loaded_translation_slug(text, config);
            persist_translation_migration(&path, &text, original_slug != text.slug)?;
            if seen_slugs.insert(text.slug.clone()) {
                translations.push(text);
            }
            seen_paths.insert(path);
        }
    }

    let dir = translations_dir()?;
    if dir.exists() {
        let mut paths = fs::read_dir(&dir)
            .map_err(|source| DavarError::ReadTextData {
                path: dir.clone(),
                source,
            })?
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| path.extension().and_then(|value| value.to_str()) == Some("json"))
            .collect::<Vec<_>>();
        paths.sort();

        for path in paths {
            if seen_paths.contains(&path) {
                continue;
            }
            if let Some(mut text) = load_installed_text(&path, "translation")? {
                let original_slug = text.slug.clone();
                text = align_loaded_translation_slug(text, config);
                if text.slug.trim().is_empty() {
                    text.slug = path
                        .file_stem()
                        .and_then(|value| value.to_str())
                        .map_or_else(|| "translation".to_owned(), ToOwned::to_owned);
                }
                persist_translation_migration(&path, &text, original_slug != text.slug)?;
                if seen_slugs.insert(text.slug.clone()) {
                    translations.push(text);
                }
                seen_paths.insert(path);
            }
        }
    }

    if translations.is_empty() {
        if let Some(mut text) =
            load_installed_text(&legacy_installed_translation_path()?, "legacy translation")?
        {
            let original_slug = text.slug.clone();
            text = align_loaded_translation_slug(text, config);
            persist_translation_migration(
                &legacy_installed_translation_path()?,
                &text,
                original_slug != text.slug,
            )?;
            translations.push(text);
        }
    }

    Ok(translations)
}

fn align_loaded_translation_slug(mut text: NormalizedText, config: &Config) -> NormalizedText {
    if let Some(translation) = config.installed_translations.iter().find(|translation| {
        translation.version_title == text.version_title
            && translation.actual_language == text.actual_language
    }) {
        text.slug = translation.slug.clone();
        return text;
    }

    if text.slug.trim().is_empty() || slug_has_language_prefix(&text.slug) {
        text.slug = slug_from_title(&text.version_title);
    }

    text
}

fn persist_translation_migration(
    source_path: &Path,
    text: &NormalizedText,
    slug_changed: bool,
) -> Result<(), DavarError> {
    if text.slug.trim().is_empty() {
        return Ok(());
    }

    let target_path = installed_translation_path(&text.slug)?;
    if target_path != source_path {
        write_normalized_text(&target_path, text)?;
        if source_path.exists() {
            fs::remove_file(source_path).map_err(|source| DavarError::WriteTextData {
                path: source_path.to_path_buf(),
                source,
            })?;
        }
        return Ok(());
    }

    if slug_changed {
        write_normalized_text(source_path, text)?;
    }

    Ok(())
}

fn load_installed_text(path: &Path, package: &str) -> Result<Option<NormalizedText>, DavarError> {
    if !path.exists() {
        return Ok(None);
    }

    let contents = fs::read_to_string(path).map_err(|source| DavarError::ReadTextData {
        path: path.to_path_buf(),
        source,
    })?;
    let text = serde_json::from_str::<NormalizedText>(&contents).map_err(|source| {
        DavarError::ParseTextData {
            path: path.to_path_buf(),
            source,
        }
    })?;
    text.validate()
        .map_err(|message| DavarError::InvalidDownloadedText {
            package: package.to_owned(),
            message,
        })?;

    Ok(Some(text))
}

fn has_installed_translation() -> Result<bool, DavarError> {
    let dir = translations_dir()?;
    if dir.exists() {
        let has_json = fs::read_dir(&dir)
            .map_err(|source| DavarError::ReadTextData {
                path: dir.clone(),
                source,
            })?
            .filter_map(Result::ok)
            .any(|entry| entry.path().extension().and_then(|value| value.to_str()) == Some("json"));
        if has_json {
            return Ok(true);
        }
    }

    Ok(legacy_installed_translation_path()?.exists())
}

pub fn discover_translation_options(
    scope: TextScope,
) -> Result<Vec<TranslationOption>, DavarError> {
    let client = sefaria_client()?;

    discover_translation_options_with_client(&client, scope)
}

pub fn translation_slug(translation: &TranslationOption) -> String {
    slug_from_title(&translation.version_title)
}

pub fn normalized_text_slug(text: &NormalizedText) -> String {
    if text.slug.trim().is_empty() {
        slug_from_title(&text.version_title)
    } else {
        text.slug.clone()
    }
}

pub fn unique_translation_slugs(translations: &[TranslationOption]) -> Vec<String> {
    let mut base_counts = HashMap::<String, usize>::new();
    for translation in translations {
        *base_counts
            .entry(translation_slug(translation))
            .or_default() += 1;
    }

    let mut used = HashSet::new();
    translations
        .iter()
        .enumerate()
        .map(|(index, translation)| {
            let base = translation_slug(translation);
            let needs_suffix = base_counts.get(&base).copied().unwrap_or(0) > 1;
            let mut candidate = if needs_suffix {
                let suffix = language_suffix(translation);
                if suffix.is_empty() {
                    format!("{}-{}", base, index + 1)
                } else {
                    format!("{base}-{suffix}")
                }
            } else {
                base.clone()
            };

            if used.contains(&candidate) {
                candidate = format!("{}-{}", base, index + 1);
            }
            used.insert(candidate.clone());
            candidate
        })
        .collect()
}

pub fn slug_from_title(title: &str) -> String {
    slug_from_parts(&[title])
}

pub fn slug_from_parts(parts: &[&str]) -> String {
    let mut slug = String::new();
    let mut previous_separator = true;

    for part in parts {
        let trimmed = part.trim();
        if trimmed.is_empty() {
            continue;
        }

        if !previous_separator {
            slug.push('-');
            previous_separator = true;
        }

        for character in trimmed.chars().flat_map(char::to_lowercase) {
            if character.is_ascii_alphanumeric() {
                slug.push(character);
                previous_separator = false;
            } else if !previous_separator {
                slug.push('-');
                previous_separator = true;
            }
        }
    }

    while slug.ends_with('-') {
        slug.pop();
    }

    if slug.is_empty() {
        "translation".to_owned()
    } else {
        slug
    }
}

pub fn install_selection(selection: &SetupSelection) -> Result<RunOutput, DavarError> {
    install_selection_with_progress(selection, |_| {})
}

pub fn install_selection_with_progress(
    selection: &SetupSelection,
    mut report_progress: impl FnMut(InstallProgress),
) -> Result<RunOutput, DavarError> {
    if selection.translations.is_empty() {
        return Err(DavarError::InvalidCli(
            "select at least one Sefaria translation".to_owned(),
        ));
    }

    let client = sefaria_client()?;
    let hebrew_path = installed_hebrew_path()?;
    let selected_translations = dedupe_translations(&selection.translations);

    if !selection.force && (hebrew_path.exists() || has_installed_translation()?) {
        return Ok(RunOutput {
            stdout: String::new(),
            warnings: vec![format!(
                "{} already contains installed texts; pass --force to replace them",
                text_data_dir()?.display()
            )],
        });
    }

    prepare_install_directory(selection.force)?;
    remove_legacy_search_index()?;

    let mut warnings = Vec::new();
    let book_total = books_for_scope(selection.scope).count();
    let total = book_total
        .saturating_mul(1 + selected_translations.len())
        .saturating_add(2 + selected_translations.len());
    let mut current = 0usize;

    emit_progress(
        &mut report_progress,
        current,
        total,
        "Preparing local text directory",
    );
    let hebrew = download_hebrew_text(
        &client,
        selection.scope,
        &mut current,
        total,
        &mut report_progress,
    )?;
    hebrew
        .validate()
        .map_err(|message| DavarError::InvalidDownloadedText {
            package: "hebrew".to_owned(),
            message,
        })?;
    write_normalized_text(&hebrew_path, &hebrew)?;
    current += 1;

    let selected_slugs = unique_translation_slugs(&selected_translations);
    for (translation, slug) in selected_translations.iter().zip(&selected_slugs) {
        let mut normalized = download_translation_text(
            &client,
            selection.scope,
            translation,
            &mut warnings,
            &mut current,
            total,
            &mut report_progress,
        )?;
        normalized
            .validate()
            .map_err(|message| DavarError::InvalidDownloadedText {
                package: translation.version_title.clone(),
                message,
            })?;
        emit_progress(
            &mut report_progress,
            current,
            total,
            format!("Writing translation: {}", translation.version_title),
        );
        normalized.slug = slug.clone();
        write_normalized_text(&installed_translation_path(slug)?, &normalized)?;
        current += 1;
    }

    let mut config = Config::load_or_default()?;
    config.record_installation(selection.scope, &selected_translations);
    config::write_config(&config)?;
    current = total;
    emit_progress(
        &mut report_progress,
        current,
        total,
        "Installation complete",
    );

    Ok(RunOutput {
        stdout: format!(
            "Installed {} with {} translation(s) in {}\n",
            selection.scope,
            selected_translations.len(),
            text_data_dir()?.display()
        ),
        warnings,
    })
}

pub fn install_additional_translations_with_progress(
    scope: TextScope,
    translations: &[TranslationOption],
    mut report_progress: impl FnMut(InstallProgress),
) -> Result<RunOutput, DavarError> {
    let selected_translations = dedupe_translations(translations);
    if selected_translations.is_empty() {
        return Err(DavarError::InvalidCli(
            "select at least one Sefaria translation".to_owned(),
        ));
    }

    if !installed_hebrew_path()?.exists() {
        return Err(DavarError::MissingInstalledTexts);
    }

    let translations_dir = translations_dir()?;
    fs::create_dir_all(&translations_dir).map_err(|source| DavarError::CreateTextDir {
        path: translations_dir.clone(),
        source,
    })?;

    let client = sefaria_client()?;
    let mut config = Config::load_or_default()?;
    let mut used_slugs = config
        .installed_translations
        .iter()
        .map(|translation| translation.slug.clone())
        .collect::<HashSet<_>>();
    let installed_keys = config
        .installed_translations
        .iter()
        .map(|translation| {
            translation_identity(&translation.version_title, &translation.actual_language)
        })
        .collect::<HashSet<_>>();
    let mut warnings = Vec::new();
    let new_translations = selected_translations
        .into_iter()
        .filter(|translation| {
            let installed = installed_keys.contains(&translation_identity(
                &translation.version_title,
                &translation.actual_language,
            ));
            if installed {
                warnings.push(format!(
                    "translation `{}` is already installed",
                    translation.version_title
                ));
            }
            !installed
        })
        .collect::<Vec<_>>();

    if new_translations.is_empty() {
        return Ok(RunOutput {
            stdout: String::new(),
            warnings,
        });
    }

    let book_total = books_for_scope(scope).count();
    let total = book_total
        .saturating_mul(new_translations.len())
        .saturating_add(1 + new_translations.len());
    let mut current = 0usize;

    emit_progress(
        &mut report_progress,
        current,
        total,
        "Preparing translation install",
    );

    let mut installed_count = 0usize;
    for translation in &new_translations {
        let slug = unique_slug_for_translation(translation, &mut used_slugs);
        let mut normalized = download_translation_text(
            &client,
            scope,
            translation,
            &mut warnings,
            &mut current,
            total,
            &mut report_progress,
        )?;
        normalized
            .validate()
            .map_err(|message| DavarError::InvalidDownloadedText {
                package: translation.version_title.clone(),
                message,
            })?;
        emit_progress(
            &mut report_progress,
            current,
            total,
            format!("Writing translation: {}", translation.version_title),
        );
        normalized.slug = slug.clone();
        write_normalized_text(&installed_translation_path(&slug)?, &normalized)?;
        config
            .installed_translations
            .push(config::TranslationConfig::from_option_with_slug(
                scope,
                translation,
                slug.clone(),
            ));
        if config.active_translation.trim().is_empty() {
            config.active_translation = slug;
        }
        current += 1;
        installed_count += 1;
    }

    config::write_config(&config)?;
    emit_progress(
        &mut report_progress,
        total,
        total,
        "Translation install complete",
    );

    Ok(RunOutput {
        stdout: format!("Installed {installed_count} additional translation(s)\n"),
        warnings,
    })
}

pub fn remove_installed_translation(config: &mut Config, slug: &str) -> Result<String, DavarError> {
    if config.installed_translations.len() <= 1 {
        return Err(DavarError::InvalidCli(
            "cannot remove the last installed translation".to_owned(),
        ));
    }

    let Some(index) = config
        .installed_translations
        .iter()
        .position(|translation| translation.slug == slug)
    else {
        return Err(DavarError::InvalidCli(format!(
            "translation `{slug}` is not installed"
        )));
    };

    let removed = config.installed_translations.remove(index);
    let path = installed_translation_path(&removed.slug)?;
    if path.exists() {
        fs::remove_file(&path).map_err(|source| DavarError::WriteTextData {
            path: path.clone(),
            source,
        })?;
    }

    if config.active_translation == removed.slug {
        config.active_translation = config
            .installed_translations
            .first()
            .map_or_else(String::new, |translation| translation.slug.clone());
    }
    config.clear_mode_translation_slug(&removed.slug);
    let active_translation = config.active_translation.clone();
    config.set_active_translation(&active_translation);
    config::write_config(config)?;

    Ok(removed.version_title)
}

fn dedupe_translations(translations: &[TranslationOption]) -> Vec<TranslationOption> {
    let mut seen = HashSet::new();
    let mut deduped = Vec::new();

    for translation in translations {
        if seen.insert(translation_slug(translation)) {
            deduped.push(translation.clone());
        }
    }

    deduped
}

fn unique_slug_for_translation(
    translation: &TranslationOption,
    used_slugs: &mut HashSet<String>,
) -> String {
    let base = translation_slug(translation);
    if used_slugs.insert(base.clone()) {
        return base;
    }

    let suffix = language_suffix(translation);
    if !suffix.is_empty() {
        let candidate = format!("{base}-{suffix}");
        if used_slugs.insert(candidate.clone()) {
            return candidate;
        }
    }

    for index in 2.. {
        let candidate = format!("{base}-{index}");
        if used_slugs.insert(candidate.clone()) {
            return candidate;
        }
    }

    unreachable!("unbounded slug suffix loop should always return");
}

pub fn translation_option_key(option: &TranslationOption) -> String {
    translation_identity(&option.version_title, &option.actual_language)
}

fn translation_identity(version_title: &str, actual_language: &str) -> String {
    format!(
        "{}\t{}",
        actual_language.trim().to_lowercase(),
        version_title.trim().to_lowercase()
    )
}

fn prepare_install_directory(force: bool) -> Result<(), DavarError> {
    if !force {
        return Ok(());
    }

    let dir = translations_dir()?;
    if dir.exists() {
        fs::remove_dir_all(&dir).map_err(|source| DavarError::WriteTextData {
            path: dir.clone(),
            source,
        })?;
    }

    let legacy_translation = legacy_installed_translation_path()?;
    if legacy_translation.exists() {
        fs::remove_file(&legacy_translation).map_err(|source| DavarError::WriteTextData {
            path: legacy_translation.clone(),
            source,
        })?;
    }

    let legacy_search_index = legacy_search_index_path()?;
    if legacy_search_index.exists() {
        fs::remove_file(&legacy_search_index).map_err(|source| DavarError::WriteTextData {
            path: legacy_search_index.clone(),
            source,
        })?;
    }

    Ok(())
}

pub fn default_translation_for_scope(scope: TextScope) -> Result<TranslationOption, DavarError> {
    let options = discover_translation_options(scope)?;

    options
        .into_iter()
        .next()
        .ok_or_else(|| DavarError::DownloadFailed {
            url: "Sefaria versions".to_owned(),
            message: "no translations were returned by Sefaria".to_owned(),
        })
}

pub fn format_translation_options(options: &[TranslationOption]) -> String {
    let mut output = String::from("Available Sefaria translations:\n");

    for (index, option) in options.iter().enumerate() {
        let completeness = if option.is_complete() {
            "complete"
        } else {
            "partial"
        };
        output.push_str(&format!(
            "{}. {} [{}; {}; {}; license: {}]\n",
            index + 1,
            option.version_title,
            option.language_label,
            option.coverage_label(),
            completeness,
            empty_as_unknown(&option.license)
        ));
    }

    output
}

pub fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];

    if bytes < 1024 {
        return format!("{bytes} B");
    }

    let mut value = bytes as f64;
    let mut unit_index = 0usize;
    while value >= 1024.0 && unit_index < UNITS.len() - 1 {
        value /= 1024.0;
        unit_index += 1;
    }

    format!("{value:.1} {}", UNITS[unit_index])
}

pub fn normalize_source_text(text: &str) -> String {
    let stripped = ammonia::Builder::empty().clean(text).to_string();
    let decoded = html_escape::decode_html_entities(&stripped);

    clean_text_artifacts(decoded.as_ref(), MarkPolicy::StripCantillation)
}

pub fn normalize_hebrew_source_text(text: &str) -> String {
    let stripped = ammonia::Builder::empty().clean(text).to_string();
    let decoded = html_escape::decode_html_entities(&stripped);

    clean_text_artifacts(decoded.as_ref(), MarkPolicy::KeepCantillation)
}

pub fn hebrew_for_display(text: &str, marks: HebrewMarks) -> String {
    text.chars()
        .filter(|character| match marks {
            HebrewMarks::Consonants => {
                !is_cantillation_mark(*character) && !is_nikkud_mark(*character)
            }
            HebrewMarks::Vowels => !is_cantillation_mark(*character),
            HebrewMarks::Cantillation => true,
        })
        .collect()
}

fn discover_translation_options_with_client(
    client: &Client,
    scope: TextScope,
) -> Result<Vec<TranslationOption>, DavarError> {
    let total_books = books_for_scope(scope).count();
    let mut by_key: HashMap<(String, String), TranslationOption> = HashMap::new();

    for book in books_for_scope(scope) {
        let url = versions_url(book.name)?;
        let response =
            client
                .get(url.clone())
                .send()
                .map_err(|source| DavarError::DownloadFailed {
                    url: url.to_string(),
                    message: source.to_string(),
                })?;

        if !response.status().is_success() {
            return Err(DavarError::DownloadFailed {
                url: url.to_string(),
                message: format!("HTTP {}", response.status()),
            });
        }

        let versions = response.json::<Vec<SefariaVersion>>().map_err(|source| {
            DavarError::DownloadFailed {
                url: url.to_string(),
                message: source.to_string(),
            }
        })?;

        for version in versions {
            if is_hebrew_version(&version) || version.version_title.trim().is_empty() {
                continue;
            }

            let language_label = api_language_label(&version);
            let actual_language = version
                .actual_language
                .clone()
                .filter(|value| !value.trim().is_empty())
                .unwrap_or_else(|| version.language.clone());
            let key = (language_label.clone(), version.version_title.clone());
            let entry = by_key.entry(key).or_insert_with(|| TranslationOption {
                language: version.language.clone(),
                actual_language,
                language_label,
                version_title: version.version_title.clone(),
                license: version.license.clone().unwrap_or_default(),
                version_source: version.version_source.clone().unwrap_or_default(),
                priority: priority_value(&version.priority),
                covered_books: 0,
                total_books,
            });

            entry.covered_books += 1;
            entry.priority = entry.priority.max(priority_value(&version.priority));
            if entry.license.is_empty() {
                entry.license = version.license.clone().unwrap_or_default();
            }
            if entry.version_source.is_empty() {
                entry.version_source = version.version_source.clone().unwrap_or_default();
            }
        }
    }

    let mut options = by_key.into_values().collect::<Vec<_>>();
    options.sort_by(|a, b| {
        b.is_complete()
            .cmp(&a.is_complete())
            .then_with(|| b.covered_books.cmp(&a.covered_books))
            .then_with(|| b.priority.total_cmp(&a.priority))
            .then_with(|| a.language_label.cmp(&b.language_label))
            .then_with(|| a.version_title.cmp(&b.version_title))
    });

    Ok(options)
}

fn download_hebrew_text(
    client: &Client,
    scope: TextScope,
    current: &mut usize,
    total: usize,
    report_progress: &mut impl FnMut(InstallProgress),
) -> Result<NormalizedText, DavarError> {
    let mut books = Vec::new();
    let mut version_source = String::new();
    let mut license = String::new();

    for book in books_for_scope(scope) {
        emit_progress(
            report_progress,
            *current,
            total,
            format!("Downloading Hebrew: {}", book.name),
        );
        let url = text_url(book.name, &[("vhe", HEBREW_VERSION_TITLE)])?;
        let raw = request_text_with_progress(
            client,
            &url,
            *current,
            total,
            format!("Downloading Hebrew: {}", book.name),
            report_progress,
        )?;

        if raw.book_name() != book.name {
            return Err(DavarError::InvalidDownloadedText {
                package: "hebrew".to_owned(),
                message: format!("expected {}, got {}", book.name, raw.book_name()),
            });
        }

        if raw.he_version_title.as_deref() != Some(HEBREW_VERSION_TITLE) {
            return Err(DavarError::InvalidDownloadedText {
                package: "hebrew".to_owned(),
                message: format!(
                    "expected Hebrew version `{HEBREW_VERSION_TITLE}`, got `{}`",
                    raw.he_version_title.as_deref().unwrap_or("missing")
                ),
            });
        }

        if version_source.is_empty() {
            version_source = raw.he_version_source.clone().unwrap_or_default();
        }
        if license.is_empty() {
            license = raw.he_license.clone().unwrap_or_default();
        }

        books.push(NormalizedBook {
            name: book.name.to_owned(),
            hebrew_name: raw
                .he_title
                .filter(|title| !title.trim().is_empty())
                .unwrap_or_else(|| book.hebrew_name.to_owned()),
            chapters: value_to_chapters(raw.he.as_ref(), MarkPolicy::KeepCantillation),
        });
        *current += 1;
    }

    Ok(NormalizedText {
        slug: slug_from_title(HEBREW_VERSION_TITLE),
        source: "Sefaria API".to_owned(),
        source_id: "sefaria".to_owned(),
        source_url: SEFARIA_BASE_URL.to_owned(),
        version_title: HEBREW_VERSION_TITLE.to_owned(),
        version_source,
        license,
        language: "he".to_owned(),
        actual_language: "he".to_owned(),
        direction: TextDirection::Rtl,
        scope,
        allow_missing_segments: false,
        books,
    })
}

fn download_translation_text(
    client: &Client,
    scope: TextScope,
    translation: &TranslationOption,
    warnings: &mut Vec<String>,
    current: &mut usize,
    total: usize,
    report_progress: &mut impl FnMut(InstallProgress),
) -> Result<NormalizedText, DavarError> {
    let mut books = Vec::new();

    for book in books_for_scope(scope) {
        emit_progress(
            report_progress,
            *current,
            total,
            format!(
                "Downloading translation: {} / {}",
                translation.version_title, book.name
            ),
        );
        let url = text_url(book.name, &[("ven", &translation.version_title)])?;
        let raw = request_text_with_progress(
            client,
            &url,
            *current,
            total,
            format!(
                "Downloading translation: {} / {}",
                translation.version_title, book.name
            ),
            report_progress,
        )?;

        if raw.version_title.as_deref() != Some(translation.version_title.as_str()) {
            warnings.push(format!(
                "translation `{}` is not available for {}; leaving that book untranslated",
                translation.version_title, book.name
            ));
            books.push(NormalizedBook {
                name: book.name.to_owned(),
                hebrew_name: raw
                    .he_title
                    .filter(|title| !title.trim().is_empty())
                    .unwrap_or_else(|| book.hebrew_name.to_owned()),
                chapters: Vec::new(),
            });
            *current += 1;
            continue;
        }

        books.push(NormalizedBook {
            name: book.name.to_owned(),
            hebrew_name: raw
                .he_title
                .filter(|title| !title.trim().is_empty())
                .unwrap_or_else(|| book.hebrew_name.to_owned()),
            chapters: value_to_chapters(raw.text.as_ref(), MarkPolicy::StripCantillation),
        });
        *current += 1;
    }

    Ok(NormalizedText {
        slug: translation_slug(translation),
        source: "Sefaria API".to_owned(),
        source_id: "sefaria".to_owned(),
        source_url: SEFARIA_BASE_URL.to_owned(),
        version_title: translation.version_title.clone(),
        version_source: translation.version_source.clone(),
        license: translation.license.clone(),
        language: translation.language.clone(),
        actual_language: translation.actual_language.clone(),
        direction: TextDirection::Ltr,
        scope,
        allow_missing_segments: true,
        books,
    })
}

fn emit_progress(
    report_progress: &mut impl FnMut(InstallProgress),
    current: usize,
    total: usize,
    message: impl Into<String>,
) {
    report_progress(InstallProgress {
        current,
        total,
        message: message.into(),
        downloaded_bytes: None,
        total_bytes: None,
        eta: None,
    });
}

fn emit_progress_with_bytes(
    report_progress: &mut impl FnMut(InstallProgress),
    current: usize,
    total: usize,
    message: &str,
    downloaded_bytes: u64,
    total_bytes: Option<u64>,
    eta: Option<Duration>,
) {
    report_progress(InstallProgress {
        current,
        total,
        message: message.to_owned(),
        downloaded_bytes: Some(downloaded_bytes),
        total_bytes,
        eta,
    });
}

fn request_text_with_progress(
    client: &Client,
    url: &Url,
    current: usize,
    total: usize,
    message: String,
    report_progress: &mut impl FnMut(InstallProgress),
) -> Result<SefariaTextResponse, DavarError> {
    let response = client
        .get(url.clone())
        .send()
        .map_err(|source| DavarError::DownloadFailed {
            url: url.to_string(),
            message: source.to_string(),
        })?;

    if !response.status().is_success() {
        return Err(DavarError::DownloadFailed {
            url: url.to_string(),
            message: format!("HTTP {}", response.status()),
        });
    }

    let total_bytes = response_content_length(&response);
    if let Some(total_bytes) = total_bytes {
        emit_progress_with_bytes(
            report_progress,
            current,
            total,
            &message,
            0,
            Some(total_bytes),
            None,
        );
    }
    let bytes = read_response_bytes(
        response,
        url,
        current,
        total,
        &message,
        total_bytes,
        report_progress,
    )?;

    serde_json::from_slice::<SefariaTextResponse>(&bytes).map_err(|source| {
        DavarError::DownloadFailed {
            url: url.to_string(),
            message: source.to_string(),
        }
    })
}

fn read_response_bytes(
    mut response: Response,
    url: &Url,
    current: usize,
    total: usize,
    message: &str,
    total_bytes: Option<u64>,
    report_progress: &mut impl FnMut(InstallProgress),
) -> Result<Vec<u8>, DavarError> {
    let mut bytes = Vec::with_capacity(
        total_bytes
            .and_then(|bytes| usize::try_from(bytes).ok())
            .unwrap_or_default(),
    );
    let started_at = Instant::now();
    let mut downloaded_bytes = 0u64;
    let mut buffer = [0u8; 16 * 1024];

    loop {
        let read = response
            .read(&mut buffer)
            .map_err(|source| DavarError::DownloadFailed {
                url: url.to_string(),
                message: source.to_string(),
            })?;
        if read == 0 {
            break;
        }

        bytes.extend_from_slice(&buffer[..read]);
        downloaded_bytes += read as u64;
        if total_bytes.is_some() {
            let eta = total_bytes.and_then(|total_bytes| {
                estimate_download_eta(started_at.elapsed(), downloaded_bytes, total_bytes)
            });
            emit_progress_with_bytes(
                report_progress,
                current,
                total,
                message,
                downloaded_bytes,
                total_bytes,
                eta,
            );
        }
    }

    Ok(bytes)
}

fn value_to_chapters(value: Option<&Value>, mark_policy: MarkPolicy) -> Vec<NormalizedChapter> {
    let Some(Value::Array(chapters)) = value else {
        return Vec::new();
    };

    if chapters.first().is_some_and(Value::is_string) {
        return vec![NormalizedChapter {
            number: 1,
            verses: strings_to_verses(chapters, mark_policy),
        }];
    }

    chapters
        .iter()
        .enumerate()
        .filter_map(|(chapter_index, chapter)| {
            let Value::Array(verses) = chapter else {
                return None;
            };

            Some(NormalizedChapter {
                number: (chapter_index + 1) as u32,
                verses: strings_to_verses(verses, mark_policy),
            })
        })
        .collect()
}

fn strings_to_verses(values: &[Value], mark_policy: MarkPolicy) -> Vec<NormalizedVerse> {
    values
        .iter()
        .enumerate()
        .filter_map(|(verse_index, value)| {
            let Value::String(text) = value else {
                return None;
            };

            Some(NormalizedVerse {
                number: (verse_index + 1) as u32,
                text: match mark_policy {
                    MarkPolicy::KeepCantillation => normalize_hebrew_source_text(text),
                    MarkPolicy::StripCantillation => normalize_source_text(text),
                },
            })
        })
        .collect()
}

fn versions_url(book: &str) -> Result<Url, DavarError> {
    let mut url = Url::parse(SEFARIA_BASE_URL).map_err(|source| DavarError::DownloadFailed {
        url: SEFARIA_BASE_URL.to_owned(),
        message: source.to_string(),
    })?;
    url.path_segments_mut()
        .map_err(|_| DavarError::NonHttpsDownloadUrl(SEFARIA_BASE_URL.to_owned()))?
        .extend(["api", "texts", "versions", book]);
    ensure_https(url)
}

fn text_url(book: &str, params: &[(&str, &str)]) -> Result<Url, DavarError> {
    let mut url = Url::parse(SEFARIA_BASE_URL).map_err(|source| DavarError::DownloadFailed {
        url: SEFARIA_BASE_URL.to_owned(),
        message: source.to_string(),
    })?;
    url.path_segments_mut()
        .map_err(|_| DavarError::NonHttpsDownloadUrl(SEFARIA_BASE_URL.to_owned()))?
        .extend(["api", "texts", book]);
    {
        let mut pairs = url.query_pairs_mut();
        pairs
            .append_pair("context", "0")
            .append_pair("commentary", "0")
            .append_pair("pad", "0");
        for (key, value) in params {
            pairs.append_pair(key, value);
        }
    }

    ensure_https(url)
}

fn ensure_https(url: Url) -> Result<Url, DavarError> {
    if url.scheme() != "https" {
        return Err(DavarError::NonHttpsDownloadUrl(url.to_string()));
    }

    Ok(url)
}

fn sefaria_client() -> Result<Client, DavarError> {
    Client::builder()
        .timeout(Duration::from_secs(REQUEST_TIMEOUT_SECONDS))
        .user_agent("davar-cli/0.1")
        .no_gzip()
        .no_brotli()
        .no_deflate()
        .build()
        .map_err(|source| DavarError::DownloadFailed {
            url: "reqwest client".to_owned(),
            message: source.to_string(),
        })
}

fn estimate_download_eta(
    elapsed: Duration,
    downloaded_bytes: u64,
    total_bytes: u64,
) -> Option<Duration> {
    if downloaded_bytes == 0 || downloaded_bytes >= total_bytes || elapsed.is_zero() {
        return None;
    }

    let bytes_per_second = downloaded_bytes as f64 / elapsed.as_secs_f64();
    if bytes_per_second <= 0.0 {
        return None;
    }

    let remaining_bytes = total_bytes - downloaded_bytes;
    Some(Duration::from_secs_f64(
        remaining_bytes as f64 / bytes_per_second,
    ))
}

fn response_content_length(response: &Response) -> Option<u64> {
    response
        .headers()
        .get(CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<u64>().ok())
        .or_else(|| response.content_length())
}

fn is_hebrew_version(version: &SefariaVersion) -> bool {
    version.language == "he" || version.actual_language.as_deref() == Some("he")
}

fn priority_value(value: &Value) -> f64 {
    match value {
        Value::Number(number) => number.as_f64().unwrap_or(0.0),
        Value::String(text) => text.parse::<f64>().unwrap_or(0.0),
        _ => 0.0,
    }
}

fn api_language_label(version: &SefariaVersion) -> String {
    match version
        .actual_language
        .as_deref()
        .unwrap_or(&version.language)
    {
        "en" => "english",
        "pt" => "portuguese",
        "es" => "spanish",
        "fr" => "french",
        "de" => "german",
        "ru" => "russian",
        "it" => "italian",
        "he" => "hebrew",
        other => other,
    }
    .to_owned()
}

fn empty_as_unknown(value: &str) -> &str {
    if value.trim().is_empty() {
        "unknown"
    } else {
        value
    }
}

fn language_suffix(translation: &TranslationOption) -> String {
    let language = translation.actual_language.trim();
    if language.is_empty() {
        slug_from_parts(&[&translation.language])
    } else {
        slug_from_parts(&[language])
    }
}

fn slug_has_language_prefix(slug: &str) -> bool {
    let mut parts = slug.split('-');
    matches!(
        (parts.next(), parts.next()),
        (Some("en"), Some("en" | "pt" | "he" | "es" | "fr" | "de"))
            | (Some("pt"), Some("pt" | "en" | "he" | "es" | "fr" | "de"))
    )
}

fn clean_text_artifacts(text: &str, mark_policy: MarkPolicy) -> String {
    let mut normalized = String::with_capacity(text.len());
    let mut previous_was_whitespace = false;

    for character in canonicalize_mam_markers(text).chars() {
        if is_directional_control(character)
            || (mark_policy == MarkPolicy::StripCantillation && is_cantillation_mark(character))
        {
            continue;
        }

        if character == '\u{00A0}' || character.is_whitespace() {
            if !previous_was_whitespace {
                normalized.push(' ');
                previous_was_whitespace = true;
            }
            continue;
        }

        normalized.push(character);
        previous_was_whitespace = false;
    }

    normalized.trim().to_owned()
}

fn canonicalize_mam_markers(text: &str) -> String {
    text.replace("{ס}", "(ס)")
        .replace("{פ}", "(פ)")
        .replace("{ר}", "")
        .replace("{ש}", "")
}

fn is_directional_control(character: char) -> bool {
    matches!(
        character,
        '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}'
    )
}

fn is_cantillation_mark(character: char) -> bool {
    matches!(character, '\u{0591}'..='\u{05AF}')
}

fn is_nikkud_mark(character: char) -> bool {
    matches!(
        character,
        '\u{05B0}'..='\u{05BC}'
            | '\u{05BD}'
            | '\u{05BF}'
            | '\u{05C1}'..='\u{05C2}'
            | '\u{05C7}'
    )
}

fn write_normalized_text(path: &Path, text: &NormalizedText) -> Result<(), DavarError> {
    let Some(parent) = path.parent() else {
        return Err(DavarError::DataDirectoryUnavailable);
    };

    fs::create_dir_all(parent).map_err(|source| DavarError::CreateTextDir {
        path: parent.to_path_buf(),
        source,
    })?;

    let temp_path = path.with_extension("json.tmp");
    let contents =
        serde_json::to_string_pretty(text).map_err(|source| DavarError::SerializeTextData {
            path: path.to_path_buf(),
            source,
        })?;
    fs::write(&temp_path, contents).map_err(|source| DavarError::WriteTextData {
        path: temp_path.clone(),
        source,
    })?;
    fs::rename(&temp_path, path).map_err(|source| DavarError::ReplaceTextData {
        path: path.to_path_buf(),
        source,
    })
}

impl NormalizedText {
    pub fn validate(&self) -> Result<(), String> {
        if self.source.trim().is_empty() {
            return Err("missing source".to_owned());
        }

        if self.source_url.trim().is_empty() || !self.source_url.starts_with("https://") {
            return Err("source_url must use HTTPS".to_owned());
        }

        if self.version_title.trim().is_empty() {
            return Err("missing version_title".to_owned());
        }

        if self.language.trim().is_empty() {
            return Err("missing language".to_owned());
        }

        if self.books.is_empty() {
            return Err("no books found".to_owned());
        }

        for book in &self.books {
            if book.name.trim().is_empty() {
                return Err("book without name".to_owned());
            }

            if book.chapters.is_empty() && !self.allow_missing_segments {
                return Err(format!("book {} has no chapters", book.name));
            }

            for chapter in &book.chapters {
                if chapter.number == 0 {
                    return Err(format!("book {} has chapter number 0", book.name));
                }

                if chapter.verses.is_empty() && !self.allow_missing_segments {
                    return Err(format!(
                        "book {} chapter {} has no verses",
                        book.name, chapter.number
                    ));
                }

                for verse in &chapter.verses {
                    if verse.number == 0 {
                        return Err(format!(
                            "book {} chapter {} has an invalid verse number",
                            book.name, chapter.number
                        ));
                    }

                    if verse.text.trim().is_empty() && !self.allow_missing_segments {
                        return Err(format!(
                            "book {} chapter {} has an empty verse",
                            book.name, chapter.number
                        ));
                    }
                }
            }
        }

        Ok(())
    }
}

impl SefariaTextResponse {
    fn book_name(&self) -> &str {
        self.book.as_deref().or(self.title.as_deref()).unwrap_or("")
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{
        estimate_download_eta, format_bytes, format_translation_options, hebrew_for_display,
        normalize_hebrew_source_text, normalize_source_text, translation_slug,
        unique_translation_slugs, value_to_chapters, MarkPolicy, NormalizedBook, NormalizedChapter,
        NormalizedText, NormalizedVerse, TranslationOption,
    };
    use crate::app::HebrewMarks;
    use crate::verse::{TextDirection, TextScope};
    use std::time::Duration;

    #[test]
    fn normalize_source_text_should_strip_html_without_reordering_hebrew() {
        let normalized = normalize_source_text("<big>בְּ</big>רֵאשִׁ֖ית");

        assert_eq!(normalized, "בְּרֵאשִׁית");
    }

    #[test]
    fn normalize_source_text_should_strip_cantillation_but_keep_nikkud() {
        let normalized = normalize_source_text("שְׁמַ֖ע יִשְׂרָאֵ֑ל");

        assert_eq!(normalized, "שְׁמַע יִשְׂרָאֵל");
    }

    #[test]
    fn normalize_source_text_should_decode_nbsp_and_canonicalize_mam_markers() {
        let normalized = normalize_source_text(
            "נַחֲלָֽה׃&nbsp;<span class=\"mam-spi-samekh\">{ס}</span>&nbsp;&nbsp;",
        );

        assert_eq!(normalized, "נַחֲלָֽה׃ (ס)");
    }

    #[test]
    fn normalize_hebrew_source_text_should_preserve_parenthesized_mam_markers() {
        let normalized = normalize_hebrew_source_text("י֥וֹם אֶחָֽד׃ (פ)");

        assert_eq!(normalized, "י֥וֹם אֶחָֽד׃ (פ)");
    }

    #[test]
    fn normalize_source_text_should_preserve_translation_punctuation() {
        let normalized = normalize_source_text("Loose thyself [from] (the bands).");

        assert_eq!(normalized, "Loose thyself [from] (the bands).");
    }

    #[test]
    fn value_to_chapters_should_convert_nested_book_text() {
        let value = json!([["a", "b"], ["c"]]);

        let chapters = value_to_chapters(Some(&value), MarkPolicy::StripCantillation);

        assert_eq!(chapters.len(), 2);
        assert_eq!(chapters[0].verses[1].text, "b");
    }

    #[test]
    fn format_translation_options_should_show_coverage_and_license() {
        let output = format_translation_options(&[sample_translation_option()]);

        assert!(output.contains("5/5 books"));
        assert!(output.contains("Public Domain"));
    }

    #[test]
    fn format_translation_options_should_not_show_size() {
        let output = format_translation_options(&[sample_translation_option()]);

        assert!(!output.contains("size:"));
    }

    #[test]
    fn format_bytes_should_render_readable_units() {
        assert_eq!(format_bytes(0), "0 B");
        assert_eq!(format_bytes(1024), "1.0 KB");
        assert_eq!(format_bytes(1_572_864), "1.5 MB");
    }

    #[test]
    fn estimate_download_eta_should_return_remaining_time() {
        let eta = estimate_download_eta(Duration::from_secs(2), 50, 100);

        assert_eq!(eta, Some(Duration::from_secs(2)));
    }

    #[test]
    fn translation_slug_should_match_normalized_text_slug_parts() {
        assert_eq!(translation_slug(&sample_translation_option()), "jps");
    }

    #[test]
    fn unique_translation_slugs_should_only_add_language_when_title_collides() {
        let english = sample_translation_option();
        let mut portuguese = sample_translation_option();
        portuguese.language = "pt".to_owned();
        portuguese.actual_language = "pt".to_owned();
        portuguese.language_label = "portuguese".to_owned();

        assert_eq!(
            unique_translation_slugs(&[english, portuguese]),
            vec!["jps-en", "jps-pt"]
        );
    }

    #[test]
    fn hebrew_display_should_support_consonants_vowels_and_cantillation() {
        let source = normalize_hebrew_source_text("שְׁמַ֖ע יִשְׂרָאֵ֑ל");

        assert_eq!(
            hebrew_for_display(&source, HebrewMarks::Consonants),
            "שמע ישראל"
        );
        assert_eq!(
            hebrew_for_display(&source, HebrewMarks::Vowels),
            "שְׁמַע יִשְׂרָאֵל"
        );
        assert_eq!(
            hebrew_for_display(&source, HebrewMarks::Cantillation),
            "שְׁמַ֖ע יִשְׂרָאֵ֑ל"
        );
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

    #[test]
    fn normalized_text_validate_should_allow_translation_gaps() {
        let text = NormalizedText {
            slug: "version".to_owned(),
            source: "Sefaria".to_owned(),
            source_id: "sefaria".to_owned(),
            source_url: "https://www.sefaria.org".to_owned(),
            version_title: "Version".to_owned(),
            version_source: "https://www.sefaria.org".to_owned(),
            license: "unknown".to_owned(),
            language: "en".to_owned(),
            actual_language: "en".to_owned(),
            direction: TextDirection::Ltr,
            scope: TextScope::Torah,
            allow_missing_segments: true,
            books: vec![NormalizedBook {
                name: "Genesis".to_owned(),
                hebrew_name: "בראשית".to_owned(),
                chapters: vec![NormalizedChapter {
                    number: 1,
                    verses: vec![NormalizedVerse {
                        number: 1,
                        text: String::new(),
                    }],
                }],
            }],
        };

        assert_eq!(text.validate(), Ok(()));
    }
}
