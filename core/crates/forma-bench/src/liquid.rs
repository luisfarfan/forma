//! "Gota Demo": an original unicase alphabet drawn by code for Milestone 3
//! (spec §8, criterion 6). Every letter is a skeleton of our own, stroked
//! with the organic brush and drop terminals; the sheet adds five marks
//! (acute, grave, dieresis, tilde, circumflex) drawn over the capitals'
//! line, two alternates (`A.ss01`, `R.ss01`) and a ligature (`T_T`).
//! No third-party drawing or font is involved.

use kurbo::{BezPath, Point};

use crate::det::{cos, sin};
use crate::organic::{Brush, Skeleton, stroke};
use crate::scene::{Scene, SceneGlyph};

/// The capital height of the sheet, in pixels.
pub const CAP_PX: f64 = 120.0;

/// The rows of the sheet, as `font_from_image` takes them: the marks close
/// the third row (they float over its capitals' line) and the last row
/// holds only the named pieces of [`NAMED`].
pub const LAYOUT: [&str; 4] = [
    "ABCDEFGHI",
    "JKLMNOPQR",
    "STUVWXYZ\u{301}\u{300}\u{308}\u{303}\u{302}",
    "",
];

/// The named pieces of the last row, left to right.
pub const NAMED: [&str; 3] = ["A.ss01", "R.ss01", "T_T"];

/// Samples along an arc.
const ARC_SAMPLES: usize = 48;
/// The space between letters, as a fraction of the cap height.
const GAP: f64 = 0.38;
/// The margin around the sheet, as a fraction of the cap height.
const MARGIN: f64 = 0.6;
/// From one baseline to the next, as a fraction of the cap height.
const PITCH: f64 = 2.0;

/// One stroke of a letter, in the letter's box (`u` right, `v` down, 0 to
/// 1), and whether its ends are drops.
struct Stroke {
    points: Vec<(f64, f64)>,
    closed: bool,
    drops: bool,
}

fn line(points: &[(f64, f64)], drops: bool) -> Stroke {
    Stroke {
        points: points.to_vec(),
        closed: false,
        drops,
    }
}

/// The points of an arc of the ellipse centred at `(cu, cv)` from angle
/// `a0` to `a1` in degrees, counter-clockwise as on paper (0 is right, 90
/// is up).
fn arc(cu: f64, cv: f64, ru: f64, rv: f64, a0: f64, a1: f64) -> Vec<(f64, f64)> {
    (0..=ARC_SAMPLES)
        .map(|i| {
            let a = (a0 + (a1 - a0) * i as f64 / ARC_SAMPLES as f64).to_radians();
            (cu + ru * cos(a), cv - rv * sin(a))
        })
        .collect()
}

fn joined(parts: &[Vec<(f64, f64)>]) -> Vec<(f64, f64)> {
    parts.iter().flatten().copied().collect()
}

/// A dot: a very short stroke whose drops make it round.
fn dot(u: f64, v: f64) -> Stroke {
    line(&[(u, v - 0.02), (u, v + 0.02)], true)
}

