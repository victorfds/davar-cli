use std::{
    fs,
    path::{Path, PathBuf},
    str::FromStr,
};

use serde::{Deserialize, Serialize};

use crate::{
    app::{ContentMode, HebrewMarks, ReaderLayout},
    errors::DavarError,
    texts::{NormalizedText, TranslationOption},
    verse::{DisplayMode, TextScope},
};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DisplayStyle {
    Simple,
    #[default]
    Boxed,
    Minimal,
    Colorful,
}

impl FromStr for DisplayStyle {
    type Err = DavarError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim().to_lowercase().as_str() {
            "simple" => Ok(Self::Simple),
            "boxed" => Ok(Self::Boxed),
            "minimal" => Ok(Self::Minimal),
            "colorful" => Ok(Self::Colorful),
            _ => Err(DavarError::InvalidCli(format!(
                "unsupported style `{value}`; expected `simple`, `boxed`, `minimal`, or `colorful`"
            ))),
        }
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum WeeklyCalendar {
    #[default]
    Diaspora,
    Israel,
}

impl WeeklyCalendar {
    pub fn diaspora_param(self) -> &'static str {
        match self {
            Self::Diaspora => "1",
            Self::Israel => "0",
        }
    }
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TranslationConfig {
    pub slug: String,
    pub language: String,
    pub actual_language: String,
    pub language_label: String,
    pub version_title: String,
    pub license: String,
    pub version_source: String,
    pub scope: TextScope,
    pub covered_books: usize,
    pub total_books: usize,
}

impl TranslationConfig {
    pub fn from_option(scope: TextScope, translation: &TranslationOption) -> Self {
        Self::from_option_with_slug(
            scope,
            translation,
            crate::texts::translation_slug(translation),
        )
    }

    pub fn from_option_with_slug(
        scope: TextScope,
        translation: &TranslationOption,
        slug: String,
    ) -> Self {
        Self {
            slug,
            language: translation.language.clone(),
            actual_language: translation.actual_language.clone(),
            language_label: translation.language_label.clone(),
            version_title: translation.version_title.clone(),
            license: translation.license.clone(),
            version_source: translation.version_source.clone(),
            scope,
            covered_books: translation.covered_books,
            total_books: translation.total_books,
        }
    }

    pub fn from_legacy(
        scope: TextScope,
        language_label: &str,
        version_title: &str,
        license: &str,
        version_source: &str,
    ) -> Option<Self> {
        if version_title.trim().is_empty() {
            return None;
        }

        let language = if language_label.trim().is_empty() {
            "unknown"
        } else {
            language_label
        };

        Some(Self {
            slug: crate::texts::slug_from_parts(&[language, version_title]),
            language: language.to_owned(),
            actual_language: language.to_owned(),
            language_label: language.to_owned(),
            version_title: version_title.to_owned(),
            license: license.to_owned(),
            version_source: version_source.to_owned(),
            scope,
            covered_books: 0,
            total_books: 0,
        })
    }

    fn to_option(&self) -> TranslationOption {
        TranslationOption {
            language: self.language.clone(),
            actual_language: self.actual_language.clone(),
            language_label: self.language_label.clone(),
            version_title: self.version_title.clone(),
            license: self.license.clone(),
            version_source: self.version_source.clone(),
            priority: 0.0,
            covered_books: self.covered_books,
            total_books: self.total_books,
        }
    }

    pub fn coverage_summary(&self) -> Option<String> {
        if self.total_books == 0 {
            return None;
        }

        let language = if !self.language_label.trim().is_empty() {
            self.language_label.as_str()
        } else if !self.actual_language.trim().is_empty() {
            self.actual_language.as_str()
        } else {
            self.language.as_str()
        };
        let completeness = if self.covered_books >= self.total_books {
            "complete"
        } else {
            "partial"
        };

        Some(format!(
            "{}; {}/{} books; {}",
            language, self.covered_books, self.total_books, completeness
        ))
    }
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ModeTranslationConfig {
    pub random: Option<String>,
    pub sequential: Option<String>,
    pub weekly: Option<String>,
}

impl ModeTranslationConfig {
    pub fn is_empty(&self) -> bool {
        self.random.is_none() && self.sequential.is_none() && self.weekly.is_none()
    }

