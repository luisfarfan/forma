//! Text line previews.

use std::collections::HashMap;

use forma_model::{Font, Glyph, GlyphId, MasterId};
use vello_cpu::kurbo::{Affine, BezPath, Point};

use crate::draw::{
    BLACK, Canvas, check_scale, check_size, degenerate, flat_paths, metrics_of, outline,
};
use crate::{MAX_TEXT_WIDTH, RenderError, ShapedGlyph};

/// The blank space at each end of the line, as a fraction of its height.
const SIDE_MARGIN: f64 = 0.1;

/// The advance of a space the font has no glyph for, as a fraction of the
/// units per em (rounded): the width of the `space` glyph the export
/// preflight adds (`forma-compile`), so the preview shows the gap the font
/// will have.
const BLANK_SPACE_RATIO: f64 = 0.25;

/// The characters drawn as a blank advance when the font has no glyph for
/// them: the space and the no-break space.
const BLANK_CHARS: [char; 2] = [' ', '\u{a0}'];

/// The most characters laid out. Glyphs without advance (or none at all, for
/// empty glyphs) never fill the 2048 px width, so this bounds the work done
/// for very long text.
const MAX_LAID_OUT_CHARS: usize = 4096;

/// A glyph ready to draw: its outline in font units and its advance.
struct Placed {
    /// `None` for the synthetic missing-character box, which never kerns.
    id: Option<GlyphId>,
    path: BezPath,
    advance: f64,
}

/// Renders a line of text as a PNG: black on opaque white.
///
/// `height` is the image height in pixels, which the vertical extent from the
/// default master's descender to its ascender fills exactly. Characters are
/// mapped to glyphs through the glyphs' Unicode values (the model's cmap) and
/// spaced by the advances of the default master. A space (U+0020) or a
/// no-break space (U+00A0) without a glyph (or whose glyph has no layer in
/// the default master) is a blank `round(units_per_em / 4)` wide, the width
/// of the `space` glyph that the export adds. Any other character without a
/// glyph (or whose glyph has no layer in the default master) is drawn as the
/// `.notdef` glyph when the font has one, and otherwise as a hollow box
/// `units_per_em / 2` wide. The width is the sum of the advances plus a
/// margin of 10% of the height at each end, capped at 2048 px: whatever does
/// not fit is clipped, not an error. At most 4096 characters are laid out.
///
/// If the default master's ascender and descender are unusable (not finite,
/// or the ascender is not above the descender), proportional metrics are used
/// instead: ascender 80% and descender -20% of the units per em.
///
/// Components are expanded. Consecutive glyphs are spaced by the font's
/// kerning in the default master (`Kerning::effective`), scaled like the
/// advances; the missing-character box and the blank space take no kerning.
///
/// # Errors
///
/// * [`RenderError::InvalidSize`] if `height` is outside `16..=1024`;
/// * [`RenderError::InvalidText`] if `text` is empty;
/// * [`RenderError::Geometry`] if a contour of a used glyph cannot be
///   converted to a curve, or if the line cannot be framed ("degenerate
///   framing": 0 units per em, or a descender-to-ascender extent that is
///   zero, overflows, or maps `height` to fewer than 1e-6 or more than 1e6
///   pixels per font unit).
pub fn text_png(font: &Font, text: &str, height: u32) -> Result<Vec<u8>, RenderError> {
    let height_px = check_size(height)?;
    let line = layout(font, text, height)?;
    let width = line.width_px()?;
    let mut canvas = Canvas::new(width, height_px);
    line.draw(&mut canvas, 0.0);
    canvas.finish()
}

/// The tallest image [`text_png_wrapped`] produces, in pixels; lines that
/// do not fit are left out (and counted in [`WrappedText::lines_dropped`]).
pub const MAX_WRAPPED_HEIGHT: u32 = 4096;

/// Text rendered in several lines.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WrappedText {
    /// The PNG.
    pub png: Vec<u8>,
    /// The lines drawn.
    pub lines: u32,
    /// The lines left out because the image would be taller than
    /// [`MAX_WRAPPED_HEIGHT`].
    pub lines_dropped: u32,
}

