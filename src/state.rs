use std::{fs, path::PathBuf};

use serde::{Deserialize, Serialize};

use crate::{errors::DavarError, texts};

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppState {
    pub sequential_index: usize,
    pub weekly_ref: Option<String>,
    pub weekly_index: usize,
    pub reader_reference: Option<String>,
}

impl AppState {
    pub fn load_or_default() -> Result<Self, DavarError> {
        let path = state_path()?;

        if !path.exists() {
            return Ok(Self::default());
        }

        let contents = fs::read_to_string(&path).map_err(|source| DavarError::ReadState {
            path: path.clone(),
            source,
        })?;

        serde_json::from_str(&contents).map_err(|source| DavarError::ParseState { path, source })
    }

    pub fn save(&self) -> Result<(), DavarError> {
        let path = state_path()?;
        let Some(parent) = path.parent() else {
            return Err(DavarError::DataDirectoryUnavailable);
        };

        fs::create_dir_all(parent).map_err(|source| DavarError::CreateTextDir {
            path: parent.to_path_buf(),
            source,
        })?;
        let contents =
            serde_json::to_string_pretty(self).map_err(|source| DavarError::SerializeState {
                path: path.clone(),
                source,
            })?;

        fs::write(&path, contents).map_err(|source| DavarError::WriteState { path, source })
    }
}

pub fn state_path() -> Result<PathBuf, DavarError> {
    Ok(texts::text_data_dir()?.join("state.json"))
}

#[cfg(test)]
mod tests {
    use super::AppState;

    #[test]
    fn app_state_should_serialize_weekly_progress() {
        let state = AppState {
            sequential_index: 12,
            weekly_ref: Some("Numbers 4:21-7:89".to_owned()),
            weekly_index: 3,
            reader_reference: Some("Joshua 1:9".to_owned()),
        };

        let json = serde_json::to_string(&state).expect("state should serialize");

        assert!(json.contains("weekly_ref"));
        assert!(json.contains("reader_reference"));
    }

    #[test]
    fn app_state_should_deserialize_without_reader_reference() {
        let state: AppState =
            serde_json::from_str(r#"{"sequential_index":12,"weekly_ref":null,"weekly_index":3}"#)
                .expect("old state should deserialize");

        assert_eq!(state.reader_reference, None);
    }
}
