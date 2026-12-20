//! Paints a grid's cells into pixels.

use crate::sprites::{self, Piece};
use crate::text::{CellSize, Run, Text};
use crate::vt::{Cell, Color, CursorShape, Grid, Style, Underline};
use hotty_blitz::Rgb;
use std::collections::HashMap;
use vello_cpu::color::{AlphaColor, Srgb};
use vello_cpu::kurbo::{Affine, BezPath, Rect, Stroke};
use vello_cpu::{Glyph, Pixmap, RenderContext, Resources};

/// How much of a faint cell's text shows.
const FAINT: f32 = 0.5;

/// Glyphs that are drawn together: of one font, size and colour.
#[derive(PartialEq, Eq, Hash)]
struct Batch {
    font: (u64, u32),
    size: u32,
    skew: Option<u64>,
    coords: Vec<i16>,
    color: [u8; 4],
}

pub struct Painter {
    pub text: Text,
    resources: Resources,
}

impl Painter {
    pub fn new() -> Painter {
        Painter {
            text: Text::new(),
            resources: Resources::new(),
        }
    }

    /// The grid's cells and cursor over a transparent ground: where a cell
    /// has the default background, what is under it shows.
    pub fn cells(&mut self, grid: &Grid, cell: &CellSize) -> Pixmap {
        let width = grid.cols as u32 * cell.w;
        let height = grid.rows as u32 * cell.h;
        let mut ctx = RenderContext::new(width as u16, height as u16);
        let mut batches: HashMap<Batch, (Run, Vec<Glyph>)> = HashMap::new();

        for row in 0..grid.rows {
            for col in 0..grid.cols {
                if let Some(bg) = look(grid, col, row).bg {
                    ctx.set_paint(opaque(bg));
                    ctx.fill_rect(&area(col, row, 1, cell));
                }
            }
        }
        for row in 0..grid.rows {
            for col in 0..grid.cols {
                let c = grid.cell(col, row);
                let look = look(grid, col, row);
                if !c.style.invisible && !c.tail && !c.text.is_empty() && c.text != " " {
                    self.glyphs(&mut ctx, &mut batches, grid, (col, row), look.fg, cell);
                }
                if !c.style.invisible {
                    decorate(&mut ctx, grid, &c.style, (col, row), look.fg, cell);
                }
            }
        }
        for (batch, (run, glyphs)) in batches {
            let [r, g, b, a] = batch.color;
            ctx.set_paint(AlphaColor::<Srgb>::from_rgba8(r, g, b, a));
            let mut b = ctx
                .glyph_run(&mut self.resources, &run.font)
                .font_size(run.size)
                .hint(false)
                .normalized_coords(&run.coords);
            if let Some(skew) = run.skew {
                b = b.glyph_transform(Affine::skew(skew, 0.0));
            }
            // A glyph that cannot be drawn leaves its cell blank.
            let _ = b.fill_glyphs(glyphs.into_iter());
        }
        line_cursor(&mut ctx, grid, cell);

        let mut out = Pixmap::new(width as u16, height as u16);
        ctx.flush();
        ctx.render(&mut out, &mut self.resources);
        out
    }

