//! `dotlessi` derived from `i` (milestone 2.6): the `í` of the latin
//! profiles takes its accent on an `i` without its dot.

use forma_geometry::bbox;
use forma_model::{Font, MasterId, Path};

use crate::errors::ToolError;

/// The contours of `i` in `master` without its dot: the topmost separate
/// contour whose bottom is above `x_height − 2 % of the em`. `None` when
/// there is no `i`, it is built from components, or it has no such contour
/// to drop (or nothing would be left): then `dotlessi` needs a design.
///
/// # Errors
///
/// `NOT_FOUND` when the master is not in the font.
pub(crate) fn dotless_i(font: &Font, master: MasterId) -> Result<Option<Vec<Path>>, ToolError> {
    let metrics = &font
        .masters
        .iter()
        .find(|candidate| candidate.id == master)
        .ok_or_else(|| ToolError::not_found(format!("not found: master '{master}'")))?
        .metrics;
    let Some(layer) = font.glyph_by_name("i").and_then(|i| i.layers.get(&master)) else {
        return Ok(None);
    };
    if !layer.components.is_empty() || layer.paths.len() < 2 {
        return Ok(None);
    }
    let floor = metrics.x_height - 0.02 * f64::from(font.units_per_em);
    let dot = layer
        .paths
        .iter()
        .enumerate()
        .filter_map(|(index, path)| bbox(std::slice::from_ref(path)).map(|rect| (index, rect)))
        .filter(|(_, rect)| rect.y0 > floor)
        .max_by(|(_, a), (_, b)| a.y1.total_cmp(&b.y1))
        .map(|(index, _)| index);
    Ok(dot.map(|dot| {
        layer
            .paths
            .iter()
            .enumerate()
            .filter(|(index, _)| *index != dot)
            .map(|(_, path)| path.clone())
            .collect()
    }))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use forma_geometry::{CoordinateSystem, paths_from_svg};
    use forma_model::{Font, Glyph, GlyphId, Layer};

    use super::dotless_i;

    fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> String {
        format!("M{x0} {y0} L{x1} {y0} L{x1} {y1} L{x0} {y1} Z")
    }

    /// A font (x-height 500) whose `i` is drawn from `svg`.
    fn font_with_i(svg: &str) -> Font {
        let mut font = Font::new("Dotless", 1000);
        let master = font.default_master().id;
        let paths = paths_from_svg(svg, CoordinateSystem::Font).expect("svg");
        let id = GlyphId::new();
        let glyph = Glyph {
            id,
            name: "i".into(),
            unicodes: vec![0x69],
            export: true,
            layers: [(
                master,
                Layer {
                    anchors: Vec::new(),
                    advance_width: 200.0,
                    paths,
                    components: Vec::new(),
                },
            )]
            .into_iter()
            .collect(),
            provenance: None,
        };
        font.glyph_order.push(id);
        Arc::make_mut(&mut font.glyphs).insert(id, Arc::new(glyph));
        font
    }

    #[test]
    fn dotless_i_drops_the_dot() {
        let stem = rect(50.0, 0.0, 150.0, 500.0);
        let font = font_with_i(&format!("{stem} {}", rect(50.0, 600.0, 150.0, 700.0)));
        let master = font.default_master().id;
        let paths = dotless_i(&font, master)
            .expect("master")
            .expect("a dot to drop");
        assert_eq!(paths.len(), 1);
        let kept = forma_geometry::bbox(&paths).expect("ink");
        assert!((kept.y1 - 500.0).abs() < 1e-9, "{kept:?}");
    }

    #[test]
    fn dotless_i_without_a_separate_dot_is_none() {
        // One contour, or a second one that is not above the x-height.
        for svg in [
            rect(50.0, 0.0, 150.0, 700.0),
            format!(
                "{} {}",
                rect(50.0, 0.0, 150.0, 500.0),
                rect(50.0, 200.0, 150.0, 300.0)
            ),
        ] {
            let font = font_with_i(&svg);
            let master = font.default_master().id;
            assert_eq!(dotless_i(&font, master).expect("master"), None, "{svg}");
        }
        let font = Font::new("No i", 1000);
        assert_eq!(
            dotless_i(&font, font.default_master().id).expect("master"),
            None
        );
    }
}