    pub fn get(&self, mode: DisplayMode) -> Option<&str> {
        match mode {
            DisplayMode::Random => self.random.as_deref(),
            DisplayMode::Sequential => self.sequential.as_deref(),
            DisplayMode::Weekly => self.weekly.as_deref(),
        }
        .filter(|slug| !slug.trim().is_empty())
    }

    fn set(&mut self, mode: DisplayMode, slug: Option<String>) {
        match mode {
            DisplayMode::Random => self.random = slug,
            DisplayMode::Sequential => self.sequential = slug,
            DisplayMode::Weekly => self.weekly = slug,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub scope: TextScope,
    pub installed_translations: Vec<TranslationConfig>,
    pub active_translation: String,
    #[serde(skip_serializing_if = "ModeTranslationConfig::is_empty")]
    pub mode_translations: ModeTranslationConfig,
    #[serde(skip_serializing)]
    pub translation_language: String,
    #[serde(skip_serializing)]
    pub translation_version_title: String,
    #[serde(skip_serializing)]
    pub translation_license: String,
    #[serde(skip_serializing)]
    pub translation_source: String,
    pub display_mode: DisplayMode,
    pub weekly_calendar: WeeklyCalendar,
    pub style: DisplayStyle,
    pub content_mode: ContentMode,
    pub hebrew_marks: HebrewMarks,
    pub reader_layout: ReaderLayout,
    #[serde(rename = "show_hebrew", skip_serializing)]
    pub legacy_show_hebrew: Option<bool>,
    #[serde(rename = "show_translation", skip_serializing)]
    pub legacy_show_translation: Option<bool>,
    pub show_reference: bool,
    pub auto_align_by_direction: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            scope: TextScope::Torah,
            installed_translations: Vec::new(),
            active_translation: String::new(),
            mode_translations: ModeTranslationConfig::default(),
            translation_language: "english".to_owned(),
            translation_version_title: "The Holy Scriptures: A New Translation (JPS 1917)"
                .to_owned(),
            translation_license: String::new(),
            translation_source: String::new(),
            display_mode: DisplayMode::Random,
            weekly_calendar: WeeklyCalendar::Diaspora,
            style: DisplayStyle::Boxed,
            content_mode: ContentMode::SourceWithTranslation,
            hebrew_marks: HebrewMarks::Vowels,
            reader_layout: ReaderLayout::Stacked,
            legacy_show_hebrew: None,
            legacy_show_translation: None,
            show_reference: true,
            auto_align_by_direction: true,
        }
    }
}

impl Config {
    pub fn load_or_default() -> Result<Self, DavarError> {
        let path = config_path()?;

        if !path.exists() {
            return Ok(Self::default());
        }

        let contents = fs::read_to_string(&path).map_err(|source| DavarError::ReadConfig {
            path: path.clone(),
            source,
        })?;

        let mut config: Self =
            toml::from_str(&contents).map_err(|source| DavarError::ParseConfig { path, source })?;
        let original_config = config.clone();
        config.normalize_after_load();
        persist_normalized_config(&config_path()?, &original_config, &config)?;

        Ok(config)
    }

    pub fn apply_show_overrides(&mut self, style: Option<DisplayStyle>, mode: Option<DisplayMode>) {
        if let Some(style) = style {
            self.style = style;
        }

        if let Some(mode) = mode {
            self.display_mode = mode;
        }
    }

