//! A frame into a picture.
//!
//! A frame is the bytes that draw a pane on a terminal that has none of it:
//! its cells as VT, then the hotty commands that make its surfaces, each
//! placed at the cursor. The cells go to a grid, the commands to a hotty
//! host, and the picture is both: the backdrops, the cells, then the
//! surfaces.

use crate::paint::Painter;
use crate::text::CellSize;
use crate::vt::Grid;
use hotty::host::{Output, Seq, Splitter};
use hotty_blitz::{Config, Effect, Frame, Host, Metrics, Rgb, Theme, Window};
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// The font's size at scale 1, in pixels: 11 points.
const FONT_SIZE: f32 = 11.0 * 96.0 / 72.0;

pub const MIN_SCALE: f32 = 0.5;
pub const MAX_SCALE: f32 = 4.0;

/// The most cells along a side of a frame, and the most pixels of a
/// picture's side and of the whole of it.
const MAX_CELLS: usize = 2000;
const MAX_SIDE: u32 = 16_384;
const MAX_PIXELS: u64 = 100_000_000;

/// The most surfaces placed in one picture.
const MAX_PLACED: usize = 1024;

/// How long a picture waits for a surface that is still changing: one that
/// decodes an image, or plays an animation to its end.
const SETTLE: Duration = Duration::from_millis(400);

/// A picture: opaque RGB.
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub rgb: Vec<u8>,
}

impl Picture {
    pub fn png(&self) -> Result<Vec<u8>, String> {
        let mut out = Vec::new();
        let mut e = png::Encoder::new(&mut out, self.width, self.height);
        e.set_color(png::ColorType::Rgb);
        e.set_depth(png::BitDepth::Eight);
        let mut w = e.write_header().map_err(|e| e.to_string())?;
        w.write_image_data(&self.rgb).map_err(|e| e.to_string())?;
        w.finish().map_err(|e| e.to_string())?;
        Ok(out)
    }
}

struct Placement {
    col: usize,
    /// The row, and the lines scrolled off when it was placed there.
    row: usize,
    scrolled: usize,
    window: Window,
    z: i16,
    created: u32,
    backdrop: bool,
}

/// Draws frames. One kept between pictures keeps its fonts and glyphs.
pub struct Shooter {
    painter: Painter,
    cells: HashMap<u32, CellSize>,
}

impl Shooter {
    pub fn new() -> Shooter {
        Shooter {
            painter: Painter::new(),
            cells: HashMap::new(),
        }
    }

    /// The picture of a frame of `cols`×`rows` cells.
    pub fn shoot(
        &mut self,
        cols: usize,
        rows: usize,
        frame: &[u8],
        scale: f32,
    ) -> Result<Picture, String> {
        if !(MIN_SCALE..=MAX_SCALE).contains(&scale) {
            return Err(format!("the scale is {MIN_SCALE} to {MAX_SCALE}"));
        }
        if cols == 0 || rows == 0 || cols > MAX_CELLS || rows > MAX_CELLS {
            return Err(format!("no picture of {cols}×{rows} cells"));
        }
        let cell = match self.cells.get(&scale.to_bits()) {
            Some(c) => *c,
            None => {
                let c = self.painter.text.cell(FONT_SIZE * scale);
                self.cells.insert(scale.to_bits(), c);
                c
            }
        };
        let (width, height) = (cols as u32 * cell.w, rows as u32 * cell.h);
        if width > MAX_SIDE
            || height > MAX_SIDE
            || u64::from(width) * u64::from(height) > MAX_PIXELS
        {
            return Err(format!(
                "a picture of {width}×{height} pixels is too large: try a smaller scale"
            ));
        }

        let mut screen = Screen::new(cols, rows, &cell, scale);
        screen.feed(frame);
        let frames = screen.surfaces();
        let grid = &screen.grid;

        let bg = grid.theme.bg;
        let mut rgb = Vec::with_capacity(width as usize * height as usize * 3);
        for _ in 0..width as usize * height as usize {
            rgb.extend_from_slice(&[bg.0, bg.1, bg.2]);
        }
        let mut out = Picture { width, height, rgb };

        let mut placed: Vec<(&String, &Placement)> = screen.placed.iter().collect();
        placed.sort_by_key(|(_, p)| (p.z, p.created));
        for (name, p) in placed.iter().filter(|(_, p)| p.backdrop) {
            if let Some(f) = frames.get(*name) {
                lay(&mut out, f, p, grid, &cell);
            }
        }
        let cells = self.painter.cells(grid, &cell);
        over(
            &mut out,
            cells.data_as_u8_slice(),
            width,
            (0, 0),
            (0, 0),
            (width, height),
        );
        for (name, p) in placed.iter().filter(|(_, p)| !p.backdrop) {
            if let Some(f) = frames.get(*name) {
                lay(&mut out, f, p, grid, &cell);
            }
        }
        Ok(out)
    }
}