/// Renders text like [`text_png`], but wraps it at spaces into several
/// lines (each `height` pixels tall) instead of clipping it at 2048 px, so
/// that nothing is cut off. A word wider than a whole line is clipped like
/// in [`text_png`]. Explicit line breaks (`\n`) start a new line. At most
/// [`MAX_WRAPPED_HEIGHT`] pixels of lines are drawn; the result says how
/// many were left out.
///
/// # Errors
///
/// As [`text_png`].
pub fn text_png_wrapped(font: &Font, text: &str, height: u32) -> Result<WrappedText, RenderError> {
    let height_px = check_size(height)?;
    if text.is_empty() {
        return Err(RenderError::InvalidText);
    }
    let max_width = f64::from(MAX_TEXT_WIDTH);
    let mut lines: Vec<Line> = Vec::new();
    for paragraph in text.split('\n') {
        let mut current = String::new();
        for word in paragraph.split(' ') {
            let candidate = if current.is_empty() {
                word.to_owned()
            } else {
                format!("{current} {word}")
            };
            if !current.is_empty() && layout(font, &candidate, height)?.pen_end > max_width {
                lines.push(layout(font, &current, height)?);
                current = word.to_owned();
            } else {
                current = candidate;
            }
        }
        lines.push(layout(
            font,
            if current.is_empty() { " " } else { &current },
            height,
        )?);
    }
    let fit = (MAX_WRAPPED_HEIGHT / height).max(1) as usize;
    let dropped = lines.len().saturating_sub(fit);
    lines.truncate(fit);
    let width = lines
        .iter()
        .map(Line::width_px)
        .collect::<Result<Vec<u16>, _>>()?
        .into_iter()
        .max()
        .unwrap_or(1);
    let total =
        u16::try_from(lines.len() as u32 * height).map_err(|_| RenderError::InvalidSize(height))?;
    let mut canvas = Canvas::new(width, total);
    for (k, line) in lines.iter().enumerate() {
        line.draw(&mut canvas, k as f64 * f64::from(height_px));
    }
    Ok(WrappedText {
        png: canvas.finish()?,
        lines: u32::try_from(lines.len()).unwrap_or(u32::MAX),
        lines_dropped: u32::try_from(dropped).unwrap_or(u32::MAX),
    })
}

/// A line of text laid out: the glyphs and where each goes.
struct Line {
    placed: Vec<Placed>,
    /// Which glyph of `placed`, its x and how far it is raised, in pixels.
    items: Vec<(usize, f64, f64)>,
    scale: f64,
    baseline: f64,
    /// The pen position after the last glyph plus the margin, in pixels.
    pen_end: f64,
}

impl Line {
    /// The image width: the laid-out width, clamped to 1..=2048 px.
    fn width_px(&self) -> Result<u16, RenderError> {
        // The epsilon keeps floating-point noise from adding a column; an
        // infinite pen (huge advances) just means "wider than the cap".
        let wanted = (self.pen_end - 1e-9).ceil();
        if wanted.is_nan() {
            return Err(degenerate("the line width is not a number"));
        }
        // Clamped to 1..=2048, so the conversions cannot fail.
        u16::try_from(wanted.clamp(1.0, f64::from(MAX_TEXT_WIDTH)) as u32)
            .map_err(|_| degenerate("the line width does not fit an image"))
    }

    /// Draws the line with its top at `top` pixels.
    fn draw(&self, canvas: &mut Canvas, top: f64) {
        for &(index, x, rise) in &self.items {
            let to_px = Affine::new([
                self.scale,
                0.0,
                0.0,
                -self.scale,
                x,
                top + self.baseline - rise,
            ]);
            canvas.fill(&self.placed[index].path, to_px, BLACK);
        }
    }
}