    pub fn record_installation(&mut self, scope: TextScope, translations: &[TranslationOption]) {
        self.scope = scope;
        let slugs = crate::texts::unique_translation_slugs(translations);
        self.installed_translations = translations
            .iter()
            .zip(slugs)
            .map(|(translation, slug)| {
                TranslationConfig::from_option_with_slug(scope, translation, slug)
            })
            .collect();

        if !self
            .installed_translations
            .iter()
            .any(|translation| translation.slug == self.active_translation)
        {
            self.active_translation = self
                .installed_translations
                .first()
                .map_or_else(String::new, |translation| translation.slug.clone());
        }

        self.sync_legacy_translation_fields();
        self.normalize_mode_translations(&[]);
    }

    pub fn to_toml_string(&self) -> Result<String, DavarError> {
        toml::to_string_pretty(self).map_err(DavarError::SerializeConfig)
    }

    pub fn active_translation_config(&self) -> Option<&TranslationConfig> {
        self.installed_translations
            .iter()
            .find(|translation| translation.slug == self.active_translation)
            .or_else(|| self.installed_translations.first())
    }

    pub fn active_translation_title(&self) -> &str {
        self.active_translation_config().map_or_else(
            || {
                if self.translation_version_title.trim().is_empty() {
                    "translation"
                } else {
                    self.translation_version_title.as_str()
                }
            },
            |translation| translation.version_title.as_str(),
        )
    }

    pub fn set_active_translation(&mut self, slug: &str) -> bool {
        if !self
            .installed_translations
            .iter()
            .any(|translation| translation.slug == slug)
        {
            return false;
        }

        self.active_translation = slug.to_owned();
        self.sync_legacy_translation_fields();

        true
    }

    pub fn translation_config_for_slug(&self, slug: &str) -> Option<&TranslationConfig> {
        self.installed_translations
            .iter()
            .find(|translation| translation.slug == slug)
    }

    pub fn resolve_installed_translation_slug(&self, value: &str) -> Option<&str> {
        let value = value.trim();
        if value.is_empty() {
            return None;
        }

        self.installed_translations
            .iter()
            .find(|translation| {
                translation.slug == value || translation.version_title.eq_ignore_ascii_case(value)
            })
            .map(|translation| translation.slug.as_str())
    }

    pub fn set_mode_translation_from_value(
        &mut self,
        mode: DisplayMode,
        value: &str,
    ) -> Result<String, DavarError> {
        let Some(slug) = self.resolve_installed_translation_slug(value) else {
            return Err(DavarError::InvalidCli(format!(
                "translation `{value}` is not installed; run `davar-cli config translations` to list installed values"
            )));
        };
        let slug = slug.to_owned();
        self.mode_translations.set(mode, Some(slug.clone()));

        Ok(slug)
    }

    pub fn clear_mode_translation(&mut self, mode: DisplayMode) {
        self.mode_translations.set(mode, None);
    }

    pub fn clear_mode_translation_slug(&mut self, slug: &str) {
        for mode in DisplayMode::ALL {
            if self.mode_translations.get(mode) == Some(slug) {
                self.clear_mode_translation(mode);
            }
        }
    }

    pub fn resolved_translation_slug_for_mode(&self, mode: DisplayMode) -> Option<&str> {
        self.mode_translations
            .get(mode)
            .filter(|slug| self.translation_config_for_slug(slug).is_some())
            .or_else(|| self.resolve_installed_translation_slug(&self.active_translation))
            .or_else(|| {
                self.installed_translations
                    .first()
                    .map(|translation| translation.slug.as_str())
            })
    }

    pub fn show_hebrew(&self) -> bool {
        self.content_mode.show_hebrew()
    }

    pub fn show_translation(&self) -> bool {
        self.content_mode.show_translation()
    }

    pub fn cycle_content_mode(&mut self) {
        self.content_mode = self.content_mode.next();
    }

    pub fn cycle_hebrew_marks(&mut self) {
        self.hebrew_marks = self.hebrew_marks.next();
    }

    pub fn cycle_reader_layout(&mut self) {
        self.reader_layout = self.reader_layout.next();
    }

