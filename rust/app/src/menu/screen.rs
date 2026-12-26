//! The terminal side of the menu: colours, painting in place and keys.
use super::view::{Color, Row};
use crate::claude;
use console::{Key, Term};
use std::env;
use std::io;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

/// Below this the numbered menu is easier to use.
pub const MIN_WIDTH: usize = 50;
pub const MIN_HEIGHT: usize = 12;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Depth {
    None,
    Indexed,
    True,
}

/// Owns the alternate screen. Dropping it gives the terminal back as it was.
pub struct Screen {
    term: Term,
    depth: Depth,
    ascii: bool,
}

impl Screen {
    pub fn open(no_color: bool) -> io::Result<Self> {
        let term = Term::buffered_stdout();
        // On Windows this also turns on escape sequences.
        let truecolor = term.features().true_colors_supported();
        let depth = match (no_color, truecolor) {
            (true, _) => Depth::None,
            (_, true) => Depth::True,
            _ => Depth::Indexed,
        };
        let screen = Self {
            term,
            depth,
            ascii: !unicode(),
        };
        screen.term.write_str("\x1b[?1049h\x1b[?25l")?;
        screen.term.flush()?;
        Ok(screen)
    }

    pub fn size(&self) -> (usize, usize) {
        let (rows, columns) = self.term.size();
        (columns.into(), rows.into())
    }

    pub fn paint(&self, rows: Vec<Row>, focus: usize) -> io::Result<()> {
        let (width, height) = self.size();
        self.term
            .write_str(&frame(rows, focus, width, height, self.depth, self.ascii))?;
        self.term.flush()
    }

    pub fn key(&self) -> io::Result<Key> {
        self.term.read_key_raw()
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        let _ = self.term.write_str("\x1b[?25h\x1b[?1049l");
        let _ = self.term.flush();
    }
}

fn unicode() -> bool {
    if env::var("TERM").is_ok_and(|term| term == "linux") {
        return false;
    }
    ["LC_ALL", "LC_CTYPE", "LANG"]
        .iter()
        .find_map(|name| env::var(name).ok().filter(|value| !value.is_empty()))
        .is_none_or(|locale| {
            let locale = locale.to_ascii_lowercase();
            locale.contains("utf-8") || locale.contains("utf8")
        })
}

/// Make the rows fit: first drop the blank ones, then keep the part around the focus. The
/// last row, with the keys, always stays.
fn fit(mut rows: Vec<Row>, mut focus: usize, height: usize) -> Vec<Row> {
    while rows.len() > height {
        let Some(blank) = rows.iter().rposition(Vec::is_empty) else {
            break;
        };
        rows.remove(blank);
        focus -= usize::from(blank < focus);
    }
    if rows.len() > height
        && let Some(keys) = rows.pop()
    {
        let room = height.saturating_sub(1).max(1);
        let top = focus.saturating_sub(room / 2).min(rows.len() - room);
        rows = rows.drain(top..top + room).collect();
        rows.push(keys);
    }
    rows
}

/// One full picture, written over the previous one so nothing flickers.
fn frame(
    rows: Vec<Row>,
    focus: usize,
    width: usize,
    height: usize,
    depth: Depth,
    ascii: bool,
) -> String {
    let mut out = String::from("\x1b[H");
    for (index, row) in fit(rows, focus, height).into_iter().enumerate() {
        if index > 0 {
            out.push_str("\r\n");
        }
        // The last column stays free: some terminals wrap as soon as it is written.
        for span in clip(row, width.saturating_sub(1)) {
            let text = if ascii {
                to_ascii(&span.text)
            } else {
                span.text
            };
            let code = sgr(span.color, span.bold, depth);
            if code.is_empty() {
                out.push_str(&text);
            } else {
                out.push_str(&format!("{code}{text}\x1b[0m"));
            }
        }
        out.push_str("\x1b[K");
    }
    out.push_str("\x1b[J");
    out
}