/// Renders shaped glyphs (from [`shape_binary`](crate::shape_binary)) as a
/// PNG like [`text_png`]: each glyph is drawn with the model's outline in
/// the default master, at the position and with the advance the shaper
/// gave. A name the model lacks is the blank space for `space` and the
/// `.notdef` glyph (or the missing-character box) otherwise.
///
/// # Errors
///
/// As [`text_png`]; `InvalidText` when `glyphs` is empty.
pub fn shaped_text_png(
    font: &Font,
    glyphs: &[ShapedGlyph],
    height: u32,
) -> Result<Vec<u8>, RenderError> {
    let height_px = check_size(height)?;
    if glyphs.is_empty() {
        return Err(RenderError::InvalidText);
    }
    let frame = frame(font, height)?;
    let margin = f64::from(height) * SIDE_MARGIN;
    let max_width = f64::from(MAX_TEXT_WIDTH);
    let mut placed = vec![frame.fallback(font)?];
    let mut index_of: HashMap<&str, usize> = HashMap::new();
    let mut items = Vec::new();
    let mut pen = margin;
    for shaped in glyphs.iter().take(MAX_LAID_OUT_CHARS) {
        if pen >= max_width {
            break;
        }
        let index = match index_of.get(shaped.glyph.as_str()) {
            Some(&index) => index,
            None => {
                let found = match font.glyph_by_name(&shaped.glyph) {
                    Some(glyph) => place(font, glyph, frame.master)?,
                    None => None,
                };
                let index = match found {
                    Some(p) => {
                        placed.push(p);
                        placed.len() - 1
                    }
                    None if shaped.glyph == "space" => {
                        placed.push(Placed {
                            id: None,
                            path: BezPath::new(),
                            advance: 0.0,
                        });
                        placed.len() - 1
                    }
                    None => 0,
                };
                index_of.insert(&shaped.glyph, index);
                index
            }
        };
        let x = pen + f64::from(shaped.x_offset) * frame.scale;
        items.push((index, x, f64::from(shaped.y_offset) * frame.scale));
        pen += f64::from(shaped.x_advance) * frame.scale;
    }
    let line = Line {
        placed,
        items,
        scale: frame.scale,
        baseline: frame.baseline,
        pen_end: pen + margin,
    };
    let width = line.width_px()?;
    let mut canvas = Canvas::new(width, height_px);
    line.draw(&mut canvas, 0.0);
    canvas.finish()
}

/// How a line of `height` pixels maps font units.
struct Frame {
    master: Option<MasterId>,
    cap_height: f64,
    scale: f64,
    baseline: f64,
}

impl Frame {
    /// The glyph drawn for a missing one: `.notdef`, or a hollow box.
    fn fallback(&self, font: &Font) -> Result<Placed, RenderError> {
        Ok(match font.glyph_by_name(".notdef") {
            Some(glyph) => place(font, glyph, self.master)?,
            None => None,
        }
        .unwrap_or_else(|| missing_box(font, self.cap_height)))
    }
}

/// The frame of a line of `height` pixels (see [`text_png`]).
fn frame(font: &Font, height: u32) -> Result<Frame, RenderError> {
    if font.units_per_em == 0 {
        return Err(degenerate("the font has 0 units per em"));
    }
    let master = font.masters.first().map(|m| m.id);
    let metrics = metrics_of(font, master);
    let span = metrics.ascender - metrics.descender;
    if !(span.is_finite() && span > 0.0) {
        return Err(degenerate(&format!(
            "the extent from descender {} to ascender {} is {span}",
            metrics.descender, metrics.ascender
        )));
    }
    let scale = check_scale(f64::from(height) / span, "the line height")?;
    let baseline = metrics.ascender * scale;
    if !baseline.is_finite() {
        return Err(degenerate("the baseline position is not finite"));
    }
    Ok(Frame {
        master,
        cap_height: metrics.cap_height,
        scale,
        baseline,
    })
}

