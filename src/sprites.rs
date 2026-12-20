//! The characters drawn from the cell's own geometry and not from a font,
//! so that they join across cells: box drawing, blocks, sextants, braille
//! and Powerline's separators.

use vello_cpu::kurbo::{BezPath, Circle, Point, Rect, Shape, Stroke};

/// One piece of a sprite, in pixels from the cell's top left corner.
pub enum Piece {
    Rect(Rect),
    /// A rectangle in the text's colour at this opacity.
    Shade(Rect, f32),
    Fill(BezPath),
    Stroke(BezPath, Stroke),
}

/// The cell a sprite is drawn in.
#[derive(Clone, Copy)]
pub struct Cell {
    pub w: f64,
    pub h: f64,
    /// A light line's thickness, a whole number of pixels.
    pub light: f64,
}

/// What draws `c`, or `None` when a font does.
pub fn sprite(c: char, cell: Cell) -> Option<Vec<Piece>> {
    let mut out = Vec::new();
    match c as u32 {
        0x2500..=0x257f => lines(c as u32, cell, &mut out),
        0x2580..=0x259f => blocks(c as u32, cell, &mut out),
        n @ 0x2800..=0x28ff => braille(n - 0x2800, cell, &mut out),
        n @ 0x1fb00..=0x1fb3b => sextant(n - 0x1fb00 + 1, cell, &mut out),
        n @ 0xe0b0..=0xe0bf => powerline(n, cell, &mut out),
        _ => return None,
    }
    Some(out)
}

#[derive(Clone, Copy, PartialEq)]
enum Line {
    None,
    Light,
    Heavy,
    Double,
}

/// The four arms of each character from U+2500, as up, right, down and
/// left: `.` none, `l` light, `h` heavy, `d` double. An empty entry is a
/// dash, an arc or a diagonal.
#[rustfmt::skip]
const ARMS: [&str; 128] = [
    ".l.l", ".h.h", "l.l.", "h.h.", "", "", "", "", "", "", "", "", ".ll.", ".hl.", ".lh.", ".hh.",
    "..ll", "..lh", "..hl", "..hh", "ll..", "lh..", "hl..", "hh..",
    "l..l", "l..h", "h..l", "h..h", "lll.", "lhl.", "hll.", "llh.",
    "hlh.", "hhl.", "lhh.", "hhh.", "l.ll", "l.lh", "h.ll", "l.hl",
    "h.hl", "h.lh", "l.hh", "h.hh", ".lll", ".llh", ".hll", ".hlh",
    ".lhl", ".lhh", ".hhl", ".hhh", "ll.l", "ll.h", "lh.l", "lh.h",
    "hl.l", "hl.h", "hh.l", "hh.h", "llll", "lllh", "lhll", "lhlh",
    "hlll", "llhl", "hlhl", "hllh", "hhll", "llhh", "lhhl", "hhlh",
    "lhhh", "hlhh", "hhhl", "hhhh", "", "", "", "",
    ".d.d", "d.d.", ".dl.", ".ld.", ".dd.", "..ld", "..dl", "..dd",
    "ld..", "dl..", "dd..", "l..d", "d..l", "d..d", "ldl.", "dld.",
    "ddd.", "l.ld", "d.dl", "d.dd", ".dld", ".ldl", ".ddd", "ld.d",
    "dl.l", "dd.d", "ldld", "dldl", "dddd", "", "", "",
    "", "", "", "", "...l", "l...", ".l..", "..l.",
    "...h", "h...", ".h..", "..h.", ".h.l", "l.h.", ".l.h", "h.l.",
];

fn lines(n: u32, cell: Cell, out: &mut Vec<Piece>) {
    let Cell { w, h, light } = cell;
    match n {
        0x2504 | 0x2505 | 0x2508 | 0x2509 | 0x254c | 0x254d => {
            let count = dashes(n);
            dash(cell, count, n % 2 == 1, true, out);
        }
        0x2506 | 0x2507 | 0x250a | 0x250b | 0x254e | 0x254f => {
            let count = dashes(n);
            dash(cell, count, n % 2 == 1, false, out);
        }
        0x256d..=0x2570 => arc(n, cell, out),
        0x2571..=0x2573 => {
            let mut path = BezPath::new();
            if n != 0x2572 {
                path.move_to((w, 0.0));
                path.line_to((0.0, h));
            }
            if n != 0x2571 {
                path.move_to((0.0, 0.0));
                path.line_to((w, h));
            }
            out.push(Piece::Stroke(path, Stroke::new(light)));
        }
        _ => {
            let arms: Vec<Line> = ARMS[(n - 0x2500) as usize]
                .chars()
                .map(|c| match c {
                    'l' => Line::Light,
                    'h' => Line::Heavy,
                    'd' => Line::Double,
                    _ => Line::None,
                })
                .collect();
            if let [up, right, down, left] = arms[..] {
                arm_rects(up, right, down, left, cell, out);
            }
        }
    }
}

