use std::{fmt, str::FromStr};

use serde::{Deserialize, Serialize};

use crate::errors::DavarError;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ContentMode {
    Source,
    Translation,
    #[default]
    SourceWithTranslation,
}

impl ContentMode {
    pub fn show_hebrew(self) -> bool {
        matches!(self, Self::Source | Self::SourceWithTranslation)
    }

    pub fn show_translation(self) -> bool {
        matches!(self, Self::Translation | Self::SourceWithTranslation)
    }

    pub fn next(self) -> Self {
        match self {
            Self::Source => Self::Translation,
            Self::Translation => Self::SourceWithTranslation,
            Self::SourceWithTranslation => Self::Source,
        }
    }
}

impl fmt::Display for ContentMode {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Source => "source",
            Self::Translation => "translation",
            Self::SourceWithTranslation => "source-with-translation",
        })
    }
}

impl FromStr for ContentMode {
    type Err = DavarError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim().to_lowercase().as_str() {
            "source" | "hebrew" => Ok(Self::Source),
            "translation" => Ok(Self::Translation),
            "source-with-translation" | "source_translation" | "both" => {
                Ok(Self::SourceWithTranslation)
            }
            _ => Err(DavarError::InvalidCli(format!(
                "unsupported content mode `{value}`"
            ))),
        }
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum HebrewMarks {
    Consonants,
    #[default]
    Vowels,
    Cantillation,
}

impl HebrewMarks {
    pub fn next(self) -> Self {
        match self {
            Self::Consonants => Self::Vowels,
            Self::Vowels => Self::Cantillation,
            Self::Cantillation => Self::Consonants,
        }
    }
}

impl fmt::Display for HebrewMarks {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Consonants => "consonants",
            Self::Vowels => "vowels",
            Self::Cantillation => "cantillation",
        })
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ReaderLayout {
    #[default]
    Stacked,
    CompactColumns,
    SeparatedColumns,
}

impl ReaderLayout {
    pub fn next(self) -> Self {
        match self {
            Self::Stacked => Self::CompactColumns,
            Self::CompactColumns => Self::SeparatedColumns,
            Self::SeparatedColumns => Self::Stacked,
        }
    }
}

impl fmt::Display for ReaderLayout {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Stacked => "stacked",
            Self::CompactColumns => "compact-columns",
            Self::SeparatedColumns => "separated-columns",
        })
    }
}