/// The strokes and the width (as a fraction of the cap height) of a letter
/// or piece, or `None` for one the sheet does not draw.
#[allow(clippy::too_many_lines)]
fn piece(name: &str) -> Option<(f64, Vec<Stroke>)> {
    let ring = |cu, cv, ru, rv| Stroke {
        points: arc(cu, cv, ru, rv, 0.0, 360.0),
        closed: true,
        drops: false,
    };
    Some(match name {
        "A" => (
            0.78,
            vec![
                line(&[(0.0, 1.0), (0.5, 0.0), (1.0, 1.0)], true),
                line(&[(0.24, 0.64), (0.76, 0.64)], false),
            ],
        ),
        "B" => (
            0.62,
            vec![
                line(&[(0.0, 0.0), (0.0, 1.0)], false),
                line(
                    &joined(&[
                        vec![(0.0, 0.0)],
                        arc(0.55, 0.24, 0.4, 0.24, 90.0, -90.0),
                        vec![(0.0, 0.48)],
                    ]),
                    false,
                ),
                line(
                    &joined(&[
                        vec![(0.0, 0.48)],
                        arc(0.58, 0.74, 0.42, 0.26, 90.0, -90.0),
                        vec![(0.0, 1.0)],
                    ]),
                    false,
                ),
            ],
        ),
        "C" => (
            0.72,
            vec![line(&arc(0.55, 0.5, 0.5, 0.5, 50.0, 310.0), true)],
        ),
        "D" => (
            0.72,
            vec![
                line(&[(0.0, 0.0), (0.0, 1.0)], false),
                line(
                    &joined(&[
                        vec![(0.0, 0.0)],
                        arc(0.45, 0.5, 0.55, 0.5, 90.0, -90.0),
                        vec![(0.0, 1.0)],
                    ]),
                    false,
                ),
            ],
        ),
        "E" => (
            0.6,
            vec![
                line(&[(1.0, 0.0), (0.0, 0.0), (0.0, 1.0), (1.0, 1.0)], true),
                line(&[(0.0, 0.5), (0.8, 0.5)], true),
            ],
        ),
        "F" => (
            0.58,
            vec![
                line(&[(1.0, 0.0), (0.0, 0.0), (0.0, 1.0)], true),
                line(&[(0.0, 0.5), (0.78, 0.5)], true),
            ],
        ),
        "G" => (
            0.76,
            vec![line(
                &joined(&[arc(0.52, 0.5, 0.5, 0.5, 50.0, 360.0), vec![(0.6, 0.5)]]),
                true,
            )],
        ),
        "H" => (
            0.72,
            vec![
                line(&[(0.0, 0.0), (0.0, 1.0)], true),
                line(&[(1.0, 0.0), (1.0, 1.0)], true),
                line(&[(0.0, 0.5), (1.0, 0.5)], false),
            ],
        ),
        "I" => (0.0, vec![line(&[(0.0, 0.0), (0.0, 1.0)], true)]),
        "J" => (
            0.52,
            vec![line(
                &joined(&[vec![(1.0, 0.0)], arc(0.5, 0.72, 0.5, 0.28, 0.0, -170.0)]),
                true,
            )],
        ),
        "K" => (
            0.68,
            vec![
                line(&[(0.0, 0.0), (0.0, 1.0)], true),
                line(&[(1.0, 0.0), (0.04, 0.56)], true),
                line(&[(0.32, 0.38), (1.0, 1.0)], true),
            ],
        ),
        "L" => (
            0.56,
            vec![line(&[(0.0, 0.0), (0.0, 1.0), (1.0, 1.0)], true)],
        ),
        "M" => (
            0.9,
            vec![line(
                &[(0.0, 1.0), (0.0, 0.0), (0.5, 0.62), (1.0, 0.0), (1.0, 1.0)],
                true,
            )],
        ),
        "N" => (
            0.74,
            vec![line(
                &[(0.0, 1.0), (0.0, 0.0), (1.0, 1.0), (1.0, 0.0)],
                true,
            )],
        ),
        "O" => (0.84, vec![ring(0.5, 0.5, 0.5, 0.5)]),
        "P" => (
            0.62,
            vec![line(
                &joined(&[
                    vec![(0.0, 1.0), (0.0, 0.0)],
                    arc(0.55, 0.27, 0.45, 0.27, 90.0, -90.0),
                    vec![(0.0, 0.54)],
                ]),
                true,
            )],
        ),
        "Q" => (
            0.84,
            vec![
                ring(0.5, 0.5, 0.5, 0.5),
                line(&[(0.62, 0.72), (1.05, 1.1)], true),
            ],
        ),
        "R" => (
            0.66,
            vec![
                line(
                    &joined(&[
                        vec![(0.0, 1.0), (0.0, 0.0)],
                        arc(0.55, 0.27, 0.45, 0.27, 90.0, -90.0),
                        vec![(0.0, 0.54)],
                    ]),
                    true,
                ),
                line(&[(0.36, 0.54), (1.0, 1.0)], true),
            ],
        ),
        "S" => (
            0.62,
            vec![line(
                &joined(&[
                    arc(0.5, 0.25, 0.48, 0.25, 30.0, 270.0),
                    arc(0.5, 0.75, 0.48, 0.25, 90.0, -150.0),
                ]),
                true,
            )],
        ),
        "T" => (
            0.7,
            vec![
                line(&[(0.0, 0.0), (1.0, 0.0)], true),
                line(&[(0.5, 0.0), (0.5, 1.0)], true),
            ],
        ),
        "U" => (
            0.72,
            vec![line(
                &joined(&[
                    vec![(0.0, 0.0)],
                    arc(0.5, 0.64, 0.5, 0.36, 180.0, 360.0),
                    vec![(1.0, 0.0)],
                ]),
                true,
            )],
        ),
        "V" => (
            0.76,
            vec![line(&[(0.0, 0.0), (0.5, 1.0), (1.0, 0.0)], true)],
        ),
        "W" => (
            1.04,
            vec![line(
                &[
                    (0.0, 0.0),
                    (0.25, 1.0),
                    (0.5, 0.36),
                    (0.75, 1.0),
                    (1.0, 0.0),
                ],
                true,
            )],
        ),
        "X" => (
            0.72,
            vec![
                line(&[(0.0, 0.0), (1.0, 1.0)], true),
                line(&[(1.0, 0.0), (0.0, 1.0)], true),
            ],
        ),
        "Y" => (
            0.74,
            vec![
                line(&[(0.0, 0.0), (0.5, 0.52), (1.0, 0.0)], true),
                line(&[(0.5, 0.52), (0.5, 1.0)], true),
            ],
        ),
        "Z" => (
            0.66,
            vec![line(
                &[(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)],
                true,
            )],
        ),
        // The marks, in a box a quarter of the cap height tall.
        "acutecomb" => (0.22, vec![line(&[(0.0, 1.0), (1.0, 0.0)], true)]),
        "gravecomb" => (0.22, vec![line(&[(0.0, 0.0), (1.0, 1.0)], true)]),
        "dieresiscomb" => (0.3, vec![dot(0.0, 0.5), dot(1.0, 0.5)]),
        "tildecomb" => (
            0.4,
            vec![line(
                &(0..=ARC_SAMPLES)
                    .map(|i| {
                        let u = i as f64 / ARC_SAMPLES as f64;
                        (u, 0.5 - 0.42 * sin(u * std::f64::consts::TAU))
                    })
                    .collect::<Vec<_>>(),
                true,
            )],
        ),
        "circumflexcomb" => (
            0.34,
            vec![line(&[(0.0, 1.0), (0.5, 0.0), (1.0, 1.0)], true)],
        ),
        // The alternates and the ligature.
        "A.ss01" => (
            0.78,
            vec![
                line(
                    &joined(&[
                        vec![(0.0, 1.0)],
                        arc(0.5, 0.45, 0.5, 0.45, 180.0, 0.0),
                        vec![(1.0, 1.0)],
                    ]),
                    true,
                ),
                line(&[(0.0, 0.6), (1.0, 0.6)], false),
            ],
        ),
        "R.ss01" => (
            0.7,
            vec![
                line(
                    &joined(&[
                        vec![(0.0, 1.0), (0.0, 0.0)],
                        arc(0.5, 0.27, 0.45, 0.27, 90.0, -90.0),
                        vec![(0.0, 0.54)],
                    ]),
                    true,
                ),
                line(&arc(0.36, 1.0, 0.64, 0.46, 90.0, 0.0), true),
            ],
        ),
        "T_T" => (
            1.3,
            vec![
                line(&[(0.0, 0.0), (1.0, 0.0)], true),
                line(&[(0.27, 0.0), (0.27, 1.0)], true),
                line(&[(0.73, 0.0), (0.73, 1.0)], true),
            ],
        ),
        _ => return None,
    })
}