fn dashes(n: u32) -> u32 {
    match n {
        0x2504..=0x2507 => 3,
        0x2508..=0x250b => 4,
        _ => 2,
    }
}

/// Dashes along the middle of the cell, half a gap at either end so that
/// they go on evenly in the next cell.
fn dash(cell: Cell, count: u32, heavy: bool, horizontal: bool, out: &mut Vec<Piece>) {
    let thick = if heavy { cell.light * 2.0 } else { cell.light };
    let (long, across) = if horizontal {
        (cell.w, cell.h)
    } else {
        (cell.h, cell.w)
    };
    let from = ((across - thick) / 2.0).floor();
    let step = long / f64::from(count);
    let gap = (step / 3.0).round().max(1.0);
    for i in 0..count {
        let a = (f64::from(i) * step + gap / 2.0).floor();
        let b = (f64::from(i + 1) * step - gap / 2.0).floor().max(a + 1.0);
        out.push(Piece::Rect(if horizontal {
            Rect::new(a, from, b, from + thick)
        } else {
            Rect::new(from, a, from + thick, b)
        }));
    }
}

fn arc(n: u32, cell: Cell, out: &mut Vec<Piece>) {
    let Cell { w, h, light } = cell;
    // The middles of the light lines the arc joins.
    let x = ((w - light) / 2.0).floor() + light / 2.0;
    let y = ((h - light) / 2.0).floor() + light / 2.0;
    let (right, down) = match n {
        0x256d => (true, true),
        0x256e => (false, true),
        0x256f => (false, false),
        _ => (true, false),
    };
    let sx = if right { 1.0 } else { -1.0 };
    let sy = if down { 1.0 } else { -1.0 };
    let r = x.min(y).min(w - x).min(h - y);
    // A circle's quarter, as a cubic.
    let k = r * 0.447_715;
    let mut path = BezPath::new();
    path.move_to((x, if down { h } else { 0.0 }));
    path.line_to((x, y + sy * r));
    path.curve_to((x, y + sy * k), (x + sx * k, y), (x + sx * r, y));
    path.line_to((if right { w } else { 0.0 }, y));
    out.push(Piece::Stroke(path, Stroke::new(light)));
}

/// A line's thickness across an axis `long` cells wide: where it starts and
/// ends, its two halves' outer edges for a double one.
struct Axis {
    light: (f64, f64),
    heavy: (f64, f64),
    double: (f64, f64),
}

impl Axis {
    fn new(across: f64, light: f64) -> Axis {
        let l = ((across - light) / 2.0).floor();
        let h = ((across - 2.0 * light) / 2.0).floor();
        Axis {
            light: (l, l + light),
            heavy: (h, h + 2.0 * light),
            double: (l - light, l + 2.0 * light),
        }
    }

    fn of(&self, line: Line) -> (f64, f64) {
        match line {
            Line::Heavy => self.heavy,
            Line::Double => self.double,
            _ => self.light,
        }
    }
}

