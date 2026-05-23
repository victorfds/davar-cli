use owo_colors::OwoColorize;
use ratatui::{
    backend::TestBackend,
    buffer::Cell,
    style::{Color, Modifier, Style},
    text::{Line, Span},
    Terminal,
};
use tui_big_text::{BigText, PixelSize};

const LOGO_LETTERS: [(&str, Color); 5] = [
    ("D", Color::Cyan),
    ("A", Color::Magenta),
    ("V", Color::Yellow),
    ("A", Color::Green),
    ("R", Color::Blue),
];
const LOGO_MIN_WIDTH: usize = 42;

pub fn render_cli_logo(width: usize, color_enabled: bool) -> String {
    let lines = tui_big_text_logo_lines(width, color_enabled)
        .unwrap_or_else(|| vec![fallback_logo_line(color_enabled)]);
    let mut output = String::new();

    for line in lines {
        output.push_str(&line);
        output.push('\n');
    }
    output.push('\n');
    output
}

fn tui_big_text_logo_lines(width: usize, color_enabled: bool) -> Option<Vec<String>> {
    if width < LOGO_MIN_WIDTH {
        return None;
    }

    let area_width = u16::try_from(width).ok()?;
    let mut terminal = Terminal::new(TestBackend::new(area_width, area_width)).ok()?;
    terminal
        .draw(|frame| {
            let widget = BigText::builder()
                .pixel_size(PixelSize::Full)
                .lines(vec![Line::from(
                    LOGO_LETTERS
                        .iter()
                        .map(|(letter, color)| Span::styled(*letter, letter_style(*color)))
                        .collect::<Vec<_>>(),
                )])
                .build();
            frame.render_widget(widget, frame.area());
        })
        .ok()?;

    let mut lines = terminal
        .backend()
        .buffer()
        .content()
        .chunks(width)
        .map(|row| render_row(row, color_enabled))
        .collect::<Vec<_>>();

    while lines.first().is_some_and(|line| line.trim().is_empty()) {
        lines.remove(0);
    }
    while lines.last().is_some_and(|line| line.trim().is_empty()) {
        lines.pop();
    }

    lines
        .iter()
        .any(|line| !line.trim().is_empty())
        .then_some(lines)
}

fn fallback_logo_line(color_enabled: bool) -> String {
    LOGO_LETTERS
        .iter()
        .enumerate()
        .map(|(index, (letter, _))| color_logo_segment(letter, index, color_enabled))
        .collect()
}

fn letter_style(color: Color) -> Style {
    Style::default().fg(color).add_modifier(Modifier::BOLD)
}

fn render_row(row: &[Cell], color_enabled: bool) -> String {
    let Some(last_visible_index) = row
        .iter()
        .rposition(|cell| !cell.symbol().trim().is_empty())
    else {
        return String::new();
    };

    row[..=last_visible_index]
        .iter()
        .map(|cell| color_cell(cell, color_enabled))
        .collect()
}

fn color_cell(cell: &Cell, color_enabled: bool) -> String {
    let symbol = cell.symbol();
    if !color_enabled || symbol.trim().is_empty() {
        return symbol.to_owned();
    }

    color_by_index(symbol, color_index_for_ratatui(cell.fg))
}

fn color_logo_segment(segment: &str, index: usize, color_enabled: bool) -> String {
    if !color_enabled || segment.trim().is_empty() {
        return segment.to_owned();
    }

    color_by_index(segment, index)
}

fn color_by_index(value: &str, index: usize) -> String {
    match index % LOGO_LETTERS.len() {
        0 => value.bright_cyan().bold().to_string(),
        1 => value.bright_magenta().bold().to_string(),
        2 => value.bright_yellow().bold().to_string(),
        3 => value.bright_green().bold().to_string(),
        _ => value.bright_blue().bold().to_string(),
    }
}

fn color_index_for_ratatui(color: Color) -> usize {
    match color {
        Color::Cyan | Color::LightCyan => 0,
        Color::Magenta | Color::LightMagenta => 1,
        Color::Yellow | Color::LightYellow => 2,
        Color::Green | Color::LightGreen => 3,
        Color::Blue | Color::LightBlue => 4,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::render_cli_logo;

    #[test]
    fn render_cli_logo_should_fallback_on_narrow_width() {
        let logo = render_cli_logo(10, false);

        assert!(logo.starts_with("DAVAR"));
    }

    #[test]
    fn render_cli_logo_should_respect_no_color() {
        let logo = render_cli_logo(80, false);

        assert!(!logo.contains("\u{1b}["));
    }

    #[test]
    fn render_cli_logo_should_color_each_hebrew_letter() {
        let logo = render_cli_logo(80, true);
        let ansi_sequences = logo.matches("\u{1b}[").count();

        assert!(ansi_sequences >= 5);
    }

    #[test]
    fn render_cli_logo_should_render_big_davar_with_tui_big_text() {
        let logo = render_cli_logo(80, false);
        let visible_lines = logo.lines().filter(|line| !line.trim().is_empty()).count();

        assert!(visible_lines >= 7);
        assert!(logo.contains('█'));
    }

    #[test]
    fn render_cli_logo_should_align_to_the_left() {
        let logo = render_cli_logo(80, false);
        let first_visible_line = logo
            .lines()
            .find(|line| !line.trim().is_empty())
            .expect("logo should render visible text");

        assert!(!first_visible_line.starts_with(' '));
    }
}
