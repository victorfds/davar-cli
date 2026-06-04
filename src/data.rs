use std::collections::HashMap;

use rand::Rng;

use crate::{
    config::Config,
    errors::DavarError,
    texts::{self, NormalizedText},
    verse::{parse_book, Reference, TextDirection},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerseTranslation {
    pub slug: String,
    pub version_title: String,
    pub text: String,
    pub direction: TextDirection,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerseRecord {
    pub reference: Reference,
    pub book_hebrew: String,
    pub book_transliterated: String,
    pub hebrew: String,
    pub hebrew_direction: TextDirection,
    pub translations: Vec<VerseTranslation>,
}

impl VerseRecord {
    pub fn reference_label(&self) -> String {
        format!("{} / {}", self.book_transliterated, self.reference)
    }

    pub fn exact_translation_for(&self, slug: &str) -> Option<&VerseTranslation> {
        self.translations
            .iter()
            .find(|translation| translation.slug == slug)
    }

    pub fn has_translation(&self, slug: &str) -> bool {
        self.exact_translation_for(slug).is_some()
    }

    pub fn translation_for(&self, active_slug: &str) -> Option<&VerseTranslation> {
        self.exact_translation_for(active_slug)
            .or_else(|| self.translations.first())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerseStore {
    verses: Vec<VerseRecord>,
    by_reference: HashMap<Reference, usize>,
}

impl VerseStore {
    pub fn load(config: &Config) -> Result<Self, DavarError> {
        if !texts::has_installed_texts()? {
            return Err(DavarError::MissingInstalledTexts);
        }

        texts::remove_legacy_search_index()?;
        let hebrew = texts::load_installed_hebrew()?.ok_or(DavarError::MissingInstalledTexts)?;
        let translations = texts::load_installed_translations(config)?;

        Self::from_normalized_texts(&hebrew, &translations, config)
    }

    pub fn from_normalized_texts(
        hebrew: &NormalizedText,
        translations: &[NormalizedText],
        _config: &Config,
    ) -> Result<Self, DavarError> {
        let translation_maps = translations
            .iter()
            .map(build_translation_map)
            .collect::<Result<Vec<_>, _>>()?;
        let mut verses = Vec::new();

        for book in &hebrew.books {
            let parsed_book = parse_book(&book.name)?;
            for chapter in &book.chapters {
                for verse in &chapter.verses {
                    let reference = Reference::new(parsed_book.name, chapter.number, verse.number);
                    let translations = translation_maps
                        .iter()
                        .filter_map(|translation_map| {
                            translation_map
                                .verses
                                .get(&reference)
                                .map(|text| VerseTranslation {
                                    slug: translation_map.slug.clone(),
                                    version_title: translation_map.version_title.clone(),
                                    text: text.clone(),
                                    direction: translation_map.direction,
                                })
                        })
                        .collect();
                    verses.push(VerseRecord {
                        reference,
                        book_hebrew: book.hebrew_name.clone(),
                        book_transliterated: parsed_book.transliterated_name.to_owned(),
                        hebrew: texts::normalize_hebrew_source_text(&verse.text),
                        hebrew_direction: hebrew.direction,
                        translations,
                    });
                }
            }
        }

        if verses.is_empty() {
            return Err(DavarError::EmptyDataset);
        }

        let by_reference = verses
            .iter()
            .enumerate()
            .map(|(index, verse)| (verse.reference.clone(), index))
            .collect();

        Ok(Self {
            verses,
            by_reference,
        })
    }

    pub fn len(&self) -> usize {
        self.verses.len()
    }

    pub fn is_empty(&self) -> bool {
        self.verses.is_empty()
    }

    pub fn all(&self) -> &[VerseRecord] {
        &self.verses
    }

    pub fn verse_at(&self, index: usize) -> Option<&VerseRecord> {
        self.verses.get(index)
    }

    pub fn index_for_reference(&self, reference: &Reference) -> Result<usize, DavarError> {
        self.by_reference
            .get(reference)
            .copied()
            .ok_or_else(|| DavarError::VerseNotFound(reference.clone()))
    }

    pub fn verse_for_reference(&self, reference: &Reference) -> Result<&VerseRecord, DavarError> {
        let index = self.index_for_reference(reference)?;

        Ok(&self.verses[index])
    }

    pub fn random_index(&self) -> Result<usize, DavarError> {
        if self.verses.is_empty() {
            return Err(DavarError::EmptyDataset);
        }

        Ok(rand::thread_rng().gen_range(0..self.verses.len()))
    }
}

struct TranslationMap {
    slug: String,
    version_title: String,
    direction: TextDirection,
    verses: HashMap<Reference, String>,
}

fn build_translation_map(translation: &NormalizedText) -> Result<TranslationMap, DavarError> {
    let mut translations = HashMap::new();

    for book in &translation.books {
        let parsed_book = parse_book(&book.name)?;
        for chapter in &book.chapters {
            for verse in &chapter.verses {
                let text = texts::normalize_source_text(&verse.text);
                if text.is_empty() {
                    continue;
                }

                translations.insert(
                    Reference::new(parsed_book.name, chapter.number, verse.number),
                    text,
                );
            }
        }
    }

    Ok(TranslationMap {
        slug: texts::normalized_text_slug(translation),
        version_title: translation.version_title.clone(),
        direction: translation.direction,
        verses: translations,
    })
}

#[cfg(test)]
mod tests {
    use super::VerseStore;
    use crate::{
        config::Config,
        texts::{NormalizedBook, NormalizedChapter, NormalizedText, NormalizedVerse},
        verse::{Reference, TextDirection, TextScope},
    };

    #[test]
    fn from_normalized_texts_should_merge_hebrew_and_translation() {
        let store = VerseStore::from_normalized_texts(
            &sample_text("he", TextDirection::Rtl, "בְּרֵאשִׁית"),
            &[sample_text("en", TextDirection::Ltr, "In the beginning")],
            &Config::default(),
        )
        .expect("store should load");

        let verse = store
            .verse_for_reference(&Reference::new("Genesis", 1, 1))
            .expect("verse should exist");

        assert_eq!(
            verse
                .translation_for("en-version")
                .map(|value| value.text.as_str()),
            Some("In the beginning")
        );
    }

    #[test]
    fn from_normalized_texts_should_allow_translation_gaps() {
        let store = VerseStore::from_normalized_texts(
            &sample_text("he", TextDirection::Rtl, "בְּרֵאשִׁית"),
            &[sample_text("en", TextDirection::Ltr, "")],
            &Config::default(),
        )
        .expect("store should load");

        let verse = store
            .verse_for_reference(&Reference::new("Genesis", 1, 1))
            .expect("verse should exist");

        assert_eq!(verse.translation_for("en-version"), None);
    }

    #[test]
    fn from_normalized_texts_should_merge_multiple_translations() {
        let store = VerseStore::from_normalized_texts(
            &sample_text("he", TextDirection::Rtl, "בְּרֵאשִׁית"),
            &[
                sample_text("en", TextDirection::Ltr, "In the beginning"),
                sample_text("pt", TextDirection::Ltr, "No princípio"),
            ],
            &Config::default(),
        )
        .expect("store should load");

        let verse = store
            .verse_for_reference(&Reference::new("Genesis", 1, 1))
            .expect("verse should exist");

        assert_eq!(verse.translations.len(), 2);
    }

    #[test]
    fn exact_translation_for_should_not_fallback_to_other_translation() {
        let store = VerseStore::from_normalized_texts(
            &sample_text("he", TextDirection::Rtl, "בְּרֵאשִׁית"),
            &[sample_text("en", TextDirection::Ltr, "In the beginning")],
            &Config::default(),
        )
        .expect("store should load");
        let verse = store
            .verse_for_reference(&Reference::new("Genesis", 1, 1))
            .expect("verse should exist");

        assert_eq!(verse.exact_translation_for("missing-version"), None);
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
