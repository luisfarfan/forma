//! Rows scaled from a measured reference line (milestone 2.6): a row of
//! lowercase is scaled by its x-height, not by a cap height it lacks.

mod common;

use forma_geometry::{CoordinateSystem, bbox, paths_from_svg};
use forma_model::Transform;
use forma_trace::{
    RowScale, TraceError, TraceOptions, analyze, measure_line, trace_groups, trace_groups_scaled,
};
use image::{Rgb, RgbImage};

const ORANGE: [u8; 3] = [0xFF, 0x5A, 0x1F];
const UPM: u16 = 1000;

#[test]
fn wrapper_matches_cap_scaling() {
    let image = image::open(common::specimen_path())
        .expect("specimen")
        .to_rgb8();
    let opts = TraceOptions::default();
    let analysis = analyze(&image, &opts).expect("analysis");
    let groups: Vec<Vec<usize>> = (0..8).map(|i| vec![i]).collect();
    let old = trace_groups(&image, &opts, &groups, common::CAP_HEIGHT, UPM).expect("cap");
    let scales: Vec<RowScale> = analysis
        .rows
        .iter()
        .map(|row| RowScale {
            row: row.index,
            line_px: row.cap_px,
            baseline_px: row.baseline_px,
            units: common::CAP_HEIGHT,
        })
        .collect();
    let new = trace_groups_scaled(&image, &opts, &groups, &scales, UPM).expect("scaled");
    assert_eq!(old.len(), new.len());
    for (a, b) in old.iter().zip(&new) {
        assert_eq!(a.paths, b.paths, "candidate {}", a.candidate);
        assert_eq!(a.placement, b.placement, "candidate {}", a.candidate);
    }
}

/// A row "x n o a" of lowercase-like shapes, x-height 500 units drawn at
/// 0.4 px per unit (200 px), anti-aliased.
fn lowercase_row() -> RgbImage {
    let rect = |x0: f64, x1: f64| format!("M{x0} 0 L{x1} 0 L{x1} 500 L{x0} 500 Z");
    let ring = |x0: f64, x1: f64| {
        format!(
            "{} M{} 120 L{} 380 L{} 380 L{} 120 Z",
            rect(x0, x1),
            x0 + 100.0,
            x0 + 100.0,
            x1 - 100.0,
            x1 - 100.0
        )
    };
    let svg = format!(
        "{} {} {} {}",
        rect(0.0, 400.0),
        rect(600.0, 1000.0),
        ring(1200.0, 1650.0),
        ring(1850.0, 2250.0)
    );
    let paths = paths_from_svg(&svg, CoordinateSystem::Font).expect("svg");
    let s = 0.4;
    let (w, h) = (1000_u32, 320_u32);
    let t = Transform {
        xx: s,
        xy: 0.0,
        yx: 0.0,
        yy: -s,
        dx: 30.0,
        dy: 260.0,
    };
    let mask = forma_render::coverage_mask(&paths, &t, w, h).expect("mask");
    let mut img = RgbImage::from_pixel(w, h, Rgb([0, 0, 0]));
    for (i, v) in mask.data.iter().enumerate() {
        let c = f64::from(*v) / 255.0;
        let blend = |v: u8| (f64::from(v) * c).round() as u8;
        img.put_pixel(i as u32 % w, i as u32 / w, Rgb(ORANGE.map(blend)));
    }
    img
}

#[test]
fn lowercase_row_scaled_by_x_height() {
    let image = lowercase_row();
    let opts = TraceOptions::default();
    let analysis = analyze(&image, &opts).expect("analysis");
    assert_eq!(analysis.candidates.len(), 4, "{:?}", analysis.candidates);
    let (top, bottom) = measure_line(&analysis, &[0, 1, 2, 3]).expect("a line");
    assert!(bottom > top, "({top}, {bottom})");
    let scales = [RowScale {
        row: 0,
        line_px: top,
        baseline_px: bottom,
        units: 500.0,
    }];
    let traced = trace_groups_scaled(&image, &opts, &[vec![0]], &scales, UPM).expect("traced");
    let b = bbox(&traced[0].paths).expect("ink");
    assert!((b.y1 - 500.0).abs() <= 5.0, "x top {}", b.y1);
    assert!(b.y0.abs() <= 5.0, "x bottom {}", b.y0);
}

#[test]
fn group_without_scale_is_invalid() {
    let image = lowercase_row();
    let opts = TraceOptions::default();
    let scales = [RowScale {
        row: 7,
        line_px: 60.0,
        baseline_px: 260.0,
        units: 500.0,
    }];
    let error = trace_groups_scaled(&image, &opts, &[vec![0]], &scales, UPM).unwrap_err();
    assert!(matches!(error, TraceError::InvalidArgument(_)), "{error:?}");
    // A degenerate line (no height) is refused too.
    let flat = [RowScale {
        row: 0,
        line_px: 260.0,
        baseline_px: 260.0,
        units: 500.0,
    }];
    let error = trace_groups_scaled(&image, &opts, &[vec![0]], &flat, UPM).unwrap_err();
    assert!(matches!(error, TraceError::InvalidArgument(_)), "{error:?}");
}

#[test]
fn measure_line_of_nothing_is_none() {
    let analysis = analyze(&lowercase_row(), &TraceOptions::default()).expect("analysis");
    assert_eq!(measure_line(&analysis, &[]), None);
    assert_eq!(measure_line(&analysis, &[99]), None);
}