    pub fn normalize_after_load(&mut self) {
        self.migrate_legacy_content_mode();

        if self.installed_translations.is_empty() {
            if let Some(legacy) = TranslationConfig::from_legacy(
                self.scope,
                &self.translation_language,
                &self.translation_version_title,
                &self.translation_license,
                &self.translation_source,
            ) {
                self.active_translation = legacy.slug.clone();
                self.installed_translations.push(legacy);
            }
        }

        let slug_migrations = self.normalize_translation_slugs();
        self.hydrate_translation_coverage_from_installed_texts();

        if self.active_translation.trim().is_empty()
            || !self
                .installed_translations
                .iter()
                .any(|translation| translation.slug == self.active_translation)
        {
            self.active_translation = self
                .installed_translations
                .first()
                .map_or_else(String::new, |translation| translation.slug.clone());
        }

        self.normalize_mode_translations(&slug_migrations);
        self.sync_legacy_translation_fields();
    }

    fn normalize_translation_slugs(&mut self) -> Vec<(String, String)> {
        if self.installed_translations.is_empty() {
            return Vec::new();
        }

        let previous_active = self.active_translation.clone();
        let options = self
            .installed_translations
            .iter()
            .map(TranslationConfig::to_option)
            .collect::<Vec<_>>();
        let slugs = crate::texts::unique_translation_slugs(&options);
        let mut next_active = None;
        let mut migrations = Vec::new();

        for (translation, slug) in self.installed_translations.iter_mut().zip(slugs) {
            let previous_slug = translation.slug.clone();
            if translation.slug == previous_active {
                next_active = Some(slug.clone());
            }
            translation.slug = slug.clone();
            if previous_slug != slug {
                migrations.push((previous_slug, slug));
            }
        }

        if let Some(active) = next_active {
            self.active_translation = active;
        }

        migrations
    }

    fn normalize_mode_translations(&mut self, slug_migrations: &[(String, String)]) {
        for mode in DisplayMode::ALL {
            let normalized = self
                .mode_translations
                .get(mode)
                .and_then(|value| self.normalized_mode_translation_value(value, slug_migrations));
            self.mode_translations.set(mode, normalized);
        }
    }

    fn normalized_mode_translation_value(
        &self,
        value: &str,
        slug_migrations: &[(String, String)],
    ) -> Option<String> {
        if let Some(slug) = self.resolve_installed_translation_slug(value) {
            return Some(slug.to_owned());
        }

        slug_migrations
            .iter()
            .find(|(previous, _)| previous == value)
            .map(|(_, slug)| slug.clone())
    }

    fn hydrate_translation_coverage_from_installed_texts(&mut self) {
        for translation in &mut self.installed_translations {
            if translation.total_books > 0 {
                continue;
            }

            let Ok(path) = crate::texts::installed_translation_path(&translation.slug) else {
                continue;
            };
            let Ok(contents) = fs::read_to_string(path) else {
                continue;
            };
            let Some((covered_books, total_books)) =
                translation_coverage_from_normalized_text(&contents)
            else {
                continue;
            };

            translation.covered_books = covered_books;
            translation.total_books = total_books;
        }
    }

    fn migrate_legacy_content_mode(&mut self) {
        let (Some(show_hebrew), Some(show_translation)) =
            (self.legacy_show_hebrew, self.legacy_show_translation)
        else {
            self.legacy_show_hebrew = None;
            self.legacy_show_translation = None;
            return;
        };

        self.content_mode = match (show_hebrew, show_translation) {
            (true, true) => ContentMode::SourceWithTranslation,
            (true, false) => ContentMode::Source,
            (false, true) => ContentMode::Translation,
            (false, false) => ContentMode::SourceWithTranslation,
        };
        self.legacy_show_hebrew = None;
        self.legacy_show_translation = None;
    }

