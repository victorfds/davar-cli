use std::{fmt, str::FromStr};

use serde::{Deserialize, Serialize};

use crate::errors::DavarError;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TextScope {
    #[default]
    Torah,
    Tanakh,
}

impl fmt::Display for TextScope {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Torah => "torah",
            Self::Tanakh => "tanakh",
        })
    }
}

impl FromStr for TextScope {
    type Err = DavarError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim().to_lowercase().as_str() {
            "torah" | "tora" | "torá" => Ok(Self::Torah),
            "tanakh" | "tanach" | "tanak" => Ok(Self::Tanakh),
            _ => Err(DavarError::InvalidCli(format!(
                "unsupported scope `{value}`; expected `torah` or `tanakh`"
            ))),
        }
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DisplayMode {
    #[default]
    Random,
    Sequential,
    Weekly,
}

impl DisplayMode {
    pub const ALL: [Self; 3] = [Self::Random, Self::Sequential, Self::Weekly];
}

impl fmt::Display for DisplayMode {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Random => "random",
            Self::Sequential => "sequential",
            Self::Weekly => "weekly",
        })
    }
}

impl FromStr for DisplayMode {
    type Err = DavarError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim().to_lowercase().as_str() {
            "random" => Ok(Self::Random),
            "sequential" | "sequence" | "seq" => Ok(Self::Sequential),
            "weekly" | "parasha" | "parashah" => Ok(Self::Weekly),
            _ => Err(DavarError::InvalidCli(format!(
                "unsupported mode `{value}`; expected `random`, `sequential`, or `weekly`"
            ))),
        }
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TextDirection {
    #[default]
    Ltr,
    Rtl,
}

impl fmt::Display for TextDirection {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Ltr => "ltr",
            Self::Rtl => "rtl",
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BookCategory {
    Torah,
    Prophets,
    Writings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BookMeta {
    pub name: &'static str,
    pub hebrew_name: &'static str,
    pub transliterated_name: &'static str,
    pub category: BookCategory,
    pub aliases: &'static [&'static str],
}

impl BookMeta {
    pub fn is_in_scope(self, scope: TextScope) -> bool {
        scope == TextScope::Tanakh || self.category == BookCategory::Torah
    }
}

pub const TANAKH_BOOKS: &[BookMeta] = &[
    BookMeta {
        name: "Genesis",
        hebrew_name: "בראשית",
        transliterated_name: "Bereshit",
        category: BookCategory::Torah,
        aliases: &[
            "gen",
            "gn",
            "gênesis",
            "genesis",
            "bereshit",
            "bereishit",
            "בראשית",
        ],
    },
    BookMeta {
        name: "Exodus",
        hebrew_name: "שמות",
        transliterated_name: "Shemot",
        category: BookCategory::Torah,
        aliases: &["ex", "exo", "êxodo", "exodo", "shemot", "shmot", "שמות"],
    },
    BookMeta {
        name: "Leviticus",
        hebrew_name: "ויקרא",
        transliterated_name: "Vayikra",
        category: BookCategory::Torah,
        aliases: &["lev", "levítico", "levitico", "vayikra", "ויקרא"],
    },
    BookMeta {
        name: "Numbers",
        hebrew_name: "במדבר",
        transliterated_name: "Bamidbar",
        category: BookCategory::Torah,
        aliases: &["num", "nm", "números", "numeros", "bamidbar", "במדבר"],
    },
    BookMeta {
        name: "Deuteronomy",
        hebrew_name: "דברים",
        transliterated_name: "Devarim",
        category: BookCategory::Torah,
        aliases: &[
            "deut",
            "dt",
            "deuteronômio",
            "deuteronomio",
            "devarim",
            "דברים",
        ],
    },
    BookMeta {
        name: "Joshua",
        hebrew_name: "יהושע",
        transliterated_name: "Yehoshua",
        category: BookCategory::Prophets,
        aliases: &["jos", "josué", "josue", "yehoshua", "יהושע"],
    },
    BookMeta {
        name: "Judges",
        hebrew_name: "שופטים",
        transliterated_name: "Shoftim",
        category: BookCategory::Prophets,
        aliases: &["judg", "juízes", "juizes", "shoftim", "שופטים"],
    },
    BookMeta {
        name: "I Samuel",
        hebrew_name: "שמואל א",
        transliterated_name: "Shmuel I",
        category: BookCategory::Prophets,
        aliases: &["1 samuel", "first samuel", "i sam", "1 sam", "שמואל א"],
    },
    BookMeta {
        name: "II Samuel",
        hebrew_name: "שמואל ב",
        transliterated_name: "Shmuel II",
        category: BookCategory::Prophets,
        aliases: &["2 samuel", "second samuel", "ii sam", "2 sam", "שמואל ב"],
    },
    BookMeta {
        name: "I Kings",
        hebrew_name: "מלכים א",
        transliterated_name: "Melakhim I",
        category: BookCategory::Prophets,
        aliases: &["1 kings", "first kings", "i kings", "1 reis", "מלכים א"],
    },
    BookMeta {
        name: "II Kings",
        hebrew_name: "מלכים ב",
        transliterated_name: "Melakhim II",
        category: BookCategory::Prophets,
        aliases: &["2 kings", "second kings", "ii kings", "2 reis", "מלכים ב"],
    },
    BookMeta {
        name: "Isaiah",
        hebrew_name: "ישעיהו",
        transliterated_name: "Yeshayahu",
        category: BookCategory::Prophets,
        aliases: &["isa", "isaías", "isaias", "yeshayahu", "ישעיהו"],
    },
    BookMeta {
        name: "Jeremiah",
        hebrew_name: "ירמיהו",
        transliterated_name: "Yirmiyahu",
        category: BookCategory::Prophets,
        aliases: &["jer", "jeremias", "yirmiyahu", "ירמיהו"],
    },
    BookMeta {
        name: "Ezekiel",
        hebrew_name: "יחזקאל",
        transliterated_name: "Yechezkel",
        category: BookCategory::Prophets,
        aliases: &["ezek", "ezequiel", "yechezkel", "יחזקאל"],
    },
    BookMeta {
        name: "Hosea",
        hebrew_name: "הושע",
        transliterated_name: "Hoshea",
        category: BookCategory::Prophets,
        aliases: &["hos", "oséias", "oseias", "hoshea", "הושע"],
    },
    BookMeta {
        name: "Joel",
        hebrew_name: "יואל",
        transliterated_name: "Yoel",
        category: BookCategory::Prophets,
        aliases: &["joel", "yoel", "יואל"],
    },
    BookMeta {
        name: "Amos",
        hebrew_name: "עמוס",
        transliterated_name: "Amos",
        category: BookCategory::Prophets,
        aliases: &["amós", "amos", "עמוס"],
    },
    BookMeta {
        name: "Obadiah",
        hebrew_name: "עובדיה",
        transliterated_name: "Ovadiah",
        category: BookCategory::Prophets,
        aliases: &["obad", "obadias", "ovadiah", "עובדיה"],
    },
    BookMeta {
        name: "Jonah",
        hebrew_name: "יונה",
        transliterated_name: "Yonah",
        category: BookCategory::Prophets,
        aliases: &["jon", "jonas", "yonah", "יונה"],
    },
    BookMeta {
        name: "Micah",
        hebrew_name: "מיכה",
        transliterated_name: "Mikhah",
        category: BookCategory::Prophets,
        aliases: &["mic", "miquéias", "miqueias", "mikhah", "מיכה"],
    },
    BookMeta {
        name: "Nahum",
        hebrew_name: "נחום",
        transliterated_name: "Nachum",
        category: BookCategory::Prophets,
        aliases: &["naum", "nachum", "נחום"],
    },
    BookMeta {
        name: "Habakkuk",
        hebrew_name: "חבקוק",
        transliterated_name: "Chavakuk",
        category: BookCategory::Prophets,
        aliases: &["hab", "habacuque", "chavakuk", "חבקוק"],
    },
    BookMeta {
        name: "Zephaniah",
        hebrew_name: "צפניה",
        transliterated_name: "Tzefanyah",
        category: BookCategory::Prophets,
        aliases: &["zeph", "sofonias", "tzefanyah", "צפניה"],
    },
    BookMeta {
        name: "Haggai",
        hebrew_name: "חגי",
        transliterated_name: "Chaggai",
        category: BookCategory::Prophets,
        aliases: &["hag", "ageu", "chaggai", "חגי"],
    },
    BookMeta {
        name: "Zechariah",
        hebrew_name: "זכריה",
        transliterated_name: "Zekharyah",
        category: BookCategory::Prophets,
        aliases: &["zech", "zacarias", "zekharyah", "זכריה"],
    },
    BookMeta {
        name: "Malachi",
        hebrew_name: "מלאכי",
        transliterated_name: "Malakhi",
        category: BookCategory::Prophets,
        aliases: &["mal", "malaquias", "malakhi", "מלאכי"],
    },
    BookMeta {
        name: "Psalms",
        hebrew_name: "תהילים",
        transliterated_name: "Tehillim",
        category: BookCategory::Writings,
        aliases: &["ps", "salmos", "tehillim", "תהילים"],
    },
    BookMeta {
        name: "Proverbs",
        hebrew_name: "משלי",
        transliterated_name: "Mishlei",
        category: BookCategory::Writings,
        aliases: &["prov", "provérbios", "proverbios", "mishlei", "משלי"],
    },
    BookMeta {
        name: "Job",
        hebrew_name: "איוב",
        transliterated_name: "Iyov",
        category: BookCategory::Writings,
        aliases: &["jó", "jo", "iyov", "איוב"],
    },
    BookMeta {
        name: "Song of Songs",
        hebrew_name: "שיר השירים",
        transliterated_name: "Shir HaShirim",
        category: BookCategory::Writings,
        aliases: &[
            "song",
            "song of solomon",
            "cânticos",
            "canticos",
            "shir hashirim",
            "שיר השירים",
        ],
    },
    BookMeta {
        name: "Ruth",
        hebrew_name: "רות",
        transliterated_name: "Rut",
        category: BookCategory::Writings,
        aliases: &["rute", "rut", "רות"],
    },
    BookMeta {
        name: "Lamentations",
        hebrew_name: "איכה",
        transliterated_name: "Eikhah",
        category: BookCategory::Writings,
        aliases: &["lam", "lamentações", "lamentacoes", "eikhah", "איכה"],
    },
    BookMeta {
        name: "Ecclesiastes",
        hebrew_name: "קהלת",
        transliterated_name: "Kohelet",
        category: BookCategory::Writings,
        aliases: &["eccl", "eclesiastes", "kohelet", "קהלת"],
    },
    BookMeta {
        name: "Esther",
        hebrew_name: "אסתר",
        transliterated_name: "Esther",
        category: BookCategory::Writings,
        aliases: &["ester", "אסתר"],
    },
    BookMeta {
        name: "Daniel",
        hebrew_name: "דניאל",
        transliterated_name: "Daniel",
        category: BookCategory::Writings,
        aliases: &["dan", "דניאל"],
    },
    BookMeta {
        name: "Ezra",
        hebrew_name: "עזרא",
        transliterated_name: "Ezra",
        category: BookCategory::Writings,
        aliases: &["esdras", "עזרא"],
    },
    BookMeta {
        name: "Nehemiah",
        hebrew_name: "נחמיה",
        transliterated_name: "Nechemiah",
        category: BookCategory::Writings,
        aliases: &["neh", "neemias", "nechemiah", "נחמיה"],
    },
    BookMeta {
        name: "I Chronicles",
        hebrew_name: "דברי הימים א",
        transliterated_name: "Divrei HaYamim I",
        category: BookCategory::Writings,
        aliases: &[
            "1 chronicles",
            "first chronicles",
            "i chronicles",
            "1 crônicas",
            "1 cronicas",
            "דברי הימים א",
        ],
    },
    BookMeta {
        name: "II Chronicles",
        hebrew_name: "דברי הימים ב",
        transliterated_name: "Divrei HaYamim II",
        category: BookCategory::Writings,
        aliases: &[
            "2 chronicles",
            "second chronicles",
            "ii chronicles",
            "2 crônicas",
            "2 cronicas",
            "דברי הימים ב",
        ],
    },
];

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Reference {
    pub book: String,
    pub chapter: u32,
    pub verse: u32,
}

impl Reference {
    pub fn new(book: impl Into<String>, chapter: u32, verse: u32) -> Self {
        Self {
            book: book.into(),
            chapter,
            verse,
        }
    }