    /// Draws one cell's text: a sprite at once, glyphs into their batch.
    fn glyphs(
        &mut self,
        ctx: &mut RenderContext,
        batches: &mut HashMap<Batch, (Run, Vec<Glyph>)>,
        grid: &Grid,
        (col, row): (usize, usize),
        color: AlphaColor<Srgb>,
        cell: &CellSize,
    ) {
        let c = grid.cell(col, row);
        let (x, y) = ((col as u32 * cell.w) as f32, (row as u32 * cell.h) as f32);
        let mut chars = c.text.chars();
        if let (Some(ch), None) = (chars.next(), chars.next())
            && let Some(pieces) = sprites::sprite(
                ch,
                sprites::Cell {
                    w: f64::from(cell.w),
                    h: f64::from(cell.h),
                    light: f64::from(cell.line),
                },
            )
        {
            ctx.set_paint(color);
            ctx.set_transform(Affine::translate((f64::from(x), f64::from(y))));
            for piece in pieces {
                match piece {
                    Piece::Rect(r) => ctx.fill_rect(&r),
                    Piece::Fill(p) => ctx.fill_path(&p),
                    Piece::Stroke(p, s) => {
                        // A diagonal or a join is cut at the cell's edge.
                        ctx.push_clip_rect(&area(0, 0, 1, cell));
                        ctx.set_stroke(s);
                        ctx.stroke_path(&p);
                        ctx.pop_clip();
                    }
                    Piece::Shade(r, alpha) => {
                        ctx.set_paint(color.multiply_alpha(alpha));
                        ctx.fill_rect(&r);
                        ctx.set_paint(color);
                    }
                }
            }
            ctx.reset_transform();
            return;
        }

        let shaped = self
            .text
            .shape(&c.text, c.style.bold, c.style.italic, cell.font_size);
        let own = if c.wide { 2 } else { 1 };
        // An icon wider than its cell spreads over a blank one after it.
        let next = col + own;
        let spread = own == 1
            && c.text.chars().all(private)
            && next < grid.cols
            && blank(grid.cell(next, row));
        let room = ((own + usize::from(spread)) as u32 * cell.w) as f32;
        let cells = (own as u32 * cell.w) as f32;
        let fit = if shaped.advance > room + 0.5 {
            room / shaped.advance
        } else {
            1.0
        };
        let advance = shaped.advance * fit;
        let inset = if advance <= cells {
            (cells - advance) / 2.0
        } else {
            0.0
        };
        // Shrunk, a glyph keeps its middle where it was.
        let up = cell.font_size * 0.35 * (1.0 - fit);
        for run in &shaped.runs {
            let batch = Batch {
                font: (run.font.data.id(), run.font.index),
                size: (run.size * fit).to_bits(),
                skew: run.skew.map(f64::to_bits),
                coords: run.coords.clone(),
                color: color.to_rgba8().to_u8_array(),
            };
            let (_, glyphs) = batches.entry(batch).or_insert_with(|| {
                let run = Run {
                    font: run.font.clone(),
                    size: run.size * fit,
                    skew: run.skew,
                    coords: run.coords.clone(),
                    glyphs: Vec::new(),
                };
                (run, Vec::new())
            });
            glyphs.extend(run.glyphs.iter().map(|g| Glyph {
                id: g.id,
                x: x + inset + g.x * fit,
                y: y + cell.baseline - up + g.y * fit,
            }));
        }
    }
}

/// What a cell is drawn in: the text's colour, and the background unless it
/// is the default.
struct Look {
    fg: AlphaColor<Srgb>,
    bg: Option<Rgb>,
}

fn look(grid: &Grid, col: usize, row: usize) -> Look {
    let s = &grid.cell(col, row).style;
    let mut fg = grid.rgb(s.fg).unwrap_or(grid.theme.fg);
    let mut bg = grid.rgb(s.bg);
    if s.inverse {
        (fg, bg) = (bg.unwrap_or(grid.theme.bg), Some(fg));
    }
    if under_block_cursor(grid, col, row) {
        return Look {
            fg: opaque(bg.unwrap_or(grid.theme.bg)),
            bg: Some(cursor_color(grid)),
        };
    }
    let fg = opaque(fg);
    Look {
        fg: if s.faint {
            fg.multiply_alpha(FAINT)
        } else {
            fg
        },
        bg,
    }
}

fn under_block_cursor(grid: &Grid, col: usize, row: usize) -> bool {
    let c = &grid.cursor;
    if !c.visible || c.shape != CursorShape::Block || c.row != row {
        return false;
    }
    // Either half of a wide cell is the whole of it.
    let on = |col: usize| {
        col == c.col
            || grid.cell(col, row).wide && col + 1 == c.col
            || grid.cell(col, row).tail && col == c.col + 1
    };
    on(col)
}

fn cursor_color(grid: &Grid) -> Rgb {
    grid.cursor_color.unwrap_or(grid.theme.fg)
}