    fn sync_legacy_translation_fields(&mut self) {
        let Some((language_label, version_title, license, version_source)) =
            self.active_translation_config().map(|active| {
                (
                    active.language_label.clone(),
                    active.version_title.clone(),
                    active.license.clone(),
                    active.version_source.clone(),
                )
            })
        else {
            return;
        };

        self.translation_language = language_label;
        self.translation_version_title = version_title;
        self.translation_license = license;
        self.translation_source = version_source;
    }
}

fn translation_coverage_from_normalized_text(contents: &str) -> Option<(usize, usize)> {
    let text = serde_json::from_str::<NormalizedText>(contents).ok()?;
    let total_books = text.books.len();
    if total_books == 0 {
        return None;
    }

    let covered_books = text
        .books
        .iter()
        .filter(|book| !book.chapters.is_empty())
        .count();

    Some((covered_books, total_books))
}

pub fn config_path() -> Result<PathBuf, DavarError> {
    let Some(config_dir) = dirs::config_dir() else {
        return Err(DavarError::ConfigDirectoryUnavailable);
    };

    Ok(config_dir.join("davar-cli").join("config.toml"))
}

pub fn write_default_config(path: &Path) -> Result<bool, DavarError> {
    if path.exists() {
        return Ok(false);
    }

    let Some(parent) = path.parent() else {
        return Err(DavarError::ConfigDirectoryUnavailable);
    };

    fs::create_dir_all(parent).map_err(|source| DavarError::CreateConfigDir {
        path: parent.to_path_buf(),
        source,
    })?;

    let contents = Config::default().to_toml_string()?;
    fs::write(path, contents).map_err(|source| DavarError::WriteConfig {
        path: path.to_path_buf(),
        source,
    })?;

    Ok(true)
}

pub fn write_config(config: &Config) -> Result<(), DavarError> {
    let path = config_path()?;
    let Some(parent) = path.parent() else {
        return Err(DavarError::ConfigDirectoryUnavailable);
    };

    fs::create_dir_all(parent).map_err(|source| DavarError::CreateConfigDir {
        path: parent.to_path_buf(),
        source,
    })?;
    fs::write(&path, config.to_toml_string()?)
        .map_err(|source| DavarError::WriteConfig { path, source })
}

fn persist_normalized_config(
    path: &Path,
    original_config: &Config,
    config: &Config,
) -> Result<(), DavarError> {
    if config == original_config {
        return Ok(());
    }

    fs::write(path, config.to_toml_string()?).map_err(|source| DavarError::WriteConfig {
        path: path.to_path_buf(),
        source,
    })
}

#[cfg(test)]
mod tests {
    use super::{
        translation_coverage_from_normalized_text, write_default_config, Config, DisplayStyle,
        ModeTranslationConfig, TranslationConfig, WeeklyCalendar,
    };
    use crate::verse::{DisplayMode, TextScope};

    #[test]
    fn to_toml_string_should_use_expected_defaults() {
        let toml = Config::default()
            .to_toml_string()
            .expect("default config should serialize");

        assert!(toml.contains("scope = \"torah\""));
        assert!(toml.contains("display_mode = \"random\""));
        assert!(toml.contains("installed_translations = []"));
    }

    #[test]
    fn config_should_ignore_legacy_font_size_and_sources() {
        let config: Config = toml::from_str(
            r#"
font_size = "large"
language = "pt-br"
hebrew_source = "builtin"
random_mode = "daily"
"#,
        )
        .expect("legacy config should parse");

        assert_eq!(config.scope, TextScope::Torah);
        assert_eq!(config.weekly_calendar, WeeklyCalendar::Diaspora);
    }

    #[test]
    fn normalize_after_load_should_migrate_legacy_translation_fields() {
        let mut config: Config = toml::from_str(
            r#"
scope = "torah"
translation_language = "english"
translation_version_title = "JPS"
translation_license = "Public Domain"
translation_source = "https://www.sefaria.org"
"#,
        )
        .expect("legacy config should parse");

        config.normalize_after_load();

        assert_eq!(config.installed_translations.len(), 1);
        assert_eq!(config.active_translation, "jps");
        assert_eq!(config.installed_translations[0].covered_books, 0);
        assert_eq!(config.installed_translations[0].total_books, 0);
    }