    pub fn from_parts(book: &str, chapter: u32, verse: u32) -> Result<Self, DavarError> {
        if chapter == 0 || verse == 0 {
            return Err(DavarError::InvalidReference {
                value: format!("{book} {chapter}:{verse}"),
            });
        }

        Ok(Self::new(parse_book(book)?.name, chapter, verse))
    }
}

impl fmt::Display for Reference {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{} {}:{}", self.book, self.chapter, self.verse)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReferenceRange {
    pub start: Reference,
    pub end: Reference,
}

impl ReferenceRange {
    pub fn contains(&self, reference: &Reference) -> bool {
        if reference.book != self.start.book && reference.book != self.end.book {
            return false;
        }

        let Some(start_order) = book_order(&self.start.book) else {
            return false;
        };
        let Some(end_order) = book_order(&self.end.book) else {
            return false;
        };
        let Some(reference_order) = book_order(&reference.book) else {
            return false;
        };

        let value = (reference_order, reference.chapter, reference.verse);
        let start = (start_order, self.start.chapter, self.start.verse);
        let end = (end_order, self.end.chapter, self.end.verse);

        value >= start && value <= end
    }
}

pub fn books_for_scope(scope: TextScope) -> impl Iterator<Item = &'static BookMeta> {
    TANAKH_BOOKS
        .iter()
        .filter(move |book| book.is_in_scope(scope))
}

pub fn parse_book(input: &str) -> Result<&'static BookMeta, DavarError> {
    let normalized = normalize_book_key(input);
    TANAKH_BOOKS
        .iter()
        .find(|book| {
            normalize_book_key(book.name) == normalized
                || book
                    .aliases
                    .iter()
                    .any(|alias| normalize_book_key(alias) == normalized)
        })
        .ok_or_else(|| DavarError::UnsupportedBook(input.to_owned()))
}