fn arm_rects(up: Line, right: Line, down: Line, left: Line, cell: Cell, out: &mut Vec<Piece>) {
    let Cell { w, h, light } = cell;
    let row = Axis::new(h, light);
    let col = Axis::new(w, light);

    // How far an arm reaches past the middle, to meet what crosses it:
    // `a` and `b` are the arms across it, `on` the one going on past it.
    // The result is the far edge of the crossing line when the arm must
    // cover the corner, else its near edge.
    let reach = |axis: &Axis, a: Line, b: Line, arm: Line, on: Line, far_is_end: bool| -> f64 {
        let pick = |(start, end): (f64, f64), far: bool| {
            if far == far_is_end { end } else { start }
        };
        if a == Line::Heavy || b == Line::Heavy {
            pick(axis.heavy, true)
        } else if a != b || arm == on {
            let line = if a == Line::Double || b == Line::Double {
                Line::Double
            } else {
                Line::Light
            };
            pick(axis.of(line), true)
        } else if a == Line::None {
            pick(axis.light, true)
        } else {
            pick(axis.light, false)
        }
    };
    let up_end = reach(&row, left, right, up, down, true);
    let down_start = reach(&row, left, right, down, up, false);
    let left_end = reach(&col, up, down, left, right, true);
    let right_start = reach(&col, up, down, right, left, false);

    let mut rect = |x0: f64, y0: f64, x1: f64, y1: f64| {
        out.push(Piece::Rect(Rect::new(x0, y0, x1, y1)));
    };
    let double = |line: Line, inner: f64, plain: f64| {
        if line == Line::Double { inner } else { plain }
    };
    match up {
        Line::None => {}
        Line::Double => {
            let (a, b) = (
                double(left, row.light.0, up_end),
                double(right, row.light.0, up_end),
            );
            rect(col.double.0, 0.0, col.light.0, a);
            rect(col.light.1, 0.0, col.double.1, b);
        }
        line => rect(col.of(line).0, 0.0, col.of(line).1, up_end),
    }
    match down {
        Line::None => {}
        Line::Double => {
            let (a, b) = (
                double(left, row.light.1, down_start),
                double(right, row.light.1, down_start),
            );
            rect(col.double.0, a, col.light.0, h);
            rect(col.light.1, b, col.double.1, h);
        }
        line => rect(col.of(line).0, down_start, col.of(line).1, h),
    }
    match left {
        Line::None => {}
        Line::Double => {
            let (a, b) = (
                double(up, col.light.0, left_end),
                double(down, col.light.0, left_end),
            );
            rect(0.0, row.double.0, a, row.light.0);
            rect(0.0, row.light.1, b, row.double.1);
        }
        line => rect(0.0, row.of(line).0, left_end, row.of(line).1),
    }
    match right {
        Line::None => {}
        Line::Double => {
            let (a, b) = (
                double(up, col.light.1, right_start),
                double(down, col.light.1, right_start),
            );
            rect(a, row.double.0, w, row.light.0);
            rect(b, row.light.1, w, row.double.1);
        }
        line => rect(right_start, row.of(line).0, w, row.of(line).1),
    }
}

fn blocks(n: u32, cell: Cell, out: &mut Vec<Piece>) {
    let Cell { w, h, .. } = cell;
    let part = |of: f64, eighths: u32| (of * f64::from(eighths) / 8.0).round().max(1.0);
    let whole = Rect::new(0.0, 0.0, w, h);
    let (mx, my) = ((w / 2.0).round(), (h / 2.0).round());
    match n {
        0x2580 => out.push(Piece::Rect(Rect::new(0.0, 0.0, w, my))),
        0x2581..=0x2588 => out.push(Piece::Rect(Rect::new(0.0, h - part(h, n - 0x2580), w, h))),
        0x2589..=0x258f => out.push(Piece::Rect(Rect::new(0.0, 0.0, part(w, 0x2590 - n), h))),
        0x2590 => out.push(Piece::Rect(Rect::new(mx, 0.0, w, h))),
        0x2591..=0x2593 => out.push(Piece::Shade(whole, (n - 0x2590) as f32 / 4.0)),
        0x2594 => out.push(Piece::Rect(Rect::new(0.0, 0.0, w, part(h, 1)))),
        0x2595 => out.push(Piece::Rect(Rect::new(w - part(w, 1), 0.0, w, h))),
        _ => {
            // Upper left, upper right, lower left, lower right.
            const QUADRANTS: [u8; 10] = [4, 8, 1, 13, 9, 7, 11, 2, 6, 14];
            let quarters = QUADRANTS[(n - 0x2596) as usize];
            let areas = [
                Rect::new(0.0, 0.0, mx, my),
                Rect::new(mx, 0.0, w, my),
                Rect::new(0.0, my, mx, h),
                Rect::new(mx, my, w, h),
            ];
            for (i, r) in areas.into_iter().enumerate() {
                if quarters & (1 << i) != 0 {
                    out.push(Piece::Rect(r));
                }
            }
        }
    }
}

fn sextant(n: u32, cell: Cell, out: &mut Vec<Piece>) {
    // The block leaves out the patterns that are half blocks already.
    let mut bits = n;
    if bits >= 0x15 {
        bits += 1;
    }
    if bits >= 0x2a {
        bits += 1;
    }
    let x = [0.0, (cell.w / 2.0).round(), cell.w];
    let y = [
        0.0,
        (cell.h / 3.0).round(),
        (cell.h * 2.0 / 3.0).round(),
        cell.h,
    ];
    for i in 0..6 {
        if bits & (1 << i) != 0 {
            let (c, r) = (i % 2, i / 2);
            out.push(Piece::Rect(Rect::new(x[c], y[r], x[c + 1], y[r + 1])));
        }
    }
}

fn braille(bits: u32, cell: Cell, out: &mut Vec<Piece>) {
    const DOTS: [(u32, u32); 8] = [
        (0, 0),
        (0, 1),
        (0, 2),
        (1, 0),
        (1, 1),
        (1, 2),
        (0, 3),
        (1, 3),
    ];
    let r = (cell.w / 8.0).max(0.75);
    for (i, (c, row)) in DOTS.into_iter().enumerate() {
        if bits & (1 << i) != 0 {
            let at = Point::new(
                cell.w * (0.25 + 0.5 * f64::from(c)),
                cell.h * (0.125 + 0.25 * f64::from(row)),
            );
            out.push(Piece::Fill(Circle::new(at, r).to_path(0.1)));
        }
    }
}

