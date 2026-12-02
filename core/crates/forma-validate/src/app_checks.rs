//! The checks of the `app` target (spec §5.5, ADR 0012): what a font needs to
//! work the same in web, iOS, Android and Windows apps.

use forma_geometry::layer_bbox;
use forma_model::{Embedding, Font, Master, MasterId};

use crate::{Finding, Severity};

/// The line `metrics_fit` aims at when the outlines ask for no more, as a
/// share of the em (capitals centered on it).
pub const LINE_TARGET: f64 = 1.25;
/// The smallest line, as a share of the em.
pub const LINE_MIN: f64 = 1.20;
/// The largest line, as a share of the em.
pub const LINE_MAX: f64 = 1.30;
/// How far a declared height may be from the measured one, as a share of
/// the em.
const HEIGHT_TOLERANCE: f64 = 0.02;
/// Rounding slack, in font units, before a point counts as outside the line.
const SLACK: f64 = 0.5;

/// Whether one of the code points is a letter or a digit (accented ones
/// included): only those must fit the line; symbols such as `|` may pass
/// it, since Windows clipping is measured on export.
#[must_use]
pub fn is_letter_or_digit(unicodes: &[u32]) -> bool {
    unicodes
        .iter()
        .filter_map(|&code| char::from_u32(code))
        .any(char::is_alphanumeric)
}

/// Runs the `app` checks on `font`, whose invariants hold.
pub(crate) fn check_app(font: &Font) -> Vec<Finding> {
    let mut findings = Vec::new();
    check_metadata(font, &mut findings);
    let several = font.masters.len() > 1;
    for master in &font.masters {
        let suffix = if several {
            format!(" in master {:?}", master.name)
        } else {
            String::new()
        };
        check_line(font, master, &suffix, &mut findings);
    }
    check_unicase(font, &mut findings);
    findings
}

fn check_metadata(font: &Font, findings: &mut Vec<Finding>) {
    let info = &font.info;
    if info.license.is_none() {
        findings.push(Finding::new(
            "app.license_missing",
            Severity::Warning,
            None,
            "the font declares no license (name ID 13): set one, for example with \
             font_set_info license_preset ofl-1.1",
        ));
    }
    if info.vendor_id.is_none() {
        findings.push(Finding::new(
            "app.vendor_missing",
            Severity::Warning,
            None,
            "the font declares no vendor id (OS/2 achVendID): set vendor_id",
        ));
    }
    if matches!(
        info.embedding,
        Embedding::PreviewPrint | Embedding::Restricted
    ) {
        findings.push(Finding::new(
            "app.embedding_restricted",
            Severity::Warning,
            None,
            format!(
                "the embedding permission is {:?} (fsType {}): apps and documents may refuse \
                 to embed the font; use installable for a font of one's own or OFL",
                info.embedding,
                info.embedding.fs_type()
            ),
        ));
    }
}

/// The name and top of the first of `names` that is exported and has an
/// outline in `master` (a glyph left out of the export, or one that cannot
/// be measured, is skipped).
#[must_use]
pub fn reference_top(font: &Font, master: MasterId, names: &[&str]) -> Option<(String, f64)> {
    names.iter().find_map(|name| {
        let glyph = font.glyph_by_name(name)?;
        if !glyph.is_exported() {
            return None;
        }
        let rect = layer_bbox(font, glyph.id, master).ok()??;
        Some(((*name).to_owned(), rect.y1))
    })
}

