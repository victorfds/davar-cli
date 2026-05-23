use reqwest::{blocking::Client, Url};
use serde::Deserialize;

use crate::{
    config::Config,
    errors::DavarError,
    verse::{parse_reference_range, ReferenceRange},
};

const SEFARIA_CALENDAR_URL: &str = "https://www.sefaria.org/api/calendars";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WeeklyReading {
    pub label: String,
    pub reference: String,
    pub range: ReferenceRange,
}

#[derive(Debug, Deserialize)]
struct CalendarResponse {
    #[serde(rename = "calendar_items")]
    calendar_items: Vec<CalendarItem>,
}

#[derive(Debug, Deserialize)]
struct CalendarItem {
    title: CalendarTitle,
    #[serde(rename = "displayValue")]
    display_value: CalendarTitle,
    #[serde(rename = "ref")]
    reference: Option<String>,
}

#[derive(Debug, Deserialize)]
struct CalendarTitle {
    en: String,
}

pub fn fetch_weekly_reading(config: &Config) -> Result<WeeklyReading, DavarError> {
    let client = Client::builder()
        .user_agent("davar-cli/0.1")
        .build()
        .map_err(|source| DavarError::DownloadFailed {
            url: "reqwest client".to_owned(),
            message: source.to_string(),
        })?;
    let mut url =
        Url::parse(SEFARIA_CALENDAR_URL).map_err(|source| DavarError::DownloadFailed {
            url: SEFARIA_CALENDAR_URL.to_owned(),
            message: source.to_string(),
        })?;
    url.query_pairs_mut()
        .append_pair("diaspora", config.weekly_calendar.diaspora_param());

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

    let calendar =
        response
            .json::<CalendarResponse>()
            .map_err(|source| DavarError::DownloadFailed {
                url: url.to_string(),
                message: source.to_string(),
            })?;

    let Some(item) = calendar
        .calendar_items
        .into_iter()
        .find(|item| item.title.en == "Parashat Hashavua")
    else {
        return Err(DavarError::DownloadFailed {
            url: url.to_string(),
            message: "calendar did not include Parashat Hashavua".to_owned(),
        });
    };

    let Some(reference) = item.reference else {
        return Err(DavarError::DownloadFailed {
            url: url.to_string(),
            message: "weekly reading did not include a reference".to_owned(),
        });
    };
    let range = parse_reference_range(&reference)?;

    Ok(WeeklyReading {
        label: item.display_value.en,
        reference,
        range,
    })
}