fn powerline(n: u32, cell: Cell, out: &mut Vec<Piece>) {
    let Cell { w, h, light } = cell;
    let mid = h / 2.0;
    let fill = |points: &[(f64, f64)]| {
        let mut p = BezPath::new();
        p.move_to(points[0]);
        for &to in &points[1..] {
            p.line_to(to);
        }
        p.close_path();
        Piece::Fill(p)
    };
    let stroke = |points: &[(f64, f64)]| {
        let mut p = BezPath::new();
        p.move_to(points[0]);
        for &to in &points[1..] {
            p.line_to(to);
        }
        Piece::Stroke(p, Stroke::new(light))
    };
    // Half an ellipse bulging to `tip` from the side `base`.
    let half = |base: f64, tip: f64| {
        let k = 0.552_285;
        let dx = tip - base;
        let mut p = BezPath::new();
        p.move_to((base, 0.0));
        p.curve_to((base + dx * k, 0.0), (tip, mid - mid * k), (tip, mid));
        p.curve_to((tip, mid + mid * k), (base + dx * k, h), (base, h));
        p
    };
    out.push(match n {
        0xe0b0 => fill(&[(0.0, 0.0), (w, mid), (0.0, h)]),
        0xe0b1 => stroke(&[(0.0, 0.0), (w, mid), (0.0, h)]),
        0xe0b2 => fill(&[(w, 0.0), (0.0, mid), (w, h)]),
        0xe0b3 => stroke(&[(w, 0.0), (0.0, mid), (w, h)]),
        0xe0b4 => Piece::Fill(half(0.0, w)),
        0xe0b5 => Piece::Stroke(half(0.0, w), Stroke::new(light)),
        0xe0b6 => Piece::Fill(half(w, 0.0)),
        0xe0b7 => Piece::Stroke(half(w, 0.0), Stroke::new(light)),
        0xe0b8 => fill(&[(0.0, 0.0), (w, h), (0.0, h)]),
        0xe0ba => fill(&[(w, 0.0), (w, h), (0.0, h)]),
        0xe0bc => fill(&[(0.0, 0.0), (w, 0.0), (0.0, h)]),
        0xe0be => fill(&[(0.0, 0.0), (w, 0.0), (w, h)]),
        0xe0b9 | 0xe0bf => stroke(&[(0.0, 0.0), (w, h)]),
        _ => stroke(&[(w, 0.0), (0.0, h)]),
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const CELL: Cell = Cell {
        w: 9.0,
        h: 19.0,
        light: 1.0,
    };

    /// The cell's pixels a sprite's rectangles cover.
    fn covered(c: char) -> Vec<String> {
        let mut px = vec![vec![b'.'; CELL.w as usize]; CELL.h as usize];
        for piece in sprite(c, CELL).unwrap() {
            let Piece::Rect(r) = piece else { panic!() };
            for row in &mut px[r.y0 as usize..r.y1 as usize] {
                row[r.x0 as usize..r.x1 as usize].fill(b'#');
            }
        }
        px.into_iter()
            .map(|r| String::from_utf8(r).unwrap())
            .collect()
    }

    #[test]
    fn every_box_character_is_drawn() {
        for c in '\u{2500}'..='\u{259f}' {
            assert!(!sprite(c, CELL).unwrap().is_empty(), "{c}");
        }
        assert!(sprite('a', CELL).is_none());
    }

    #[test]
    fn a_corner_joins_its_lines() {
        let px = covered('┌');
        assert_eq!(px[8], ".........");
        assert_eq!(px[9], "....#####");
        assert_eq!(px[10], "....#....");
        let px = covered('╔');
        assert_eq!(px[8], "...######");
        assert_eq!(px[9], "...#.....");
        assert_eq!(px[10], "...#.####");
        assert_eq!(px[11], "...#.#...");
        let px = covered('╬');
        assert_eq!(px[8], "####.####");
        assert_eq!(px[9], ".........");
    }

    #[test]
    fn quadrants_and_sextants() {
        let px = covered('▟');
        assert_eq!((&px[0][..], &px[18][..]), (".....####", "#########"));
        let px = covered('\u{1fb00}');
        assert_eq!((&px[0][..], &px[18][..]), ("#####....", "........."));
        // The last of the block: everything but the upper left.
        let px = covered('\u{1fb3b}');
        assert_eq!((&px[0][..], &px[18][..]), (".....####", "#########"));
    }
}