fn check_line(font: &Font, master: &Master, suffix: &str, findings: &mut Vec<Finding>) {
    let upm = f64::from(font.units_per_em);
    let metrics = &master.metrics;

    for glyph in font.glyphs.values() {
        if !glyph.is_exported() || !is_letter_or_digit(&glyph.unicodes) {
            continue;
        }
        // An outline that cannot be measured is reported by the geometry
        // checks.
        let Ok(Some(rect)) = layer_bbox(font, glyph.id, master.id) else {
            continue;
        };
        if rect.y1 > metrics.ascender + SLACK {
            findings.push(Finding::new(
                "app.glyph_above_line",
                Severity::Error,
                Some(&glyph.name),
                format!(
                    "reaches {:.0}, above the ascender {:.0}{suffix}: apps clip it or overlap \
                     the line above; run metrics_fit",
                    rect.y1, metrics.ascender
                ),
            ));
        }
        if rect.y0 < metrics.descender - SLACK {
            findings.push(Finding::new(
                "app.glyph_below_line",
                Severity::Error,
                Some(&glyph.name),
                format!(
                    "reaches {:.0}, below the descender {:.0}{suffix}: apps clip it or overlap \
                     the line below; run metrics_fit",
                    rect.y0, metrics.descender
                ),
            ));
        }
    }

    let ratio = (metrics.ascender - metrics.descender) / upm;
    if ratio > LINE_MAX + 1e-9 {
        findings.push(Finding::new(
            "app.line_height_loose",
            Severity::Warning,
            None,
            format!(
                "the line is {:.0}% of the em{suffix}, more than {:.0}%: text sets loosely",
                ratio * 100.0,
                LINE_MAX * 100.0
            ),
        ));
    } else if ratio < LINE_MIN - 1e-9 {
        findings.push(Finding::new(
            "app.line_height_tight",
            Severity::Warning,
            None,
            format!(
                "the line is {:.0}% of the em{suffix}, less than {:.0}%: lines may touch; run \
                 metrics_fit",
                ratio * 100.0,
                LINE_MIN * 100.0
            ),
        ));
    }

    let tolerance = HEIGHT_TOLERANCE * upm;
    for (check, what, declared, names) in [
        (
            "app.xheight_mismatch",
            "x-height",
            metrics.x_height,
            &["x", "z", "v"],
        ),
        (
            "app.capheight_mismatch",
            "cap height",
            metrics.cap_height,
            &["H", "I", "E"],
        ),
    ] {
        if let Some((name, measured)) = reference_top(font, master.id, names)
            && (measured - declared).abs() > tolerance
        {
            findings.push(Finding::new(
                check,
                Severity::Warning,
                Some(&name),
                format!(
                    "the declared {what} is {declared:.0} but {name} measures {measured:.0}{suffix}"
                ),
            ));
        }
    }
}

/// A capital that also answers for its lowercase in a font that has
/// lowercase glyphs of its own: a leftover of a unicase font.
fn check_unicase(font: &Font, findings: &mut Vec<Finding>) {
    let exported = || font.glyphs.values().filter(|glyph| glyph.is_exported());
    let chars = |unicodes: &[u32]| -> Vec<char> {
        unicodes
            .iter()
            .filter_map(|&code| char::from_u32(code))
            .collect()
    };
    // A lowercase letter with a capital of its own: `a` (A), not `ª`, `º`,
    // `ß` (SS) or `µ` (whose capital lowercases to Greek mu).
    let paired = |c: char| {
        let mut upper = c.to_uppercase();
        match (upper.next(), upper.next()) {
            (Some(u), None) => u != c && u.to_lowercase().eq([c]),
            _ => false,
        }
    };
    let cased = exported().any(|glyph| {
        let chars = chars(&glyph.unicodes);
        chars.iter().any(|&c| c.is_lowercase() && paired(c))
            && !chars.iter().any(|c| c.is_uppercase())
    });
    if !cased {
        return;
    }
    for glyph in exported() {
        let chars = chars(&glyph.unicodes);
        let Some(lower) = chars.iter().find(|c| {
            c.is_lowercase()
                && chars
                    .iter()
                    .any(|u| u.is_uppercase() && u.to_lowercase().eq([**c]))
        }) else {
            continue;
        };
        findings.push(Finding::new(
            "app.unicase_in_cased_font",
            Severity::Warning,
            Some(&glyph.name),
            format!(
                "also answers for {lower:?} (U+{:04X}) while the font has lowercase glyphs of \
                 its own: draw {lower:?} or remove the code point",
                u32::from(*lower)
            ),
        ));
    }
}