/// The brush of the sheet: a pressure that swells and drop terminals.
fn brush(drops: bool) -> Brush {
    Brush {
        width: CAP_PX * 0.13,
        pressure: 0.22,
        pressure_cycles: 1.0,
        edge_amp: 0.0,
        edge_wavelength: 24.0,
        wobble: 0.0,
        bulb: drops.then_some((1.7, 0.0)),
        extend: 0.0,
        seed: 0x60_7A,
    }
}

/// The outline of `name` with its box's top-left at `(x, top)`, `height`
/// pixels tall.
fn draw(name: &str, x: f64, top: f64, height: f64) -> Option<(Vec<BezPath>, f64)> {
    let (width_ratio, strokes) = piece(name)?;
    let width = width_ratio * CAP_PX;
    let mut shapes = Vec::new();
    for (k, s) in strokes.iter().enumerate() {
        let skeleton = Skeleton {
            points: s
                .points
                .iter()
                .map(|&(u, v)| Point::new(x + u * width, top + v * height))
                .collect(),
            closed: s.closed,
        };
        shapes.extend(stroke(&skeleton, &brush(s.drops), k as u64));
    }
    Some((shapes, width))
}

/// The sheet of "Gota Demo": its scene (render it with
/// [`crate::degrade::finish`]), with [`LAYOUT`] as its layout. The pieces
/// of the last row are [`NAMED`], in order.
#[must_use]
pub fn liquid_sheet() -> Scene {
    let margin = MARGIN * CAP_PX;
    let gap = GAP * CAP_PX;
    let half_stroke = CAP_PX * 0.13;
    let mut glyphs = Vec::new();
    let mut widest = 0.0_f64;
    let rows: [Vec<String>; 4] = [
        LAYOUT[0].chars().map(String::from).collect(),
        LAYOUT[1].chars().map(String::from).collect(),
        "STUVWXYZ"
            .chars()
            .map(String::from)
            .chain(
                [
                    "acutecomb",
                    "gravecomb",
                    "dieresiscomb",
                    "tildecomb",
                    "circumflexcomb",
                ]
                .map(String::from),
            )
            .collect(),
        NAMED.map(String::from).to_vec(),
    ];
    for (r, row) in rows.iter().enumerate() {
        let baseline = margin + CAP_PX + PITCH * CAP_PX * r as f64 + half_stroke;
        let mut pen = margin + half_stroke;
        for name in row {
            let mark = name.ends_with("comb");
            // A mark floats a little over the capitals' line, a quarter of
            // the cap height tall.
            let (top, height) = if mark {
                (baseline - CAP_PX * 1.42, CAP_PX * 0.25)
            } else {
                (baseline - CAP_PX, CAP_PX)
            };
            let Some((shapes, width)) = draw(name, pen, top, height) else {
                continue;
            };
            glyphs.push(SceneGlyph {
                key: name.clone(),
                shapes,
                origin: Some([pen, baseline]),
                advance: Some(width),
            });
            pen += width + gap + 2.0 * half_stroke;
        }
        widest = widest.max(pen);
    }
    let width = (widest + margin).ceil() as u32;
    let height = (margin * 2.0 + CAP_PX * (1.0 + PITCH * 3.0) + 2.0 * half_stroke).ceil() as u32;
    let mut scene = Scene::new(width, height, LAYOUT.map(String::from).to_vec());
    scene.glyphs = glyphs;
    scene
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_piece_of_the_sheet_is_drawn() {
        let scene = liquid_sheet();
        assert_eq!(scene.glyphs.len(), 9 + 9 + 13 + 3);
        assert!(scene.glyphs.iter().all(|g| !g.shapes.is_empty()));
        assert!(scene.render().is_ok());
    }
}