/// Lays out one line of text (see [`text_png`]).
fn layout(font: &Font, text: &str, height: u32) -> Result<Line, RenderError> {
    check_size(height)?;
    if text.is_empty() {
        return Err(RenderError::InvalidText);
    }

    if font.units_per_em == 0 {
        return Err(degenerate("the font has 0 units per em"));
    }
    let master = font.masters.first().map(|m| m.id);
    let metrics = metrics_of(font, master);
    let span = metrics.ascender - metrics.descender;
    if !(span.is_finite() && span > 0.0) {
        return Err(degenerate(&format!(
            "the extent from descender {} to ascender {} is {span}",
            metrics.descender, metrics.ascender
        )));
    }
    let scale = check_scale(f64::from(height) / span, "the line height")?;
    let baseline = metrics.ascender * scale;
    if !baseline.is_finite() {
        return Err(degenerate("the baseline position is not finite"));
    }
    let margin = f64::from(height) * SIDE_MARGIN;
    let max_width = f64::from(MAX_TEXT_WIDTH);

    let cmap = cmap(font);
    let fallback = match font.glyph_by_name(".notdef") {
        Some(glyph) => place(font, glyph, master)?,
        None => None,
    }
    .unwrap_or_else(|| missing_box(font, metrics.cap_height));

    // `placed[0]` is the fallback and `placed[1]` the blank space; every
    // distinct character is resolved once.
    let blank = Placed {
        id: None,
        path: BezPath::new(),
        advance: (f64::from(font.units_per_em) * BLANK_SPACE_RATIO).round(),
    };
    let mut placed = vec![fallback, blank];
    let mut index_of: HashMap<char, usize> = HashMap::new();
    let mut items: Vec<(usize, f64, f64)> = Vec::new();
    let mut pen = margin;
    let mut previous: Option<usize> = None;
    for ch in text.chars().take(MAX_LAID_OUT_CHARS) {
        if pen >= max_width {
            break;
        }
        let index = match index_of.get(&ch) {
            Some(&index) => index,
            None => {
                let found = match cmap.get(&u32::from(ch)) {
                    Some(glyph) => place(font, glyph, master)?,
                    None => None,
                };
                let missing = usize::from(BLANK_CHARS.contains(&ch));
                let index = found.map_or(missing, |p| {
                    placed.push(p);
                    placed.len() - 1
                });
                index_of.insert(ch, index);
                index
            }
        };
        // Kerning adjusts the gap between consecutive glyphs of the default
        // master; a non-finite value is ignored.
        let pair = (
            previous.and_then(|p| placed[p].id),
            placed[index].id,
            master,
        );
        if let (Some(prev), Some(id), Some(m)) = pair {
            let kern = font.kerning.effective(m, prev, id);
            if kern.is_finite() {
                pen += kern * scale;
            }
        }
        previous = Some(index);
        items.push((index, pen, 0.0));
        pen += placed[index].advance * scale;
    }

    Ok(Line {
        placed,
        items,
        scale,
        baseline,
        pen_end: pen + margin,
    })
}

/// Maps code points to the first glyph (in glyph order) that encodes them.
fn cmap(font: &Font) -> HashMap<u32, &Glyph> {
    let ordered = font
        .glyph_order
        .iter()
        .filter_map(|id| font.glyphs.get(id))
        .chain(font.glyphs.values());
    let mut cmap = HashMap::new();
    for glyph in ordered {
        for &code_point in &glyph.unicodes {
            cmap.entry(code_point).or_insert(&**glyph);
        }
    }
    cmap
}

/// The glyph in the default master, or `None` if it has no layer there.
fn place(
    font: &Font,
    glyph: &Glyph,
    master: Option<MasterId>,
) -> Result<Option<Placed>, RenderError> {
    let Some((layer, master)) = master.and_then(|m| Some((glyph.layers.get(&m)?, m))) else {
        return Ok(None);
    };
    let advance = layer.advance_width;
    Ok(Some(Placed {
        id: Some(glyph.id),
        path: outline(&glyph.name, &flat_paths(font, glyph, master)?)?,
        advance: if advance.is_finite() && advance > 0.0 {
            advance
        } else {
            0.0
        },
    }))
}

/// A hollow rectangle `units_per_em / 2` wide: an outer contour
/// counter-clockwise and an inner one clockwise, like a real `.notdef`.
fn missing_box(font: &Font, cap_height: f64) -> Placed {
    let upm = f64::from(font.units_per_em);
    let advance = upm / 2.0;
    let inset = upm * 0.05;
    let top = if cap_height.is_finite() && cap_height > 2.0 * inset {
        cap_height
    } else {
        upm * 0.7
    };

    let mut path = BezPath::new();
    path.move_to(Point::new(inset, 0.0));
    path.line_to(Point::new(advance - inset, 0.0));
    path.line_to(Point::new(advance - inset, top));
    path.line_to(Point::new(inset, top));
    path.close_path();
    path.move_to(Point::new(2.0 * inset, inset));
    path.line_to(Point::new(2.0 * inset, top - inset));
    path.line_to(Point::new(advance - 2.0 * inset, top - inset));
    path.line_to(Point::new(advance - 2.0 * inset, inset));
    path.close_path();
    Placed {
        id: None,
        path,
        advance,
    }
}