fn clip(row: Row, width: usize) -> Row {
    let total: usize = row.iter().map(|span| span.text.width()).sum();
    if total <= width {
        return row;
    }
    let mut room = width.saturating_sub(1);
    let mut out = Row::new();
    for mut span in row {
        let mut end = span.text.len();
        for (at, c) in span.text.char_indices() {
            let cells = c.width().unwrap_or(0);
            if cells > room {
                end = at;
                break;
            }
            room -= cells;
        }
        let cut = end < span.text.len();
        span.text.truncate(end);
        if cut {
            span.text.push('…');
        }
        out.push(span);
        if cut {
            break;
        }
    }
    out
}

fn sgr(color: Color, bold: bool, depth: Depth) -> String {
    if depth == Depth::None {
        return if bold {
            "\x1b[1m".into()
        } else {
            String::new()
        };
    }
    let [r, g, b] = match color {
        Color::Text => {
            return if bold {
                "\x1b[1m".into()
            } else {
                String::new()
            };
        }
        Color::Line(style) => return claude::sgr(style).into(),
        // Close to the logo's three colours, and readable on light and dark backgrounds.
        Color::Focus => [109, 102, 240],
        Color::On => [13, 148, 136],
        Color::Warn => [183, 121, 31],
        Color::Error => [229, 72, 77],
        Color::Muted => [122, 130, 142],
        Color::Rgb(rgb) => rgb,
    };
    let bold = if bold { "1;" } else { "" };
    if depth == Depth::True {
        return format!("\x1b[{bold}38;2;{r};{g};{b}m");
    }
    let level = |v: u8| (f32::from(v) / 255. * 5.).round() as u8;
    let index = if color == Color::Muted {
        245
    } else {
        16 + 36 * level(r) + 6 * level(g) + level(b)
    };
    format!("\x1b[{bold}38;5;{index}m")
}

fn to_ascii(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '❯' => '>',
            '─' | '╌' | '·' => '-',
            '━' | '█' | '▀' | '▄' => '#',
            '●' => '*',
            '○' => 'o',
            '✓' => 'x',
            '✗' | '▲' => '!',
            '…' => '~',
            '×' => 'x',
            '↑' => '^',
            '↓' => 'v',
            '←' => '<',
            '→' => '>',
            'á' => 'a',
            'é' => 'e',
            'í' | 'Í' => 'i',
            'ó' => 'o',
            'ú' => 'u',
            'ñ' => 'n',
            '¿' => ' ',
            c if c.is_ascii() => c,
            c if c.width() == Some(0) => '\0',
            _ => ' ',
        })
        .filter(|&c| c != '\0')
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::view::span;
    use super::*;

    fn rows(count: usize) -> Vec<Row> {
        (0..count)
            .map(|i| vec![span(Color::Text, i.to_string())])
            .collect()
    }

    #[test]
    fn short_terminals_keep_the_focus_and_the_keys() {
        for focus in 0..29 {
            let shown = fit(rows(30), focus, 10);
            assert_eq!(shown.len(), 10);
            assert_eq!(shown[9][0].text, "29");
            assert!(shown.iter().any(|row| row[0].text == focus.to_string()));
        }
        let mut spaced = rows(6);
        spaced.insert(2, Row::new());
        assert!(fit(spaced, 0, 6).iter().all(|row| !row.is_empty()));
    }

    #[test]
    fn rows_are_clipped_by_cells_and_never_carry_control_text() {
        let row = vec![span(Color::Text, "你好"), span(Color::On, "abcdef")];
        let clipped: String = clip(row, 7).into_iter().map(|s| s.text).collect();
        assert_eq!(clipped, "你好ab…");
        assert_eq!(clipped.width(), 7);
    }

    #[test]
    fn colours_can_be_left_out() {
        let row = || vec![vec![span(Color::On, "● é ⏱")]];
        let plain = frame(row(), 0, 80, 24, Depth::None, true);
        assert_eq!(plain, "\x1b[H* e  \x1b[K\x1b[J");
        assert!(frame(row(), 0, 80, 24, Depth::Indexed, false).contains("\x1b[38;5;"));
    }
}