impl Default for Shooter {
    fn default() -> Self {
        Shooter::new()
    }
}

/// A surface's pixels, premultiplied RGBA.
struct Pixels {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

/// The terminal a frame is drawn on.
struct Screen {
    grid: Grid,
    parser: vte::Parser,
    host: Host,
    config: Config,
    placed: HashMap<String, Placement>,
}

impl Screen {
    fn new(cols: usize, rows: usize, cell: &CellSize, scale: f32) -> Screen {
        let config = Config {
            metrics: Metrics {
                cell_w: cell.w,
                cell_h: cell.h,
                scale,
            },
            theme: theme(),
            font_family: hotty_blitz::fonts::FAMILY.to_owned(),
            font_size: Some(FONT_SIZE),
            ..Config::default()
        };
        let mut host = Host::new(config.clone());
        host.set_backdrops(true);
        // A picture is of where an animation ends, not of its first frame.
        host.set_reduced_motion(true);
        Screen {
            grid: Grid::new(cols, rows, config.theme.clone()),
            parser: vte::Parser::new(),
            host,
            config,
            placed: HashMap::new(),
        }
    }

    fn feed(&mut self, frame: &[u8]) {
        let mut splitter = Splitter::with_max(hotty_blitz::MAX_COMMAND_BYTES);
        splitter.feed(frame, &mut |out| match out {
            Output::Bytes(b) => self.parser.advance(&mut self.grid, b),
            Output::Seq(seq, raw) => {
                self.parser.advance(&mut self.grid, raw);
                if seq == Seq::Reset {
                    self.host.reset();
                    self.placed.clear();
                }
            }
            Output::Command(m) => self.command(&m),
            Output::Invalid(_) => {}
        });
    }

    fn command(&mut self, m: &hotty::Message) {
        self.sync_theme();
        for e in self.host.handle(m) {
            match e {
                Effect::Place {
                    surface,
                    window,
                    z,
                    created,
                    move_cursor,
                    backdrop,
                    ..
                } => {
                    let (col, row) = (self.grid.cursor.col, self.grid.cursor.row);
                    if self.placed.len() < MAX_PLACED || self.placed.contains_key(&surface) {
                        self.placed.insert(
                            surface,
                            Placement {
                                col,
                                row,
                                scrolled: self.grid.scrolled,
                                window,
                                z,
                                created,
                                backdrop,
                            },
                        );
                    }
                    if move_cursor {
                        // The line after the surface, as a program left it.
                        let to = row + usize::from(window.h);
                        for _ in row..to {
                            self.parser.advance(&mut self.grid, b"\n");
                        }
                        let at = self.grid.cursor.row;
                        self.grid.place_cursor(0, at);
                    }
                }
                Effect::Hide { surface } | Effect::Delete { surface } => {
                    self.placed.remove(&surface);
                }
                _ => {}
            }
        }
    }

    /// Tells the host the colours the frame set.
    fn sync_theme(&mut self) {
        if self.config.theme != self.grid.theme {
            self.config.theme = self.grid.theme.clone();
            self.host.set_config(self.config.clone());
        }
    }

