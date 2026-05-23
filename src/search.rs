use std::{
    collections::BTreeSet,
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};

use crate::{data::VerseStore, errors::DavarError};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchHit {
    pub index: usize,
    pub reference: String,
    pub excerpt: String,
}

#[derive(Debug)]
pub struct TempSearchIndex {
    path: PathBuf,
    active_translation: String,
}

impl TempSearchIndex {
    pub fn build(store: &VerseStore, active_translation: &str) -> Result<Self, DavarError> {
        let path = temporary_index_path();
        let mut file = fs::File::create(&path).map_err(|source| DavarError::WriteTextData {
            path: path.clone(),
            source,
        })?;

        for (index, verse) in store.all().iter().enumerate() {
            let hebrew = sanitize_tsv_field(&verse.hebrew);
            let translation = active_translation_text(verse, active_translation)
                .map(sanitize_tsv_field)
                .unwrap_or_default();

            writeln!(
                file,
                "{index}\t{}\t{hebrew}\t{translation}",
                verse.reference
            )
            .map_err(|source| DavarError::WriteTextData {
                path: path.clone(),
                source,
            })?;
        }

        Ok(Self {
            path,
            active_translation: active_translation.to_owned(),
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn matches_translation(&self, active_translation: &str) -> bool {
        self.active_translation == active_translation
    }
}

impl Drop for TempSearchIndex {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

pub fn search(
    store: &VerseStore,
    query: &str,
    index: Option<&TempSearchIndex>,
    active_translation: &str,
) -> Vec<SearchHit> {
    let query = query.trim();
    if query.is_empty() {
        return Vec::new();
    }

    index
        .and_then(|index| search_with_ripgrep(query, index.path()))
        .unwrap_or_else(|| search_in_memory(store, query, active_translation))
}

fn search_with_ripgrep(query: &str, path: &Path) -> Option<Vec<SearchHit>> {
    if !path.exists() {
        return None;
    }

    let output = Command::new("rg")
        .arg("--ignore-case")
        .arg("--fixed-strings")
        .arg("--line-number")
        .arg("--")
        .arg(query)
        .arg(path)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .ok()?;

    if !output.status.success() {
        return Some(Vec::new());
    }

    let stdout = String::from_utf8(output.stdout).ok()?;
    Some(parse_ripgrep_output(&stdout))
}

fn parse_ripgrep_output(output: &str) -> Vec<SearchHit> {
    let mut seen = BTreeSet::new();
    let mut hits = Vec::new();

    for line in output.lines() {
        let Some((_line_number, record)) = line.split_once(':') else {
            continue;
        };
        let mut fields = record.split('\t');
        let Some(index) = fields.next().and_then(|value| value.parse::<usize>().ok()) else {
            continue;
        };
        if !seen.insert(index) {
            continue;
        }
        let reference = fields.next().unwrap_or("").to_owned();
        let hebrew = fields.next().unwrap_or("");
        let excerpt = fields
            .find(|translation| !translation.trim().is_empty())
            .map_or_else(
                || truncate(hebrew, 96),
                |translation| truncate(translation, 96),
            );
        hits.push(SearchHit {
            index,
            reference,
            excerpt,
        });
    }

    hits
}

fn search_in_memory(store: &VerseStore, query: &str, active_translation: &str) -> Vec<SearchHit> {
    let query = query.to_lowercase();
    store
        .all()
        .iter()
        .enumerate()
        .filter_map(|(index, verse)| {
            let mut haystack = format!("{} {}", verse.reference, verse.hebrew);
            if let Some(translation) = active_translation_text(verse, active_translation) {
                haystack.push(' ');
                haystack.push_str(translation);
            }

            haystack.to_lowercase().contains(&query).then(|| {
                let excerpt = active_translation_text(verse, active_translation).map_or_else(
                    || truncate(&verse.hebrew, 96),
                    |translation| truncate(translation, 96),
                );
                SearchHit {
                    index,
                    reference: verse.reference.to_string(),
                    excerpt,
                }
            })
        })
        .collect()
}

fn active_translation_text<'a>(
    verse: &'a crate::data::VerseRecord,
    active_translation: &str,
) -> Option<&'a str> {
    if active_translation.trim().is_empty() {
        return verse
            .translations
            .first()
            .map(|translation| translation.text.as_str());
    }

    verse
        .translations
        .iter()
        .find(|translation| translation.slug == active_translation)
        .map(|translation| translation.text.as_str())
}

fn truncate(value: &str, max_chars: usize) -> String {
    let mut output = value.chars().take(max_chars).collect::<String>();
    if value.chars().count() > max_chars {
        output.push('…');
    }
    output
}

fn sanitize_tsv_field(value: &str) -> String {
    value.replace(['\t', '\n', '\r'], " ")
}

fn temporary_index_path() -> PathBuf {
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());

    std::env::temp_dir().join(format!(
        "davar-cli-search-{}-{timestamp}.tsv",
        std::process::id()
    ))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::{parse_ripgrep_output, search, search_in_memory, TempSearchIndex};
    use crate::{
        config::Config,
        data::VerseStore,
        texts::{NormalizedBook, NormalizedChapter, NormalizedText, NormalizedVerse},
        verse::{TextDirection, TextScope},
    };

    #[test]
    fn parse_ripgrep_output_should_map_index_reference_and_excerpt() {
        let hits = parse_ripgrep_output("1:0\tGenesis 1:1\tבראשית\tIn the beginning\n");

        assert_eq!(hits[0].index, 0);
        assert_eq!(hits[0].reference, "Genesis 1:1");
        assert_eq!(hits[0].excerpt, "In the beginning");
    }

    #[test]
    fn search_in_memory_should_match_only_active_translation_text() {
        let store = VerseStore::from_normalized_texts(
            &sample_text("he", TextDirection::Rtl, "בראשית"),
            &[
                sample_text("en", TextDirection::Ltr, "In the beginning"),
                sample_text("pt", TextDirection::Ltr, "No princípio"),
            ],
            &Config::default(),
        )
        .expect("store should load");

        let inactive_hits = search_in_memory(&store, "beginning", "pt-version");
        let active_hits = search_in_memory(&store, "princípio", "pt-version");

        assert!(inactive_hits.is_empty());
        assert_eq!(active_hits[0].index, 0);
    }

    #[test]
    fn search_should_match_hebrew_text_with_temporary_index() {
        let store = VerseStore::from_normalized_texts(
            &sample_text("he", TextDirection::Rtl, "בראשית"),
            &[sample_text("en", TextDirection::Ltr, "In the beginning")],
            &Config::default(),
        )
        .expect("store should load");
        let index = TempSearchIndex::build(&store, "en-version").expect("index should build");

        let hits = search(&store, "בראשית", Some(&index), "en-version");

        assert_eq!(hits[0].reference, "Genesis 1:1");
    }

    #[test]
    fn temporary_search_index_should_include_only_active_translation() {
        let store = VerseStore::from_normalized_texts(
            &sample_text("he", TextDirection::Rtl, "בראשית"),
            &[
                sample_text("en", TextDirection::Ltr, "In the beginning"),
                sample_text("pt", TextDirection::Ltr, "No princípio"),
            ],
            &Config::default(),
        )
        .expect("store should load");
        let index = TempSearchIndex::build(&store, "pt-version").expect("index should build");
        let contents = fs::read_to_string(index.path()).expect("index should be readable");

        assert!(contents.contains("No princípio"));
        assert!(!contents.contains("In the beginning"));
    }

    #[test]
    fn temporary_search_index_should_be_removed_on_drop() {
        let store = VerseStore::from_normalized_texts(
            &sample_text("he", TextDirection::Rtl, "בראשית"),
            &[sample_text("en", TextDirection::Ltr, "In the beginning")],
            &Config::default(),
        )
        .expect("store should load");
        let path = {
            let index = TempSearchIndex::build(&store, "en-version").expect("index should build");
            let path = index.path().to_path_buf();
            assert!(path.exists());
            path
        };

        assert!(!path.exists());
    }

    fn sample_text(language: &str, direction: TextDirection, text: &str) -> NormalizedText {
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
                    verses: vec![NormalizedVerse {
                        number: 1,
                        text: text.to_owned(),
                    }],
                }],
            }],
        }
    }
}
