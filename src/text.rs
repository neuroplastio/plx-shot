//! Text: the fonts hotty-blitz ships, and each cell's glyphs, shaped once
//! and kept.

use parley::{
    FontContext, FontData, FontFamily, FontFamilyName, FontStyle, FontWeight, GenericFamily,
    LayoutContext, PositionedLayoutItem, StyleProperty,
};
use std::borrow::Cow;
use std::collections::HashMap;
use std::rc::Rc;
use vello_cpu::Glyph;

/// The shaped clusters kept before all are dropped and shaped anew.
const MAX_KEPT: usize = 8192;

/// Glyphs of one font, from the cluster's left edge and baseline.
pub struct Run {
    pub font: FontData,
    pub size: f32,
    /// A slant the font has no face for, as a horizontal skew.
    pub skew: Option<f64>,
    pub coords: Vec<i16>,
    pub glyphs: Vec<Glyph>,
}

pub struct Shaped {
    pub runs: Vec<Run>,
    pub advance: f32,
}

/// The cell a font size gives, in pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CellSize {
    pub w: u32,
    pub h: u32,
    /// The baseline, from the cell's top.
    pub baseline: f32,
    pub font_size: f32,
    /// A light line's thickness.
    pub line: u32,
    /// The underline's top, from the cell's top.
    pub underline: f32,
    /// The strikethrough's top, from the cell's top.
    pub strike: f32,
}

#[derive(PartialEq, Eq, Hash)]
struct Key {
    text: String,
    bold: bool,
    italic: bool,
    size: u32,
}

pub struct Text {
    fonts: FontContext,
    layouts: LayoutContext<()>,
    kept: HashMap<Key, Rc<Shaped>>,
}

impl Text {
    pub fn new() -> Text {
        Text {
            fonts: hotty_blitz::fonts::context(),
            layouts: LayoutContext::new(),
            kept: HashMap::new(),
        }
    }

    /// The glyphs of one cell's text.
    pub fn shape(&mut self, text: &str, bold: bool, italic: bool, size: f32) -> Rc<Shaped> {
        let key = Key {
            text: text.to_owned(),
            bold,
            italic,
            size: size.to_bits(),
        };
        if let Some(s) = self.kept.get(&key) {
            return s.clone();
        }
        let layout = self.layout(text, bold, italic, size);
        let mut shaped = Shaped {
            runs: Vec::new(),
            advance: 0.0,
        };
        for line in layout.lines() {
            for item in line.items() {
                let PositionedLayoutItem::GlyphRun(run) = item else {
                    continue;
                };
                let baseline = run.baseline();
                let font = run.run();
                shaped.advance = shaped.advance.max(run.offset() + run.advance());
                shaped.runs.push(Run {
                    font: font.font().clone(),
                    size: font.font_size(),
                    skew: font
                        .synthesis()
                        .skew()
                        .map(|deg| -f64::from(deg.to_radians().tan())),
                    coords: font
                        .normalized_coords()
                        .iter()
                        .map(|c| c.to_bits())
                        .collect(),
                    glyphs: run
                        .positioned_glyphs()
                        .map(|g| Glyph {
                            id: g.id,
                            x: g.x,
                            y: g.y - baseline,
                        })
                        .collect(),
                });
            }
        }
        if self.kept.len() >= MAX_KEPT {
            self.kept.clear();
        }
        let shaped = Rc::new(shaped);
        self.kept.insert(key, shaped.clone());
        shaped
    }

    /// The cell of a font of `size` pixels an em.
    pub fn cell(&mut self, size: f32) -> CellSize {
        let layout = self.layout("M", false, false, size);
        let run = layout
            .lines()
            .flat_map(|l| l.items())
            .find_map(|i| match i {
                PositionedLayoutItem::GlyphRun(r) => Some(r),
                PositionedLayoutItem::InlineBox(_) => None,
            })
            .expect("the font has an M");
        let m = run.run().font_metrics();
        let natural = m.ascent + m.descent + m.leading;
        let h = natural.ceil().max(1.0);
        let baseline = ((h - natural) / 2.0 + m.leading / 2.0 + m.ascent).round();
        let line = m.underline_size.ceil().max(1.0);
        CellSize {
            w: run.advance().round().max(1.0) as u32,
            h: h as u32,
            baseline,
            font_size: size,
            line: line as u32,
            underline: (baseline - m.underline_offset).round().min(h - line),
            strike: (baseline - m.strikethrough_offset).round(),
        }
    }

    fn layout(&mut self, text: &str, bold: bool, italic: bool, size: f32) -> parley::Layout<()> {
        let mut b = self
            .layouts
            .ranged_builder(&mut self.fonts, text, 1.0, false);
        let families = [
            FontFamilyName::named(hotty_blitz::fonts::FAMILY),
            FontFamilyName::Generic(GenericFamily::Monospace),
            FontFamilyName::named(hotty_blitz::fonts::EMOJI),
        ];
        b.push_default(StyleProperty::FontFamily(FontFamily::List(Cow::Borrowed(
            &families,
        ))));
        b.push_default(StyleProperty::FontSize(size));
        if bold {
            b.push_default(StyleProperty::FontWeight(FontWeight::BOLD));
        }
        if italic {
            b.push_default(StyleProperty::FontStyle(FontStyle::Italic));
        }
        let mut layout = b.build(text);
        layout.break_all_lines(None);
        layout
    }
}
