use std::{io, path::PathBuf};

use thiserror::Error;

use crate::verse::Reference;

#[derive(Debug, Error)]
pub enum DavarError {
    #[error("could not locate the user config directory")]
    ConfigDirectoryUnavailable,

    #[error("failed to create config directory `{path}`")]
    CreateConfigDir { path: PathBuf, source: io::Error },

    #[error("failed to read config `{path}`")]
    ReadConfig { path: PathBuf, source: io::Error },

    #[error("failed to parse config `{path}`")]
    ParseConfig {
        path: PathBuf,
        source: toml::de::Error,
    },

    #[error("failed to serialize config")]
    SerializeConfig(#[source] toml::ser::Error),

    #[error("failed to write config `{path}`")]
    WriteConfig { path: PathBuf, source: io::Error },

    #[error("could not locate the user data directory")]
    DataDirectoryUnavailable,

    #[error("failed to create text directory `{path}`")]
    CreateTextDir { path: PathBuf, source: io::Error },

    #[error("failed to read text data `{path}`")]
    ReadTextData { path: PathBuf, source: io::Error },

    #[error("failed to parse text data `{path}`")]
    ParseTextData {
        path: PathBuf,
        source: serde_json::Error,
    },

    #[error("failed to serialize text data `{path}`")]
    SerializeTextData {
        path: PathBuf,
        source: serde_json::Error,
    },

    #[error("failed to write text data `{path}`")]
    WriteTextData { path: PathBuf, source: io::Error },

    #[error("failed to replace text data `{path}`")]
    ReplaceTextData { path: PathBuf, source: io::Error },

    #[error("installed text data is empty")]
    EmptyDataset,

    #[error("unsupported book `{0}`")]
    UnsupportedBook(String),

    #[error("invalid reference `{value}`; expected format like `genesis 1:1`")]
    InvalidReference { value: String },

    #[error("verse not found: {0}")]
    VerseNotFound(Reference),

    #[error("refusing non-HTTPS download URL `{0}`")]
    NonHttpsDownloadUrl(String),

    #[error("download failed for `{url}`: {message}")]
    DownloadFailed { url: String, message: String },

    #[error("downloaded text data for `{package}` is invalid: {message}")]
    InvalidDownloadedText { package: String, message: String },

    #[error("no installed Sefaria texts were found; run `davar-cli setup --scope torah` first")]
    MissingInstalledTexts,

    #[error("failed to read app state `{path}`")]
    ReadState { path: PathBuf, source: io::Error },

    #[error("failed to parse app state `{path}`")]
    ParseState {
        path: PathBuf,
        source: serde_json::Error,
    },

    #[error("failed to write app state `{path}`")]
    WriteState { path: PathBuf, source: io::Error },

    #[error("failed to serialize app state `{path}`")]
    SerializeState {
        path: PathBuf,
        source: serde_json::Error,
    },

    #[error("CLI error: {0}")]
    InvalidCli(String),

    #[error("terminal UI error: {0}")]
    Terminal(String),
}
