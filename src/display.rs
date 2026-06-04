use owo_colors::OwoColorize;
use terminal_size::{terminal_size, Width};
use unicode_bidi::BidiInfo;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::{
    app::ReaderLayout,
    components::logo::render_cli_logo,
    config::{Config, DisplayStyle},
    data::VerseRecord,
    texts,
    verse::TextDirection,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RenderOptions {
    pub color_enabled: bool,
    pub terminal_width: usize,
}

pub fn current_terminal_width() -> usize {
    terminal_size().map_or(80, |(Width(width), _)| usize::from(width))
}

pub fn render_verse(verse: &VerseRecord, config: &Config, options: RenderOptions) -> String {
    let body = match config.style {
        DisplayStyle::Simple => render_simple(verse, config, options),
        DisplayStyle::Boxed => render_boxed(verse, config, options),
        DisplayStyle::Minimal => render_minimal(verse, config, options),
        DisplayStyle::Colorful => render_colorful(verse, config, options),
    };

    format!(
        "{}{}",
        render_cli_logo(options.terminal_width, options.color_enabled),
        body
    )
}

fn render_simple(verse: &VerseRecord, config: &Config, options: RenderOptions) -> String {
    let mut lines = Vec::new();

    if config.show_reference {
        lines.push(colorize(
            &verse.reference_label(),
            options.color_enabled,
            ColorRole::Reference,
        ));
        lines.push(String::new());
    }

    append_body_lines(
        &mut lines,
        verse,
        config,
        options.content_width(),
        options.color_enabled,
    );
    finish(lines)
}

fn render_boxed(verse: &VerseRecord, config: &Config, options: RenderOptions) -> String {
    let mut raw_lines = render_body_strings(verse, config, options.content_width());

    if config.show_reference {
        raw_lines.push(String::new());
        raw_lines.push(format!("— {}", verse.reference_label()));
    }

    finish(boxed_lines(&raw_lines, options))
}

fn render_minimal(verse: &VerseRecord, config: &Config, options: RenderOptions) -> String {
    let mut lines = Vec::new();
    append_body_lines(
        &mut lines,
        verse,
        config,
        options.content_width(),
        options.color_enabled,
    );

    if config.show_reference {
        lines.push(String::new());
        lines.push(colorize(
            &format!("— {}", verse.reference_label()),
            options.color_enabled,
            ColorRole::Reference,
        ));
    }

    finish(lines)
}

fn render_colorful(verse: &VerseRecord, config: &Config, options: RenderOptions) -> String {
    let mut lines = Vec::new();
    append_colorful_body_lines(
        &mut lines,
        verse,
        config,
        options.content_width(),
        options.color_enabled,
    );

    if config.show_reference {
        lines.push(String::new());
        lines.push(colorize(
            &verse.reference_label(),
            options.color_enabled,
            ColorRole::Reference,
        ));
    }

    finish(lines)
}

fn append_body_lines(
    lines: &mut Vec<String>,
    verse: &VerseRecord,
    config: &Config,
    width: usize,
    color_enabled: bool,
) {
    lines.extend(
        render_body_strings(verse, config, width)
            .into_iter()
            .map(|line| colorize_body_line(&line, color_enabled)),
    );
}

fn append_colorful_body_lines(
    lines: &mut Vec<String>,
    verse: &VerseRecord,
    config: &Config,
    width: usize,
    color_enabled: bool,
) {
    lines.extend(
        render_body_strings(verse, config, width)
            .into_iter()
            .map(|line| colorize_body_line(&line, color_enabled)),
    );
}

pub fn render_body_strings(verse: &VerseRecord, config: &Config, width: usize) -> Vec<String> {
    let translation = verse.translation_for(&config.active_translation);
    let show_hebrew = config.show_hebrew();
    let show_translation = config.show_translation();

    if show_hebrew && show_translation && translation.is_some() {
        return match config.reader_layout {
            ReaderLayout::Stacked => render_stacked_body(verse, translation, config, width),
            ReaderLayout::CompactColumns => {
                render_column_body(verse, translation, config, width, ColumnMode::Compact)
                    .unwrap_or_else(|| render_stacked_body(verse, translation, config, width))
            }
            ReaderLayout::SeparatedColumns => {
                render_column_body(verse, translation, config, width, ColumnMode::Separated)
                    .unwrap_or_else(|| render_stacked_body(verse, translation, config, width))
            }
        };
    }

    render_stacked_body(verse, translation, config, width)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ColumnMode {
    Compact,
    Separated,
}

fn render_stacked_body(
    verse: &VerseRecord,
    translation: Option<&crate::data::VerseTranslation>,
    config: &Config,
    width: usize,
) -> Vec<String> {
    let mut lines = Vec::new();

    if config.show_hebrew() {
        let hebrew = texts::hebrew_for_display(&verse.hebrew, config.hebrew_marks);
        lines.extend(render_text_by_direction(
            &hebrew,
            verse.hebrew_direction,
            width,
            config.auto_align_by_direction,
        ));
    }

    if config.show_hebrew() && config.show_translation() && translation.is_some() {
        lines.push(String::new());
    }

    if config.show_translation() {
        if let Some(translation) = translation {
            lines.extend(render_text_by_direction(
                &translation.text,
                translation.direction,
                width,
                config.auto_align_by_direction,
            ));
        }
    }

    lines
}

fn render_column_body(
    verse: &VerseRecord,
    translation: Option<&crate::data::VerseTranslation>,
    config: &Config,
    width: usize,
    mode: ColumnMode,
) -> Option<Vec<String>> {
    let translation = translation?;
    let gap = match mode {
        ColumnMode::Compact => 2,
        ColumnMode::Separated => 8.min(width / 8).max(4),
    };
    if width <= gap {
        return None;
    }
    let column_width = (width - gap) / 2;
    if column_width < 28 {
        return None;
    }

    let hebrew = texts::hebrew_for_display(&verse.hebrew, config.hebrew_marks);
    let hebrew_lines = render_text_by_direction(&hebrew, TextDirection::Rtl, column_width, true);
    let translation_lines = render_text_by_direction(
        &translation.text,
        translation.direction,
        column_width,
        false,
    );

    match mode {
        ColumnMode::Compact => Some(join_columns(
            &hebrew_lines,
            &translation_lines,
            column_width,
            gap,
        )),
        ColumnMode::Separated => Some(join_columns(
            &translation_lines,
            &hebrew_lines,
            column_width,
            gap,
        )),
    }
}

fn join_columns(left: &[String], right: &[String], width: usize, gap: usize) -> Vec<String> {
    let len = left.len().max(right.len());
    let mut lines = Vec::with_capacity(len);

    for index in 0..len {
        let left_line = left.get(index).map_or("", String::as_str);
        let right_line = right.get(index).map_or("", String::as_str);
        lines.push(format!(
            "{}{}{}",
            pad_to_width(left_line, width),
            " ".repeat(gap),
            pad_to_width(right_line, width)
        ));
    }

    lines
}

fn pad_to_width(value: &str, width: usize) -> String {
    let line_width = UnicodeWidthStr::width(value);
    format!("{}{}", value, " ".repeat(width.saturating_sub(line_width)))
}

fn contains_hebrew(value: &str) -> bool {
    value
        .chars()
        .any(|character| matches!(character, '\u{0590}'..='\u{05FF}'))
}

pub fn render_text_by_direction(
    text: &str,
    direction: TextDirection,
    max_width: usize,
    auto_align_by_direction: bool,
) -> Vec<String> {
    if auto_align_by_direction && direction == TextDirection::Rtl {
        return render_text_rtl(text, max_width);
    }

    wrap_text(text, max_width)
}

fn boxed_lines(raw_lines: &[String], options: RenderOptions) -> Vec<String> {
    let content_width = raw_lines
        .iter()
        .map(|line| UnicodeWidthStr::width(line.as_str()))
        .max()
        .unwrap_or(16)
        .clamp(16, options.content_width());
    let border_width = content_width + 2;
    let mut lines = Vec::with_capacity(raw_lines.len() + 2);

    lines.push(colorize(
        &format!("╭{}╮", "─".repeat(border_width)),
        options.color_enabled,
        ColorRole::Border,
    ));
    for raw_line in raw_lines {
        let padded = pad_to_width(raw_line, content_width);
        lines.push(format!(
            "{} {} {}",
            colorize("│", options.color_enabled, ColorRole::Border),
            colorize_body_line(&padded, options.color_enabled),
            colorize("│", options.color_enabled, ColorRole::Border)
        ));
    }
    lines.push(colorize(
        &format!("╰{}╯", "─".repeat(border_width)),
        options.color_enabled,
        ColorRole::Border,
    ));

    lines
}

fn finish(lines: Vec<String>) -> String {
    let mut output = lines.join("\n");
    output.push('\n');
    output
}

fn wrap_text(text: &str, max_width: usize) -> Vec<String> {
    wrap_words(text, max_width, true)
}

pub fn render_text_rtl(text: &str, max_width: usize) -> Vec<String> {
    let max_width = max_width.max(16);

    wrap_words(text, max_width, false)
        .into_iter()
        .map(|line| visual_order_rtl_line(&line))
        .map(|line| align_rtl_line(&line, max_width))
        .collect()
}

fn visual_order_rtl_line(line: &str) -> String {
    let bidi_info = BidiInfo::new(line, None);
    let Some(paragraph) = bidi_info.paragraphs.first() else {
        return line.to_owned();
    };

    let reordered = bidi_info
        .reorder_line(paragraph, paragraph.range.clone())
        .into_owned();

    restore_masoretic_marker_order(&reordered)
}

fn restore_masoretic_marker_order(line: &str) -> String {
    let line = line
        .replace(")פ(", "(פ)")
        .replace(")ס(", "(ס)")
        .replace("}פ{", "(פ)")
        .replace("}ס{", "(ס)");

    restore_rtl_bracket_order(&line)
}

fn restore_rtl_bracket_order(line: &str) -> String {
    let mut restored = String::with_capacity(line.len());
    let mut characters = line.chars();

    while let Some(character) = characters.next() {
        if character != ']' {
            restored.push(character);
            continue;
        }

        let mut bracketed = String::new();
        let mut found_open = false;
        for next in characters.by_ref() {
            if next == '[' {
                found_open = true;
                break;
            }
            bracketed.push(next);
        }

        if found_open {
            restored.push('[');
            restored.push_str(&bracketed);
            restored.push(']');
        } else {
            restored.push(']');
            restored.push_str(&bracketed);
        }
    }

    restored
}

fn wrap_words(text: &str, max_width: usize, split_long_words: bool) -> Vec<String> {
    let max_width = max_width.max(16);
    let mut lines = Vec::new();
    let mut current = String::new();

    for word in text.split_whitespace() {
        let word_width = UnicodeWidthStr::width(word);
        let current_width = UnicodeWidthStr::width(current.as_str());
        let next_width = if current.is_empty() {
            word_width
        } else {
            current_width + 1 + word_width
        };

        if next_width <= max_width {
            if !current.is_empty() {
                current.push(' ');
            }
            current.push_str(word);
            continue;
        }

        if !current.is_empty() {
            lines.push(current);
            current = String::new();
        }

        if word_width <= max_width || !split_long_words {
            current.push_str(word);
        } else {
            lines.extend(split_long_word(word, max_width));
        }
    }

    if !current.is_empty() {
        lines.push(current);
    }

    if lines.is_empty() {
        lines.push(String::new());
    }

    lines
}

fn align_rtl_line(line: &str, max_width: usize) -> String {
    let line_width = UnicodeWidthStr::width(line);
    let padding = max_width.saturating_sub(line_width);

    format!("{}{}", " ".repeat(padding), line)
}

fn split_long_word(word: &str, max_width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut current = String::new();
    let mut current_width = 0;

    for character in word.chars() {
        let char_width = character.width().unwrap_or(0);

        if current_width + char_width > max_width && !current.is_empty() {
            lines.push(current);
            current = String::new();
            current_width = 0;
        }

        current.push(character);
        current_width += char_width;
    }

    if !current.is_empty() {
        lines.push(current);
    }

    lines
}

fn colorize(text: &str, color_enabled: bool, role: ColorRole) -> String {
    if !color_enabled {
        return text.to_owned();
    }

    match role {
        ColorRole::Hebrew => text.bright_magenta().bold().to_string(),
        ColorRole::Translation => text.white().to_string(),
        ColorRole::Reference => text.bright_yellow().to_string(),
        ColorRole::Border => text.bright_black().to_string(),
    }
}

fn colorize_body_line(line: &str, color_enabled: bool) -> String {
    if line.trim().is_empty() {
        return line.to_owned();
    }

    let role = if line.trim_start().starts_with('—') {
        ColorRole::Reference
    } else if contains_hebrew(line) {
        ColorRole::Hebrew
    } else {
        ColorRole::Translation
    };

    colorize(line, color_enabled, role)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ColorRole {
    Hebrew,
    Translation,
    Reference,
    Border,
}

impl RenderOptions {
    fn content_width(self) -> usize {
        self.terminal_width.saturating_sub(2).clamp(16, 100)
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        app::ContentMode,
        config::{Config, DisplayStyle},
        data::{VerseRecord, VerseTranslation},
        display::{render_body_strings, render_text_rtl, render_verse, RenderOptions},
        verse::{Reference, TextDirection},
    };

    #[test]
    fn render_verse_should_render_simple_style_without_color() {
        let verse = sample_verse();
        let config = Config {
            style: DisplayStyle::Simple,
            ..Config::default()
        };

        let output = render_verse(
            &verse,
            &config,
            RenderOptions {
                color_enabled: false,
                terminal_width: 80,
            },
        );

        assert!(output.contains("Bereshit / Genesis 1:1"));
    }

    #[test]
    fn render_verse_should_disable_ansi_for_colorful_style() {
        let verse = sample_verse();
        let config = Config {
            style: DisplayStyle::Colorful,
            ..Config::default()
        };

        let output = render_verse(
            &verse,
            &config,
            RenderOptions {
                color_enabled: false,
                terminal_width: 80,
            },
        );

        assert!(!output.contains("\u{1b}["));
    }

    #[test]
    fn render_verse_should_colorize_colorful_body_by_text_role() {
        let verse = sample_verse();
        let config = Config {
            style: DisplayStyle::Colorful,
            ..Config::default()
        };

        let output = render_verse(
            &verse,
            &config,
            RenderOptions {
                color_enabled: true,
                terminal_width: 80,
            },
        );

        assert!(output.contains("\u{1b}[95m"));
        assert!(output.contains("\u{1b}[37m"));
    }

    #[test]
    fn render_verse_should_colorize_boxed_body_by_text_role() {
        let verse = sample_verse();
        let config = Config {
            style: DisplayStyle::Boxed,
            ..Config::default()
        };

        let output = render_verse(
            &verse,
            &config,
            RenderOptions {
                color_enabled: true,
                terminal_width: 80,
            },
        );

        assert!(output.contains("\u{1b}[95m"));
        assert!(output.contains("\u{1b}[37m"));
    }

    #[test]
    fn render_verse_should_not_emit_empty_boxed_header() {
        let verse = sample_verse();
        let config = Config {
            style: DisplayStyle::Boxed,
            ..Config::default()
        };

        let output = render_verse(
            &verse,
            &config,
            RenderOptions {
                color_enabled: false,
                terminal_width: 80,
            },
        );
        let lines = output.lines().collect::<Vec<_>>();
        let top_border = lines
            .iter()
            .position(|line| line.starts_with('╭'))
            .expect("boxed output should include a top border");

        assert!(lines[top_border + 1].starts_with('│'));
    }

    #[test]
    fn render_text_rtl_should_emit_visual_order_for_terminal_display() {
        let lines = render_text_rtl("שמע ישראל", 24);

        assert_eq!(lines[0].trim_start(), "לארשי עמש");
    }

    #[test]
    fn render_text_rtl_should_not_emit_directional_control_characters() {
        let lines = render_text_rtl("שְׁמַ֖ע יִשְׂרָאֵ֑ל", 24);

        assert!(!lines[0].contains(['\u{202B}', '\u{202C}']));
    }

    #[test]
    fn render_text_rtl_should_keep_open_section_marker_readable() {
        let lines = render_text_rtl("י֥וֹם אֶחָֽד׃ (פ)", 24);

        assert!(lines[0].contains("(פ)"));
        assert!(!lines[0].contains(")פ("));
    }

    #[test]
    fn render_text_rtl_should_keep_closed_section_marker_readable() {
        let lines = render_text_rtl("בַּת־צִיּֽוֹן׃ (ס)", 24);

        assert!(lines[0].contains("(ס)"));
        assert!(!lines[0].contains(")ס("));
    }

    #[test]
    fn render_text_rtl_should_keep_mam_marker_readable_when_braced() {
        let lines = render_text_rtl("יָבְשָׁה הָאָרֶץ׃ {ס}", 40);

        assert!(lines[0].contains("(ס)"));
        assert!(!lines[0].contains("}ס{"));
    }

    #[test]
    fn render_text_rtl_should_keep_hebrew_variant_brackets_readable() {
        let lines = render_text_rtl("הוצא [הַיְצֵא] אִתָּךְ", 80);
        let output = lines.join("\n");

        assert!(output.contains("[אֵצְיַה]"));
        assert!(!output.contains("]אֵצְיַה["));
    }

    #[test]
    fn render_verse_should_right_align_hebrew_when_auto_direction_is_enabled() {
        let verse = sample_verse();
        let config = Config {
            style: DisplayStyle::Minimal,
            content_mode: ContentMode::Source,
            show_reference: false,
            ..Config::default()
        };

        let output = render_body_strings(&verse, &config, 40).join("\n");

        assert!(output.starts_with(' '));
    }

    fn sample_verse() -> VerseRecord {
        VerseRecord {
            reference: Reference::new("Genesis", 1, 1),
            book_hebrew: "בראשית".to_owned(),
            book_transliterated: "Bereshit".to_owned(),
            hebrew: "בְּרֵאשִׁית".to_owned(),
            hebrew_direction: TextDirection::Rtl,
            translations: vec![VerseTranslation {
                slug: "jps".to_owned(),
                version_title: "JPS".to_owned(),
                text: "In the beginning".to_owned(),
                direction: TextDirection::Ltr,
            }],
        }
    }
}