pub fn book_order(book_name: &str) -> Option<usize> {
    let canonical = parse_book(book_name).ok()?.name;
    TANAKH_BOOKS.iter().position(|book| book.name == canonical)
}

pub fn parse_reference_args(args: &[String]) -> Result<Option<Reference>, DavarError> {
    match args {
        [] => Ok(None),
        [single] => parse_single_reference(single).map(Some),
        [book, chapter_verse] => parse_book_and_chapter_verse(book, chapter_verse).map(Some),
        _ => Err(DavarError::InvalidReference {
            value: args.join(" "),
        }),
    }
}

pub fn parse_reference_range(value: &str) -> Result<ReferenceRange, DavarError> {
    let Some((start, end)) = value.split_once('-') else {
        let reference = parse_single_reference(value)?;
        return Ok(ReferenceRange {
            start: reference.clone(),
            end: reference,
        });
    };

    let start = parse_single_reference(start.trim())?;
    let end = parse_range_end(&start, end.trim())?;

    Ok(ReferenceRange { start, end })
}

fn parse_single_reference(value: &str) -> Result<Reference, DavarError> {
    let Some((book, chapter_verse)) = value.trim().rsplit_once(' ') else {
        return Err(DavarError::InvalidReference {
            value: value.to_owned(),
        });
    };

    parse_book_and_chapter_verse(book, chapter_verse)
}