    #[test]
    fn translation_config_should_serialize_coverage_fields() {
        let config = Config {
            installed_translations: vec![TranslationConfig {
                slug: "jps".to_owned(),
                language_label: "english".to_owned(),
                version_title: "JPS".to_owned(),
                covered_books: 39,
                total_books: 39,
                ..TranslationConfig::default()
            }],
            active_translation: "jps".to_owned(),
            ..Config::default()
        };

        let toml = config
            .to_toml_string()
            .expect("config should serialize coverage fields");

        assert!(toml.contains("covered_books = 39"));
        assert!(toml.contains("total_books = 39"));
    }

    #[test]
    fn mode_translations_should_serialize_configured_slugs() {
        let config = Config {
            mode_translations: ModeTranslationConfig {
                random: Some("jps".to_owned()),
                sequential: Some("sefaria-community".to_owned()),
                weekly: None,
            },
            ..Config::default()
        };

        let toml = config
            .to_toml_string()
            .expect("config should serialize mode translations");

        assert!(toml.contains("[mode_translations]"));
        assert!(toml.contains("random = \"jps\""));
        assert!(toml.contains("sequential = \"sefaria-community\""));
    }

    #[test]
    fn mode_translations_should_omit_empty_table() {
        let toml = Config::default()
            .to_toml_string()
            .expect("default config should serialize");

        assert!(!toml.contains("[mode_translations]"));
    }

    #[test]
    fn coverage_summary_should_describe_scope_completeness() {
        let translation = TranslationConfig {
            language_label: "english".to_owned(),
            covered_books: 6,
            total_books: 39,
            ..TranslationConfig::default()
        };

        assert_eq!(
            translation.coverage_summary().as_deref(),
            Some("english; 6/39 books; partial")
        );
    }

    #[test]
    fn translation_coverage_from_normalized_text_should_count_books_with_chapters() {
        let contents = r#"
{
  "slug": "jps",
  "source": "Sefaria API",
  "source_id": "sefaria",
  "source_url": "https://www.sefaria.org",
  "version_title": "JPS",
  "version_source": "https://www.sefaria.org",
  "license": "Public Domain",
  "language": "en",
  "actual_language": "en",
  "direction": "ltr",
  "scope": "tanakh",
  "allow_missing_segments": true,
  "books": [
    {
      "name": "Genesis",
      "hebrew_name": "בראשית",
      "chapters": [{"number": 1, "verses": [{"number": 1, "text": "In the beginning"}]}]
    },
    {
      "name": "Exodus",
      "hebrew_name": "שמות",
      "chapters": []
    }
  ]
}
"#;

        assert_eq!(
            translation_coverage_from_normalized_text(contents),
            Some((1, 2))
        );
    }

    #[test]
    fn set_active_translation_should_update_legacy_compatibility_fields() {
        let mut config = Config {
            installed_translations: vec![TranslationConfig {
                slug: "first".to_owned(),
                version_title: "First".to_owned(),
                ..TranslationConfig::default()
            }],
            ..Config::default()
        };

        assert!(config.set_active_translation("first"));
        assert_eq!(config.translation_version_title, "First");
    }

    #[test]
    fn normalize_after_load_should_remove_duplicated_language_slug_prefixes() {
        let mut config = Config {
            active_translation: "en-pt-publicado-em-5784-saymon-pires-da-silva-pt".to_owned(),
            installed_translations: vec![
                TranslationConfig {
                    slug: "en-en-tanakh-the-holy-scriptures-published-by-jps".to_owned(),
                    language: "en".to_owned(),
                    actual_language: "en".to_owned(),
                    language_label: "english".to_owned(),
                    version_title: "Tanakh: The Holy Scriptures, published by JPS".to_owned(),
                    ..TranslationConfig::default()
                },
                TranslationConfig {
                    slug: "en-pt-publicado-em-5784-saymon-pires-da-silva-pt".to_owned(),
                    language: "en".to_owned(),
                    actual_language: "pt".to_owned(),
                    language_label: "portuguese".to_owned(),
                    version_title: "Publicado em 5784, Saymon Pires da Silva [pt]".to_owned(),
                    ..TranslationConfig::default()
                },
            ],
            ..Config::default()
        };

        config.normalize_after_load();

        assert_eq!(
            config.installed_translations[0].slug,
            "tanakh-the-holy-scriptures-published-by-jps"
        );
        assert_eq!(
            config.active_translation,
            "publicado-em-5784-saymon-pires-da-silva-pt"
        );
    }

