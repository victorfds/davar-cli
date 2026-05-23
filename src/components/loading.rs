use std::time::Duration;

use ratatui::{
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::Span,
    widgets::{Clear, Paragraph},
    Frame,
};
use throbber_widgets_tui::{Throbber, ThrobberState, BRAILLE_SIX};

use crate::texts::{format_bytes, InstallProgress};

pub fn render_download_progress(
    frame: &mut Frame<'_>,
    progress: &InstallProgress,
    state: &mut ThrobberState,
) {
    let percent = progress_percent(progress);
    let mut label = format!("[{}/{}] {}%", progress.current, progress.total, percent);
    if let (Some(downloaded), Some(total)) = (progress.downloaded_bytes, progress.total_bytes) {
        label.push_str(&format!(
            " ({}/{})",
            format_bytes(downloaded),
            format_bytes(total)
        ));
    }
    if let Some(eta) = progress.eta.filter(|eta| eta.as_secs() > 0) {
        label.push_str(&format!(" ETA {}", format_eta(eta)));
    }
    label.push(' ');
    label.push_str(&progress.message);

    render_loading_message(frame, &label, state);
}

pub fn render_loading_message(frame: &mut Frame<'_>, message: &str, state: &mut ThrobberState) {
    state.calc_next();

    let area = loading_line_area(frame.area());
    let [spinner_area, detail_area] =
        Layout::horizontal([Constraint::Length(2), Constraint::Fill(1)]).areas(area);

    frame.render_widget(Clear, area);
    frame.render_stateful_widget(
        Throbber::default()
            .throbber_set(BRAILLE_SIX)
            .throbber_style(
                Style::default()
                    .fg(Color::Rgb(86, 231, 184))
                    .add_modifier(Modifier::BOLD),
            ),
        spinner_area,
        state,
    );
    frame.render_widget(
        Paragraph::new(Span::styled(
            message,
            Style::default().fg(Color::Rgb(210, 214, 220)),
        )),
        detail_area,
    );
}

fn loading_line_area(area: Rect) -> Rect {
    Rect {
        x: area.x.saturating_add(1),
        y: area.y + area.height.saturating_sub(1) / 2,
        width: area.width.saturating_sub(2).max(1),
        height: 1,
    }
}

fn progress_percent(progress: &InstallProgress) -> u16 {
    if progress.total == 0 {
        return 0;
    }

    ((progress.current as f64 / progress.total as f64).clamp(0.0, 1.0) * 100.0).round() as u16
}

fn format_eta(duration: Duration) -> String {
    let seconds = duration.as_secs();
    if seconds < 60 {
        return format!("{seconds}s");
    }

    let minutes = seconds / 60;
    let seconds = seconds % 60;
    if minutes < 60 {
        return format!("{minutes}m {seconds:02}s");
    }

    let hours = minutes / 60;
    let minutes = minutes % 60;
    format!("{hours}h {minutes:02}m")
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{format_eta, progress_percent};
    use crate::texts::InstallProgress;

    #[test]
    fn progress_percent_should_handle_empty_total() {
        let progress = InstallProgress::default();

        assert_eq!(progress_percent(&progress), 0);
    }

    #[test]
    fn format_eta_should_render_short_readable_values() {
        assert_eq!(format_eta(Duration::from_secs(45)), "45s");
        assert_eq!(format_eta(Duration::from_secs(125)), "2m 05s");
        assert_eq!(format_eta(Duration::from_secs(3_900)), "1h 05m");
    }
}