fn parse_book_and_chapter_verse(book: &str, chapter_verse: &str) -> Result<Reference, DavarError> {
    let Some((chapter, verse)) = chapter_verse.split_once(':') else {
        return Err(DavarError::InvalidReference {
            value: format!("{book} {chapter_verse}"),
        });
    };

    let chapter = parse_positive_number(chapter, book, chapter_verse)?;
    let verse = parse_positive_number(verse, book, chapter_verse)?;

    Reference::from_parts(book, chapter, verse)
}

fn parse_range_end(start: &Reference, value: &str) -> Result<Reference, DavarError> {
    if value.contains(' ') {
        return parse_single_reference(value);
    }

    if let Some((chapter, verse)) = value.split_once(':') {
        return Reference::from_parts(
            &start.book,
            parse_positive_number(chapter, &start.book, value)?,
            parse_positive_number(verse, &start.book, value)?,
        );
    }

    Reference::from_parts(
        &start.book,
        start.chapter,
        parse_positive_number(value, &start.book, value)?,
    )
}

fn parse_positive_number(value: &str, book: &str, original: &str) -> Result<u32, DavarError> {
    let parsed = value
        .parse::<u32>()
        .map_err(|_| DavarError::InvalidReference {
            value: format!("{book} {original}"),
        })?;

    if parsed == 0 {
        return Err(DavarError::InvalidReference {
            value: format!("{book} {original}"),
        });
    }

    Ok(parsed)
}

fn normalize_book_key(value: &str) -> String {
    value
        .trim()
        .replace('_', " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::{
        books_for_scope, parse_reference_args, parse_reference_range, Reference, TextScope,
    };

    #[test]
    fn parse_reference_args_should_return_none_when_empty() {
        let args = Vec::new();

        let reference = parse_reference_args(&args).expect("empty args should be valid");

        assert_eq!(reference, None);
    }

    #[test]
    fn parse_reference_args_should_parse_two_tokens() {
        let args = vec!["devarim".to_owned(), "6:4".to_owned()];

        let reference = parse_reference_args(&args).expect("reference should parse");

        assert_eq!(
            reference,
            Some(Reference::new("Deuteronomy".to_owned(), 6, 4))
        );
    }

    #[test]
    fn parse_reference_args_should_parse_quoted_reference_with_spaces() {
        let args = vec!["Song of Songs 1:1".to_owned()];

        let reference = parse_reference_args(&args).expect("reference should parse");

        assert_eq!(
            reference,
            Some(Reference::new("Song of Songs".to_owned(), 1, 1))
        );
    }

    #[test]
    fn parse_reference_range_should_parse_weekly_range() {
        let range = parse_reference_range("Numbers 4:21-7:89").expect("range should parse");

        assert!(range.contains(&Reference::new("Numbers", 5, 1)));
        assert!(!range.contains(&Reference::new("Numbers", 8, 1)));
    }

    #[test]
    fn books_for_scope_should_limit_torah_to_five_books() {
        let books = books_for_scope(TextScope::Torah).count();

        assert_eq!(books, 5);
    }

    #[test]
    fn books_for_scope_should_include_full_tanakh_catalog() {
        let books = books_for_scope(TextScope::Tanakh).count();

        assert_eq!(books, 39);
    }
}