    /// The placed surfaces' pixels, once they stand still.
    fn surfaces(&mut self) -> HashMap<String, Pixels> {
        let mut out = HashMap::new();
        if self.placed.is_empty() {
            return out;
        }
        self.sync_theme();
        let until = Instant::now() + SETTLE;
        loop {
            let placed = &self.placed;
            self.host.render_dirty(&mut |name, f: &Frame, _| {
                if placed.contains_key(name) {
                    out.insert(
                        name.to_owned(),
                        Pixels {
                            width: f.width,
                            height: f.height,
                            rgba: f.rgba.clone(),
                        },
                    );
                }
            });
            let now = Instant::now();
            match self.host.next_frame() {
                Some(t) if t < until && now < until => {
                    std::thread::sleep(
                        t.saturating_duration_since(now)
                            .max(Duration::from_millis(4)),
                    );
                }
                _ if self.host.has_dirty() && now < until => {
                    std::thread::sleep(Duration::from_millis(4));
                }
                _ => return out,
            }
        }
    }
}

/// Lays the part of a surface its placement shows over the picture.
fn lay(out: &mut Picture, f: &Pixels, p: &Placement, grid: &Grid, cell: &CellSize) {
    let gone = grid.scrolled - p.scrolled;
    let w = &p.window;
    let x = p.col as i64 * i64::from(cell.w);
    let y = (p.row as i64 - gone as i64) * i64::from(cell.h);
    let from = (u32::from(w.x) * cell.w, u32::from(w.y) * cell.h);
    if from.0 >= f.width || from.1 >= f.height {
        return;
    }
    let size = (
        (u32::from(w.w) * cell.w).min(f.width - from.0),
        (u32::from(w.h) * cell.h).min(f.height - from.1),
    );
    over(out, &f.rgba, f.width, (x, y), from, size);
}

/// Composites `size` pixels of a premultiplied RGBA image `stride` pixels
/// wide, from `from` in it, over the picture at `at`.
fn over(
    out: &mut Picture,
    rgba: &[u8],
    stride: u32,
    at: (i64, i64),
    from: (u32, u32),
    size: (u32, u32),
) {
    for row in 0..size.1 {
        let y = at.1 + i64::from(row);
        if y < 0 || y >= i64::from(out.height) {
            continue;
        }
        // The columns that fall on the picture.
        let skip = (-at.0).clamp(0, i64::from(size.0)) as u32;
        let end = (i64::from(out.width) - at.0).clamp(0, i64::from(size.0)) as u32;
        if skip >= end {
            continue;
        }
        let src = ((from.1 + row) as usize * stride as usize + (from.0 + skip) as usize) * 4;
        let dst = (y as usize * out.width as usize + (at.0 + i64::from(skip)) as usize) * 3;
        let n = (end - skip) as usize;
        let (Some(src), Some(dst)) = (
            rgba.get(src..src + n * 4),
            out.rgb.get_mut(dst..dst + n * 3),
        ) else {
            continue;
        };
        for (s, d) in src
            .as_chunks::<4>()
            .0
            .iter()
            .zip(dst.as_chunks_mut::<3>().0)
        {
            let keep = 255 - u32::from(s[3]);
            for c in 0..3 {
                d[c] = (u32::from(s[c]) + (u32::from(d[c]) * keep + 127) / 255).min(255) as u8;
            }
        }
    }
}

/// The colours a frame that sets none is drawn in.
fn theme() -> Theme {
    const PALETTE: [(u8, u8, u8); 16] = [
        (0x1d, 0x1f, 0x21),
        (0xcc, 0x66, 0x66),
        (0xb5, 0xbd, 0x68),
        (0xf0, 0xc6, 0x74),
        (0x81, 0xa2, 0xbe),
        (0xb2, 0x94, 0xbb),
        (0x8a, 0xbe, 0xb7),
        (0xc5, 0xc8, 0xc6),
        (0x66, 0x66, 0x66),
        (0xd5, 0x4e, 0x53),
        (0xb9, 0xca, 0x4a),
        (0xe7, 0xc5, 0x47),
        (0x7a, 0xa6, 0xda),
        (0xc3, 0x97, 0xd8),
        (0x70, 0xc0, 0xb1),
        (0xea, 0xea, 0xea),
    ];
    Theme {
        fg: Rgb(0xff, 0xff, 0xff),
        bg: Rgb(0x28, 0x2c, 0x34),
        palette: PALETTE.map(|(r, g, b)| Rgb(r, g, b)),
        dark: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A picture at scale 1, read by cells.
    struct Shot {
        p: Picture,
        cols: u32,
        rows: u32,
    }

    fn shoot(cols: usize, rows: usize, frame: &[u8]) -> Shot {
        Shot {
            p: Shooter::new().shoot(cols, rows, frame, 1.0).unwrap(),
            cols: cols as u32,
            rows: rows as u32,
        }
    }

    impl Shot {
        /// The pixel in the middle of a cell.
        fn middle(&self, col: u32, row: u32) -> [u8; 3] {
            let (w, h) = (self.p.width / self.cols, self.p.height / self.rows);
            self.px(col * w + w / 2, row * h + h / 2)
        }

        fn px(&self, x: u32, y: u32) -> [u8; 3] {
            let at = ((y * self.p.width + x) * 3) as usize;
            self.p.rgb[at..at + 3].try_into().unwrap()
        }

        /// Whether any of the cell's pixels differs from `ground`.
        fn inked(&self, col: u32, row: u32, ground: [u8; 3]) -> bool {
            let (w, h) = (self.p.width / self.cols, self.p.height / self.rows);
            (0..w * h).any(|i| self.px(col * w + i % w, row * h + i / w) != ground)
        }
    }

    const GROUND: [u8; 3] = [0x20, 0x20, 0x20];

    #[test]
    fn cells() {
        let s = shoot(72, 18, include_bytes!("../tests/fixtures/cells.vt"));
        assert!(s.inked(0, 0, GROUND), "text");
        assert!(!s.inked(39, 0, GROUND), "invisible text");
        assert_eq!(s.middle(2, 2), [0xcc, 0x66, 0x66], "a palette colour");
        assert_eq!(s.middle(0, 4), [0, 80, 255], "a direct colour");
        assert_eq!(s.middle(7, 12), [255, 255, 255], "a full block");
        assert!(s.inked(6, 14, GROUND), "an emoji");
        assert!(!s.inked(71, 17, GROUND), "past the text");
    }

    #[test]
    fn a_block_cursor_inverts_its_cell() {
        let s = shoot(3, 1, b"\x1b]11;#202020\x1b\\a\x1b[1;2H\x1b[2 q");
        assert_eq!(s.middle(1, 0), [255, 255, 255]);
        assert_eq!(s.middle(2, 0), GROUND);
        let hidden = shoot(3, 1, b"\x1b]11;#202020\x1b\\a\x1b[?25l");
        assert_eq!(hidden.middle(1, 0), GROUND);
    }

    #[test]
    fn surfaces() {
        let s = shoot(60, 20, include_bytes!("../tests/fixtures/surfaces.vt"));
        assert_eq!(s.middle(26, 7), [0x22, 0x33, 0x44], "a document");
        assert!(s.inked(5, 4, [0x22, 0x33, 0x44]), "what fades in");
        assert_eq!(s.middle(31, 1), [0, 90, 200], "an image");
        assert_eq!(s.middle(50, 2), [0, 255, 0], "a window on a surface");
        assert_eq!(s.middle(11, 13), [0, 0x88, 0x66], "the higher of two");
        assert_eq!(s.middle(20, 13), [0x88, 0, 0x88], "the lower of two");
        let left = s.middle(30, 16);
        let right = s.middle(55, 16);
        assert!(left[2] < right[2] && left[0] == 0, "a backdrop");
        assert_eq!(s.middle(54, 14), [0xcc, 0x66, 0x66], "a cell over it");
        assert!(s.inked(33, 14, s.middle(32, 14)), "text over it");
    }

    #[test]
    fn a_surface_past_the_edge_is_cut() {
        let doc =
            |name: &str| hotty::doc(name, "<style>:root{background:#f00}</style>x").to_string();
        let place = hotty::place(
            "a",
            &hotty::Placement {
                keep_cursor: true,
                ..hotty::Placement::new(10, 5)
            },
        )
        .to_string();
        let frame = format!("\x1b[2;3H{}{place}", doc("a"));
        let s = shoot(4, 3, frame.as_bytes());
        assert_eq!(s.middle(3, 2), [255, 0, 0]);
        assert_eq!(s.p.rgb.len(), (s.p.width * s.p.height * 3) as usize);
    }

    #[test]
    fn what_cannot_be_drawn_is_refused() {
        let mut s = Shooter::new();
        assert!(s.shoot(0, 5, b"", 1.0).is_err());
        assert!(s.shoot(5, 100_000, b"", 1.0).is_err());
        assert!(s.shoot(2000, 2000, b"", 1.0).is_err());
        assert!(s.shoot(5, 5, b"", f32::NAN).is_err());
    }

    /// Bytes that are no frame draw something, or are refused; they do not
    /// panic.
    #[test]
    fn noise() {
        let mut seed = 7u32;
        let mut s = Shooter::new();
        let parts: [&[u8]; 12] = [
            b"\x1b[",
            b"9999",
            b";",
            b"H",
            b"m",
            b"\x1b]4;",
            b"38:2",
            "好".as_bytes(),
            "\u{1f1fa}".as_bytes(),
            b"\n",
            b"\x1b[?",
            b"\x1b]7279;a=place:s=x:c=3:r=2\x1b\\",
        ];
        for _ in 0..40 {
            let mut frame = Vec::new();
            for _ in 0..200 {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                match seed >> 16 & 3 {
                    0 => frame.push((seed >> 24) as u8),
                    _ => frame.extend_from_slice(parts[(seed >> 20) as usize % parts.len()]),
                }
            }
            s.shoot(1 + (seed >> 28) as usize, 3, &frame, 0.5).unwrap();
        }
    }
}
