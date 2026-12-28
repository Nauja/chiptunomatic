//! Drawing of the interactive player.

use chiptunomatic::constants::{NOTE_NAMES, SAMPLE_RATE};
use chiptunomatic::SongMetadata;
use ratatui::prelude::*;
use ratatui::symbols::Marker;
use ratatui::widgets::{
    Axis, Block, Chart, Clear, Dataset, GraphType, LineGauge, List, ListItem, Paragraph, Wrap,
};

use crate::app::{file_name, App, Button, Stem};
use crate::stem_plot::waveform_points;

/// The most useful keys first: the last ones are left out of narrow terminals
const KEYS: [(&str, &str); 9] = [
    ("?", "help"),
    ("q", "quit"),
    ("Enter", "play"),
    ("Space", "pause"),
    ("n/p", "next/prev"),
    ("m", "mode"),
    ("+/-", "volume"),
    (",/.", "±5 s"),
    ("w", "save WAV"),
];

const HELP: [(&str, &str); 17] = [
    ("↑ ↓ / j k", "move in the files"),
    ("← → / h l", "leave or open a folder"),
    ("Ctrl+h", "show hidden files"),
    ("Enter", "play the file, or pause it"),
    ("Space", "pause, whatever is selected"),
    ("n / p", "next or previous song"),
    (", / .", "back or forward 5 seconds"),
    ("a", "autoplay the next files"),
    ("m / M", "next or previous mode"),
    ("+ / -", "volume"),
    ("0", "mute"),
    ("Tab", "go to the [M]ute and [S]olo buttons"),
    ("Space", "press the button"),
    ("Esc", "leave the buttons"),
    ("w", "save the song as a WAV file"),
    ("?", "this help"),
    ("q / Esc", "quit"),
];

const KEY_STYLE: Style = Style::new().fg(Color::Yellow);
const DIM: Style = Style::new().fg(Color::DarkGray);

pub(crate) fn draw(f: &mut Frame, app: &mut App) {
    let [main, keys] =
        Layout::vertical([Constraint::Fill(1), Constraint::Length(1)]).areas(f.area());
    let browser_width = (main.width * 3 / 10).clamp(28, 50).min(main.width / 2);
    let [left, right] =
        Layout::horizontal([Constraint::Fill(1), Constraint::Length(browser_width)]).areas(main);

    draw_playback(f, app, left);
    draw_browser(f, app, right);
    draw_keys(f, keys);
    if app.help {
        draw_help(f);
    }
}

fn draw_playback(f: &mut Frame, app: &App, area: Rect) {
    let title = match &app.song {
        Some(song) => {
            let state = match () {
                _ if song.over => " (finished)",
                _ if app.player.is_paused() => " (paused)",
                _ => "",
            };
            format!(" {}{state} ", file_name(&song.path))
        }
        None => " Playback ".to_string(),
    };
    let master = app.player.mix().master_output;
    let volume = if master.muted {
        "muted".to_string()
    } else {
        format!("vol {:.0}%", master.volume * 100.0)
    };
    let autoplay = if app.autoplay { " · autoplay" } else { "" };
    let settings = format!(" {} · {volume}{autoplay} ", app.engine.mode());
    let block = Block::bordered()
        .title(title)
        .title_bottom(Line::from(settings).right_aligned());

    let details = Paragraph::new(match &app.song {
        Some(song) => {
            let m = &song.metadata;
            format!(
                "{} · {} · {} beats · {}",
                key_and_tempo(m),
                m.chord_description,
                m.total_beats,
                m.data_byte_len_str
            )
        }
        None => String::new(),
    })
    .wrap(Wrap { trim: true });
    let message = Paragraph::new(app.message.as_str()).wrap(Wrap { trim: true });

    let width = block.inner(area).width.max(1);
    let lines = |p: &Paragraph| p.line_count(width).clamp(1, 3) as u16;
    let (details_h, message_h) = (lines(&details), lines(&message));
    let [stems, panel] = Layout::vertical([
        Constraint::Fill(1),
        Constraint::Length(details_h + message_h + 3),
    ])
    .areas(area);
    let [details_r, message_r, gauge_r] = Layout::vertical([
        Constraint::Length(details_h),
        Constraint::Length(message_h),
        Constraint::Length(1),
    ])
    .areas(block.inner(panel));

    draw_stems(f, app, stems);
    f.render_widget(block, panel);
    f.render_widget(details, details_r);
    f.render_widget(message, message_r);

    if app.song.is_some() {
        let (position, total) = app.player.progress();
        f.render_widget(
            LineGauge::default()
                .filled_style(Style::new().fg(Color::Cyan))
                .unfilled_style(DIM)
                .ratio((position as f64 / total.max(1) as f64).clamp(0.0, 1.0))
                .label(format!("{} / {}", clock(position), clock(total))),
            gauge_r,
        );
    }
}