    #[test]
    fn normalize_after_load_should_normalize_mode_translation_title_to_slug() {
        let mut config = Config {
            installed_translations: vec![TranslationConfig {
                slug: "jps".to_owned(),
                version_title: "JPS".to_owned(),
                ..TranslationConfig::default()
            }],
            mode_translations: ModeTranslationConfig {
                random: Some("JPS".to_owned()),
                ..ModeTranslationConfig::default()
            },
            ..Config::default()
        };

        config.normalize_after_load();

        assert_eq!(config.mode_translations.random.as_deref(), Some("jps"));
    }

    #[test]
    fn normalize_after_load_should_clear_missing_mode_translation() {
        let mut config = Config {
            installed_translations: vec![TranslationConfig {
                slug: "jps".to_owned(),
                version_title: "JPS".to_owned(),
                ..TranslationConfig::default()
            }],
            mode_translations: ModeTranslationConfig {
                weekly: Some("missing".to_owned()),
                ..ModeTranslationConfig::default()
            },
            ..Config::default()
        };

        config.normalize_after_load();

        assert_eq!(config.mode_translations.weekly, None);
    }

    #[test]
    fn set_mode_translation_from_value_should_accept_installed_title() {
        let mut config = Config {
            installed_translations: vec![TranslationConfig {
                slug: "jps".to_owned(),
                version_title: "JPS".to_owned(),
                ..TranslationConfig::default()
            }],
            ..Config::default()
        };

        let slug = config
            .set_mode_translation_from_value(DisplayMode::Sequential, "JPS")
            .expect("installed title should resolve");

        assert_eq!(slug, "jps");
        assert_eq!(config.mode_translations.sequential.as_deref(), Some("jps"));
    }

    #[test]
    fn clear_mode_translation_slug_should_clear_matching_modes() {
        let mut config = Config {
            mode_translations: ModeTranslationConfig {
                random: Some("jps".to_owned()),
                sequential: Some("other".to_owned()),
                weekly: Some("jps".to_owned()),
            },
            ..Config::default()
        };

        config.clear_mode_translation_slug("jps");

        assert_eq!(config.mode_translations.random, None);
        assert_eq!(
            config.mode_translations.sequential.as_deref(),
            Some("other")
        );
        assert_eq!(config.mode_translations.weekly, None);
    }

    #[test]
    fn resolved_translation_slug_for_mode_should_fallback_to_active_translation() {
        let config = Config {
            active_translation: "active".to_owned(),
            installed_translations: vec![TranslationConfig {
                slug: "active".to_owned(),
                version_title: "Active".to_owned(),
                ..TranslationConfig::default()
            }],
            ..Config::default()
        };

        assert_eq!(
            config.resolved_translation_slug_for_mode(DisplayMode::Weekly),
            Some("active")
        );
    }

    #[test]
    fn apply_show_overrides_should_replace_style_and_mode() {
        let mut config = Config::default();

        config.apply_show_overrides(Some(DisplayStyle::Minimal), Some(DisplayMode::Weekly));

        assert_eq!(config.style, DisplayStyle::Minimal);
        assert_eq!(config.display_mode, DisplayMode::Weekly);
    }

    #[test]
    fn write_default_config_should_not_overwrite_existing_file() {
        let temp_dir = tempfile::tempdir().expect("temp directory should be created");
        let config_path = temp_dir.path().join("config.toml");

        let first_write = write_default_config(&config_path).expect("config should be written");
        let second_write = write_default_config(&config_path).expect("config should be kept");

        assert_eq!((first_write, second_write), (true, false));
    }
}