/// A cursor that is a bar or an underline, over the text.
fn line_cursor(ctx: &mut RenderContext, grid: &Grid, cell: &CellSize) {
    let c = &grid.cursor;
    if !c.visible {
        return;
    }
    let wide = grid.cell(c.col, c.row).wide;
    let r = area(c.col, c.row, if wide { 2 } else { 1 }, cell);
    let thick = f64::from(cell.line) + 1.0;
    let r = match c.shape {
        CursorShape::Block => return,
        CursorShape::Bar => Rect::new(r.x0, r.y0, r.x0 + thick, r.y1),
        CursorShape::Underline => Rect::new(r.x0, r.y1 - thick, r.x1, r.y1),
    };
    ctx.set_paint(opaque(cursor_color(grid)));
    ctx.fill_rect(&r);
}

/// The lines under, through and over a cell.
fn decorate(
    ctx: &mut RenderContext,
    grid: &Grid,
    s: &Style,
    (col, row): (usize, usize),
    fg: AlphaColor<Srgb>,
    cell: &CellSize,
) {
    let r = area(col, row, 1, cell);
    let line = f64::from(cell.line);
    let bar = |top: f64| Rect::new(r.x0, r.y0 + top, r.x1, r.y0 + top + line);
    if s.strike {
        ctx.set_paint(fg);
        ctx.fill_rect(&bar(f64::from(cell.strike)));
    }
    if s.overline {
        ctx.set_paint(fg);
        ctx.fill_rect(&bar(0.0));
    }
    if s.underline == Underline::None {
        return;
    }
    ctx.set_paint(match s.ul {
        Color::Default => fg,
        c => opaque(grid.rgb(c).unwrap_or(grid.theme.fg)),
    });
    let top = f64::from(cell.underline);
    let last = f64::from(cell.h) - line;
    match s.underline {
        Underline::None => {}
        Underline::Single => ctx.fill_rect(&bar(top)),
        Underline::Double => {
            let top = top.min(last - 2.0 * line);
            ctx.fill_rect(&bar(top));
            ctx.fill_rect(&bar(top + 2.0 * line));
        }
        Underline::Dotted | Underline::Dashed => {
            let step = if s.underline == Underline::Dotted {
                2.0 * line
            } else {
                f64::from(cell.w) / 2.0
            };
            let on = if s.underline == Underline::Dotted {
                line
            } else {
                (step * 0.6).round()
            };
            let mut x = r.x0;
            while x < r.x1 {
                let b = bar(top);
                let x0 = x.round();
                ctx.fill_rect(&Rect::new(x0, b.y0, (x0 + on).min(r.x1), b.y1));
                x += step;
            }
        }
        Underline::Curly => {
            // One wave a cell, so that it goes on in the next.
            let amp = (line * 1.5).min(f64::from(cell.h) / 10.0);
            let y = r.y0 + top.min(last - amp) + line / 2.0;
            let quarter = r.width() / 4.0;
            let mut p = BezPath::new();
            p.move_to((r.x0, y));
            p.quad_to((r.x0 + quarter, y - 2.0 * amp), (r.x0 + 2.0 * quarter, y));
            p.quad_to((r.x0 + 3.0 * quarter, y + 2.0 * amp), (r.x1, y));
            ctx.set_stroke(Stroke::new(line));
            ctx.stroke_path(&p);
        }
    }
}

fn area(col: usize, row: usize, cols: usize, cell: &CellSize) -> Rect {
    let (x, y) = (col as u32 * cell.w, row as u32 * cell.h);
    Rect::new(
        f64::from(x),
        f64::from(y),
        f64::from(x + cols as u32 * cell.w),
        f64::from(y + cell.h),
    )
}

fn opaque(c: Rgb) -> AlphaColor<Srgb> {
    AlphaColor::from_rgb8(c.0, c.1, c.2)
}

fn private(c: char) -> bool {
    matches!(c as u32, 0xe000..=0xf8ff | 0xf0000..=0xffffd | 0x100000..=0x10fffd)
}

fn blank(c: &Cell) -> bool {
    !c.tail && (c.text.is_empty() || c.text == " ")
}