/// Square at the top left, voice (and sfx) at the top right, triangle and noise below
fn draw_stems(f: &mut Frame, app: &App, area: Rect) {
    let half = [Constraint::Ratio(1, 2), Constraint::Ratio(1, 2)];
    let [top, bottom] = Layout::vertical(half).areas(area);
    let [square, mut voice] = Layout::horizontal(half).areas(top);
    let [triangle, noise] = Layout::horizontal(half).areas(bottom);
    if app.shows(Stem::Sfx) {
        let sfx;
        [voice, sfx] = Layout::horizontal(half).areas(voice);
        draw_stem(f, app, Stem::Sfx, "sfx", Color::LightYellow, sfx);
    }
    draw_stem(f, app, Stem::Square, "square", Color::Cyan, square);
    draw_stem(f, app, Stem::Voice, "voice", Color::LightGreen, voice);
    draw_stem(
        f,
        app,
        Stem::Triangle,
        "triangle",
        Color::LightMagenta,
        triangle,
    );
    draw_stem(f, app, Stem::Noise, "noise", Color::Yellow, noise);
}

fn draw_stem(f: &mut Frame, app: &App, stem: Stem, label: &str, color: Color, area: Rect) {
    let block = Block::bordered().title(Span::styled(format!(" {label} "), color));
    let inner = block.inner(area);
    f.render_widget(block, area);
    let [wave, side] =
        Layout::horizontal([Constraint::Fill(1), Constraint::Length(3)]).areas(inner);
    let [bar, mute, solo] = Layout::vertical([
        Constraint::Fill(1),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(side);

    // Two points per character
    let (points, peak) = app.player.with_plot(|plot| {
        let points = waveform_points(plot.wave(stem), usize::from(wave.width) * 2);
        (points, plot.peak(stem))
    });
    let dataset = Dataset::default()
        .marker(Marker::Braille)
        .graph_type(GraphType::Line)
        .style(color)
        .data(&points);
    f.render_widget(
        Chart::new(vec![dataset])
            .x_axis(Axis::default().bounds([0.0, 1.0]))
            .y_axis(Axis::default().bounds([-1.2, 1.2])),
        wave,
    );

    let mix = app.player.mix();
    let level = (peak * 3.0 * mix.effective_master_volume()).min(1.0);
    f.render_widget(volume_bar(level, bar.height), bar);
    let output = stem.output(mix);
    f.render_widget(
        button(
            "[M]",
            output.muted,
            app.focus == Some(Button::Mute(stem)),
            Color::Red,
        ),
        mute,
    );
    f.render_widget(
        button(
            "[S]",
            output.solo,
            app.focus == Some(Button::Solo(stem)),
            Color::Yellow,
        ),
        solo,
    );
}

fn volume_bar(level: f32, height: u16) -> Paragraph<'static> {
    let filled = (level * f32::from(height)).ceil() as u16;
    let lines: Vec<Line> = (0..height)
        .rev()
        .map(|row| {
            let color = match row * 3 / height {
                0 => Color::Green,
                1 => Color::Yellow,
                _ => Color::Red,
            };
            Line::styled(if row < filled { "███" } else { "" }, color)
        })
        .collect();
    Paragraph::new(lines)
}

fn button(label: &'static str, on: bool, focused: bool, color: Color) -> Span<'static> {
    let mut style = match (on, focused) {
        (true, _) => Style::new().fg(color).bold(),
        (false, true) => Style::new(),
        (false, false) => DIM,
    };
    if focused {
        style = style.reversed();
    }
    Span::styled(label, style)
}

fn draw_browser(f: &mut Frame, app: &mut App, area: Rect) {
    let playing = app.song.as_ref().map(|s| &s.path);

    // The current song already has its details next to the progress bar
    let selected = app
        .selected
        .as_ref()
        .filter(|_| playing != Some(&app.explorer.current().path));
    let details = selected.and_then(|s| {
        let text = match s.metadata.as_ref()? {
            Ok(m) => format!(
                "{} · {}\n{}\n{} beats · {}",
                key_and_tempo(m),
                m.total_duration_str,
                m.chord_description,
                m.total_beats,
                m.data_byte_len_str
            ),
            Err(e) => format!("Cannot be played: {e}"),
        };
        Some(
            Paragraph::new(text)
                .wrap(Wrap { trim: true })
                .block(Block::bordered().title(format!(" {} ", s.name))),
        )
    });
    // Under the files, so that they do not move with the cursor
    let height = if details.is_some() { 6 } else { 0 };
    let [files, below] =
        Layout::vertical([Constraint::Fill(1), Constraint::Length(height)]).areas(area);
    if let Some(details) = details {
        f.render_widget(details, below);
    }

    let items = app.explorer.files().iter().map(|file| {
        if playing == Some(&file.path) {
            ListItem::new(format!("♪ {}", file.name)).fg(Color::LightGreen)
        } else if file.is_dir {
            ListItem::new(format!("  {}", file.name)).fg(Color::LightBlue)
        } else {
            ListItem::new(format!("  {}", file.name))
        }
    });
    let list = List::new(items)
        .block(Block::bordered().title(" Files "))
        .highlight_style(Style::new().reversed());
    app.list.select(Some(app.explorer.selected_idx()));
    f.render_stateful_widget(list, files, &mut app.list);
}

fn draw_keys(f: &mut Frame, area: Rect) {
    let mut line = Line::default();
    for (key, action) in KEYS {
        let spans = [
            Span::styled(format!(" {key}"), KEY_STYLE),
            Span::raw(format!(" {action} ")),
        ];
        let width: usize = spans.iter().map(Span::width).sum();
        if line.width() + width > usize::from(area.width) {
            break;
        }
        line.extend(spans);
    }
    f.render_widget(line.centered(), area);
}

fn draw_help(f: &mut Frame) {
    let lines: Vec<Line> = HELP
        .iter()
        .map(|(key, action)| {
            Line::from(vec![
                Span::styled(format!(" {key:<11}"), KEY_STYLE),
                Span::raw(*action),
            ])
        })
        .collect();
    let area = f.area().centered(
        Constraint::Length(52),
        Constraint::Length(lines.len() as u16 + 2),
    );
    f.render_widget(Clear, area);
    f.render_widget(
        Paragraph::new(lines).block(Block::bordered().title(" Keys (press any to close) ")),
        area,
    );
}

fn key_and_tempo(m: &SongMetadata) -> String {
    let key = NOTE_NAMES[usize::from(m.root_semitone) % 12];
    format!("{key} · {} BPM", m.bpm)
}

fn clock(samples: u64) -> String {
    let seconds = samples / u64::from(SAMPLE_RATE);
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::tests::{app, press};
    use crate::test_files::TestDir;
    use ratatui::backend::TestBackend;

    fn screen(app: &mut App, width: u16, height: u16) -> String {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|f| draw(f, app)).unwrap();
        terminal.backend().to_string()
    }

    #[test]
    fn shows_the_song_in_a_small_terminal() {
        let dir = TestDir::new();
        dir.file("song.bin", 5000);
        dir.file("other.bin", 5000);
        let (mut app, _source) = app(&dir, Some("song.bin"));
        let text = screen(&mut app, 80, 24);
        assert!(text.contains("♪ song.bin") && text.contains("chiptune · vol 100%"));
        assert_eq!(text.matches("BPM").count(), 1, "details shown once\n{text}");
        press(&mut app, "k 0a");
        let text = screen(&mut app, 80, 24);
        assert!(text.contains("song.bin (paused)") && text.contains("muted · autoplay"));
        assert_eq!(text.matches("BPM").count(), 2);
        press(&mut app, "?");
        let text = screen(&mut app, 80, 24);
        assert!(HELP.iter().all(|(_, action)| text.contains(action)));
    }

    #[test]
    fn draws_at_any_size() {
        let dir = TestDir::new();
        dir.file("song.bin", 50);
        let (mut app, _source) = app(&dir, Some("song.bin"));
        for help in [false, true] {
            app.help = help;
            for width in [1, 2, 5, 9, 20, 41, 80, 300] {
                for height in [1, 2, 3, 6, 10, 17, 24, 90] {
                    screen(&mut app, width, height);
                }
            }
        }
    }
}
