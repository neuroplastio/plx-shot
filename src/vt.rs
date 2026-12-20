//! The terminal's grid: the VT a frame is written in, parsed into cells.
//!
//! A frame draws every row whole, so the grid keeps no scrollback and knows
//! only what moves a cursor, styles a cell, erases, or sets a colour.

use hotty_blitz::{Rgb, Theme};
use unicode_segmentation::GraphemeCursor;
use unicode_width::UnicodeWidthChar;

/// The most bytes one cell's text holds; what follows in its cluster is left out.
const MAX_CLUSTER: usize = 64;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Color {
    #[default]
    Default,
    Indexed(u8),
    Rgb(u8, u8, u8),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Underline {
    #[default]
    None,
    Single,
    Double,
    Curly,
    Dotted,
    Dashed,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Style {
    pub fg: Color,
    pub bg: Color,
    /// The underline's colour; `Default` is the text's.
    pub ul: Color,
    pub underline: Underline,
    pub bold: bool,
    pub faint: bool,
    pub italic: bool,
    pub inverse: bool,
    pub invisible: bool,
    pub strike: bool,
    pub overline: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cell {
    /// The cell's grapheme cluster; empty for a blank.
    pub text: String,
    pub style: Style,
    /// The right half of the wide cell before it.
    pub tail: bool,
    /// The left half of a wide cell.
    pub wide: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CursorShape {
    Block,
    Underline,
    Bar,
}

#[derive(Clone, Copy, Debug)]
pub struct Cursor {
    pub col: usize,
    pub row: usize,
    pub visible: bool,
    pub shape: CursorShape,
}

pub struct Grid {
    pub cols: usize,
    pub rows: usize,
    cells: Vec<Cell>,
    pub cursor: Cursor,
    saved: (usize, usize, Style),
    style: Style,
    /// The last column was printed in, and the next character wraps.
    wrap: bool,
    autowrap: bool,
    /// The cell printed last, which a combining character joins.
    last: Option<usize>,
    /// Lines that went off the top.
    pub scrolled: usize,
    pub theme: Theme,
    pub cursor_color: Option<Rgb>,
    /// Entries of the 256-colour palette from 16 up, when set.
    extended: Vec<Option<Rgb>>,
    initial: Theme,
}

impl Grid {
    pub fn new(cols: usize, rows: usize, theme: Theme) -> Grid {
        Grid {
            cols,
            rows,
            cells: vec![Cell::default(); cols * rows],
            cursor: Cursor {
                col: 0,
                row: 0,
                visible: true,
                shape: CursorShape::Block,
            },
            saved: (0, 0, Style::default()),
            style: Style::default(),
            wrap: false,
            autowrap: true,
            last: None,
            scrolled: 0,
            initial: theme.clone(),
            theme,
            cursor_color: None,
            extended: vec![None; 256],
        }
    }

    pub fn cell(&self, col: usize, row: usize) -> &Cell {
        &self.cells[row * self.cols + col]
    }

    /// The colour a plane is drawn in; `None` is the plane's default.
    pub fn rgb(&self, c: Color) -> Option<Rgb> {
        match c {
            Color::Default => None,
            Color::Rgb(r, g, b) => Some(Rgb(r, g, b)),
            Color::Indexed(i) => Some(self.indexed(i)),
        }
    }

    fn indexed(&self, i: u8) -> Rgb {
        if i < 16 {
            return self.theme.palette[i as usize];
        }
        if let Some(c) = self.extended[i as usize] {
            return c;
        }
        if i >= 232 {
            let v = 8 + 10 * (i - 232);
            return Rgb(v, v, v);
        }
        let level = |n: u8| if n == 0 { 0 } else { 55 + 40 * n };
        let i = i - 16;
        Rgb(level(i / 36), level(i / 6 % 6), level(i % 6))
    }

    /// Blanks `at` and the other half of a wide cell there.
    fn clear_at(&mut self, at: usize, style: Style) {
        if self.cells[at].tail && at > 0 {
            self.cells[at - 1] = Cell {
                style: self.cells[at - 1].style,
                ..Cell::default()
            };
        }
        if self.cells[at].wide && at + 1 < self.cells.len() {
            self.cells[at + 1] = Cell {
                style: self.cells[at + 1].style,
                ..Cell::default()
            };
        }
        self.cells[at] = Cell {
            style,
            ..Cell::default()
        };
    }

    fn erase(&mut self, from: usize, to: usize) {
        let style = Style {
            bg: self.style.bg,
            ..Style::default()
        };
        for at in from..to.min(self.cells.len()) {
            self.clear_at(at, style);
        }
    }

    fn move_to(&mut self, col: usize, row: usize) {
        self.cursor.col = col.min(self.cols - 1);
        self.cursor.row = row.min(self.rows - 1);
        self.wrap = false;
        self.last = None;
    }

    /// Moves the cursor, for a placement that moves it.
    pub fn place_cursor(&mut self, col: usize, row: usize) {
        self.move_to(col, row);
    }

    fn line_feed(&mut self) {
        self.last = None;
        if self.cursor.row + 1 < self.rows {
            self.cursor.row += 1;
            return;
        }
        self.cells.drain(..self.cols);
        let style = Style {
            bg: self.style.bg,
            ..Style::default()
        };
        self.cells.resize(
            self.cols * self.rows,
            Cell {
                style,
                ..Cell::default()
            },
        );
        self.scrolled += 1;
    }

    /// Joins `c` to the cluster printed last, if it continues it.
    fn join(&mut self, c: char) -> bool {
        let Some(at) = self.last else { return false };
        let text = &self.cells[at].text;
        if text.is_empty() || !continues(text, c) {
            return false;
        }
        if text.len() + c.len_utf8() <= MAX_CLUSTER {
            self.cells[at].text.push(c);
        }
        let col = at % self.cols;
        // Emoji presentation, a joined sequence and a flag's second letter
        // make a narrow cluster wide.
        let widens = c == '\u{fe0f}' || c.width().unwrap_or(0) == 2 || regional(c);
        if widens && !self.cells[at].wide && col + 1 < self.cols {
            let style = self.cells[at].style;
            self.clear_at(at + 1, style);
            self.cells[at].wide = true;
            self.cells[at + 1].tail = true;
            if self.cursor.row == at / self.cols && self.cursor.col == col + 1 {
                if self.cursor.col + 1 < self.cols {
                    self.cursor.col += 1;
                } else {
                    self.wrap = true;
                }
            }
        }
        true
    }

    fn put(&mut self, c: char) {
        if self.join(c) {
            return;
        }
        let width = match c.width() {
            None | Some(0) => return,
            Some(w) => w.min(2),
        };
        if width > self.cols {
            return;
        }
        let no_room = self.cursor.col + width > self.cols;
        if (self.wrap || no_room) && self.autowrap {
            self.cursor.col = 0;
            self.wrap = false;
            self.line_feed();
        } else if no_room {
            self.cursor.col = self.cols - width;
        }
        let at = self.cursor.row * self.cols + self.cursor.col;
        for half in 0..width {
            self.clear_at(at + half, self.style);
        }
        self.cells[at].text.push(c);
        if width == 2 {
            self.cells[at].wide = true;
            self.cells[at + 1].tail = true;
        }
        self.last = Some(at);
        self.cursor.col += width;
        if self.cursor.col >= self.cols {
            self.cursor.col = self.cols - 1;
            self.wrap = true;
        }
    }

    fn sgr(&mut self, params: &vte::Params) {
        let groups: Vec<&[u16]> = params.iter().collect();
        if groups.is_empty() {
            self.style = Style::default();
        }
        let mut i = 0;
        while i < groups.len() {
            let g = groups[i];
            let s = &mut self.style;
            match g[0] {
                0 => *s = Style::default(),
                1 => s.bold = true,
                2 => s.faint = true,
                3 => s.italic = true,
                4 => {
                    s.underline = match g.get(1).copied().unwrap_or(1) {
                        0 => Underline::None,
                        2 => Underline::Double,
                        3 => Underline::Curly,
                        4 => Underline::Dotted,
                        5 => Underline::Dashed,
                        _ => Underline::Single,
                    }
                }
                7 => s.inverse = true,
                8 => s.invisible = true,
                9 => s.strike = true,
                21 => s.underline = Underline::Double,
                22 => (s.bold, s.faint) = (false, false),
                23 => s.italic = false,
                24 => s.underline = Underline::None,
                27 => s.inverse = false,
                28 => s.invisible = false,
                29 => s.strike = false,
                53 => s.overline = true,
                55 => s.overline = false,
                n @ 30..=37 => s.fg = Color::Indexed(n as u8 - 30),
                n @ 90..=97 => s.fg = Color::Indexed(n as u8 - 90 + 8),
                n @ 40..=47 => s.bg = Color::Indexed(n as u8 - 40),
                n @ 100..=107 => s.bg = Color::Indexed(n as u8 - 100 + 8),
                39 => s.fg = Color::Default,
                49 => s.bg = Color::Default,
                59 => s.ul = Color::Default,
                plane @ (38 | 48 | 58) => {
                    let color = if g.len() > 1 {
                        extended(&g[1..], true)
                    } else {
                        let rest: Vec<u16> = groups[i + 1..].iter().take(4).map(|g| g[0]).collect();
                        i += match rest.first() {
                            Some(5) => 2,
                            Some(2) => 4,
                            _ => 0,
                        };
                        extended(&rest, false)
                    };
                    if let Some(c) = color {
                        match plane {
                            38 => s.fg = c,
                            48 => s.bg = c,
                            _ => s.ul = c,
                        }
                    }
                }
                _ => {}
            }
            i += 1;
        }
    }

    fn osc(&mut self, params: &[&[u8]]) {
        let text = |i: usize| {
            params
                .get(i)
                .and_then(|p| std::str::from_utf8(p).ok())
                .unwrap_or("")
        };
        match text(0) {
            "4" => {
                for pair in params[1..].as_chunks::<2>().0 {
                    let index = std::str::from_utf8(pair[0])
                        .ok()
                        .and_then(|s| s.parse::<u8>().ok());
                    let color = std::str::from_utf8(pair[1]).ok().and_then(spec);
                    if let (Some(i), Some(c)) = (index, color) {
                        match self.theme.palette.get_mut(i as usize) {
                            Some(slot) => *slot = c,
                            None => self.extended[i as usize] = Some(c),
                        }
                    }
                }
            }
            "10" => self.theme.fg = spec(text(1)).unwrap_or(self.theme.fg),
            "11" => {
                if let Some(c) = spec(text(1)) {
                    self.set_background(c);
                }
            }
            "12" => self.cursor_color = spec(text(1)).or(self.cursor_color),
            "104" if params.len() == 1 => {
                self.theme.palette = self.initial.palette;
                self.extended.fill(None);
            }
            "110" => self.theme.fg = self.initial.fg,
            "111" => self.set_background(self.initial.bg),
            "112" => self.cursor_color = None,
            _ => {}
        }
    }

    fn set_background(&mut self, c: Rgb) {
        self.theme.bg = c;
        self.theme.dark =
            299 * u32::from(c.0) + 587 * u32::from(c.1) + 114 * u32::from(c.2) < 128_000;
    }
}

impl vte::Perform for Grid {
    fn print(&mut self, c: char) {
        self.put(c);
    }

    fn execute(&mut self, byte: u8) {
        match byte {
            0x08 => self.move_to(self.cursor.col.saturating_sub(1), self.cursor.row),
            b'\t' => self.move_to((self.cursor.col / 8 + 1) * 8, self.cursor.row),
            b'\n' | 0x0b | 0x0c => {
                self.wrap = false;
                self.line_feed();
            }
            b'\r' => self.move_to(0, self.cursor.row),
            _ => {}
        }
    }

    fn osc_dispatch(&mut self, params: &[&[u8]], _bell: bool) {
        if !params.is_empty() {
            self.osc(params);
        }
    }

    fn csi_dispatch(
        &mut self,
        params: &vte::Params,
        intermediates: &[u8],
        ignore: bool,
        action: char,
    ) {
        if ignore {
            return;
        }
        let first = params.iter().next().map_or(0, |p| p[0]) as usize;
        let second = params.iter().nth(1).map_or(0, |p| p[0]) as usize;
        let n = first.max(1);
        let (col, row) = (self.cursor.col, self.cursor.row);
        match (intermediates, action) {
            ([], 'm') => self.sgr(params),
            ([], 'A') => self.move_to(col, row.saturating_sub(n)),
            ([], 'B' | 'e') => self.move_to(col, row + n),
            ([], 'C' | 'a') => self.move_to(col + n, row),
            ([], 'D') => self.move_to(col.saturating_sub(n), row),
            ([], 'E') => self.move_to(0, row + n),
            ([], 'F') => self.move_to(0, row.saturating_sub(n)),
            ([], 'G' | '`') => self.move_to(n - 1, row),
            ([], 'd') => self.move_to(col, n - 1),
            ([], 'H' | 'f') => self.move_to(second.max(1) - 1, n - 1),
            ([], 'J') => {
                let at = row * self.cols + col;
                match first {
                    0 => self.erase(at, self.cells.len()),
                    1 => self.erase(0, at + 1),
                    2 | 3 => self.erase(0, self.cells.len()),
                    _ => {}
                }
            }
            ([], 'K') => {
                let start = row * self.cols;
                match first {
                    0 => self.erase(start + col, start + self.cols),
                    1 => self.erase(start, start + col + 1),
                    2 => self.erase(start, start + self.cols),
                    _ => {}
                }
            }
            ([], 'X') => {
                let start = row * self.cols;
                self.erase(start + col, start + (col + n).min(self.cols));
            }
            ([], 's') => self.saved = (col, row, self.style),
            ([], 'u') => {
                let (col, row, style) = self.saved;
                self.move_to(col, row);
                self.style = style;
            }
            ([b'?'], 'h' | 'l') => {
                let on = action == 'h';
                for p in params {
                    match p[0] {
                        7 => self.autowrap = on,
                        25 => self.cursor.visible = on,
                        _ => {}
                    }
                }
            }
            ([b' '], 'q') => {
                self.cursor.shape = match first {
                    3 | 4 => CursorShape::Underline,
                    5 | 6 => CursorShape::Bar,
                    _ => CursorShape::Block,
                }
            }
            _ => {}
        }
    }

    fn esc_dispatch(&mut self, intermediates: &[u8], _ignore: bool, byte: u8) {
        match (intermediates, byte) {
            ([], b'7') => self.saved = (self.cursor.col, self.cursor.row, self.style),
            ([], b'8') => {
                let (col, row, style) = self.saved;
                self.move_to(col, row);
                self.style = style;
            }
            ([], b'D') => self.line_feed(),
            ([], b'E') => {
                self.move_to(0, self.cursor.row);
                self.line_feed();
            }
            ([], b'c') => *self = Grid::new(self.cols, self.rows, self.initial.clone()),
            _ => {}
        }
    }
}

/// The colour after a 38, 48 or 58: `5;n`, `2;r;g;b`, or with colons
/// `2:space:r:g:b` too.
fn extended(p: &[u16], colons: bool) -> Option<Color> {
    let byte = |n: &u16| u8::try_from(*n).ok();
    match p {
        [5, n, ..] => Some(Color::Indexed(byte(n)?)),
        [2, _, r, g, b, ..] if colons => Some(Color::Rgb(byte(r)?, byte(g)?, byte(b)?)),
        [2, r, g, b, ..] => Some(Color::Rgb(byte(r)?, byte(g)?, byte(b)?)),
        _ => None,
    }
}

/// An X11 colour: `#rrggbb`, or `rgb:` and one to four hex digits a channel.
fn spec(s: &str) -> Option<Rgb> {
    if !s.is_ascii() {
        return None;
    }
    let channel = |h: &str| -> Option<u8> {
        if h.is_empty() || h.len() > 4 {
            return None;
        }
        let max = (1u32 << (4 * h.len())) - 1;
        Some(((u32::from_str_radix(h, 16).ok()? * 255 + max / 2) / max) as u8)
    };
    if let Some(h) = s.strip_prefix('#') {
        if h.len() != 6 {
            return None;
        }
        return Some(Rgb(
            channel(&h[..2])?,
            channel(&h[2..4])?,
            channel(&h[4..])?,
        ));
    }
    let mut parts = s.strip_prefix("rgb:")?.split('/');
    let rgb = Rgb(
        channel(parts.next()?)?,
        channel(parts.next()?)?,
        channel(parts.next()?)?,
    );
    parts.next().is_none().then_some(rgb)
}

fn regional(c: char) -> bool {
    ('\u{1f1e6}'..='\u{1f1ff}').contains(&c)
}

/// Whether `c` continues the grapheme cluster `text`.
fn continues(text: &str, c: char) -> bool {
    if c.is_ascii() {
        return false;
    }
    let mut both = String::with_capacity(text.len() + 4);
    both.push_str(text);
    both.push(c);
    let mut cursor = GraphemeCursor::new(text.len(), both.len(), true);
    cursor.is_boundary(&both, 0).is_ok_and(|boundary| !boundary)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid(cols: usize, rows: usize, bytes: &str) -> Grid {
        let mut g = Grid::new(cols, rows, Theme::default());
        vte::Parser::new().advance(&mut g, bytes.as_bytes());
        g
    }

    fn row(g: &Grid, y: usize) -> String {
        (0..g.cols)
            .filter(|x| !g.cell(*x, y).tail)
            .map(|x| match g.cell(x, y).text.as_str() {
                "" => " ",
                t => t,
            })
            .collect()
    }

    #[test]
    fn a_full_row_then_a_move_does_not_wrap() {
        let g = grid(4, 2, "\x1b[1;1Habcd\x1b[0m\x1b[2;1Hefgh");
        assert_eq!((row(&g, 0), row(&g, 1)), ("abcd".into(), "efgh".into()));
        assert_eq!(g.scrolled, 0);
    }

    #[test]
    fn styles() {
        let g = grid(
            3,
            1,
            "\x1b[0;1;4:3;38;2;1;2;3;48;5;9;58:2::4:5:6mx\x1b[0;38:5:200my",
        );
        let s = g.cell(0, 0).style;
        assert!(s.bold);
        assert_eq!(s.underline, Underline::Curly);
        assert_eq!(s.fg, Color::Rgb(1, 2, 3));
        assert_eq!(s.bg, Color::Indexed(9));
        assert_eq!(s.ul, Color::Rgb(4, 5, 6));
        assert_eq!(
            g.cell(1, 0).style,
            Style {
                fg: Color::Indexed(200),
                ..Style::default()
            }
        );
    }

    #[test]
    fn clusters_take_the_cells_a_terminal_gives_them() {
        let g = grid(12, 1, "e\u{301}👨‍👩‍👧🇺🇸✔\u{fe0f}好x");
        assert_eq!(g.cell(0, 0).text, "e\u{301}");
        assert_eq!(g.cell(1, 0).text, "👨‍👩‍👧");
        assert_eq!(g.cell(3, 0).text, "🇺🇸");
        assert_eq!(g.cell(5, 0).text, "✔\u{fe0f}");
        assert_eq!(g.cell(7, 0).text, "好");
        assert_eq!(g.cell(9, 0).text, "x");
        assert!(g.cell(2, 0).tail && g.cell(4, 0).tail && g.cell(6, 0).tail);
    }

    #[test]
    fn overwriting_half_a_wide_cell_blanks_the_other() {
        let g = grid(4, 1, "好\x1b[1;2Hx");
        assert_eq!(row(&g, 0), " x  ");
    }

    #[test]
    fn colours_from_osc() {
        let g = grid(
            1,
            1,
            "\x1b]11;rgb:20/21/2222\x1b\\\x1b]4;1;#010203;200;rgb:f/0/0\x07",
        );
        assert_eq!(g.theme.bg, Rgb(0x20, 0x21, 0x22));
        assert_eq!(g.theme.palette[1], Rgb(1, 2, 3));
        assert_eq!(g.indexed(200), Rgb(255, 0, 0));
        assert_eq!(spec("rgb:123456789/0/0"), None);
    }
}
