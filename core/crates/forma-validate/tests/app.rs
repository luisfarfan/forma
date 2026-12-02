//! The `app` target (milestone 2.6, spec §5.5): license, embedding and the
//! vertical metrics rule, on top of the font checks.

mod common;

use common::{add_glyph, clean_font, clean_rect, default_layer, id_of, set_vertical_metrics};
use forma_model::{Embedding, Font};
use forma_validate::{Severity, Target, validate, validate_for};

/// A font ready for apps: `H` and `I` (cap height 700), `x` (x-height 500),
/// a license, a vendor, installable, and the line fitted at 125%.
fn ready_font() -> Font {
    let mut font = clean_font();
    add_glyph(
        &mut font,
        "x",
        &['x' as u32],
        500.0,
        vec![clean_rect(0, 50, 0, 450, 500)],
    );
    font.info.license =
        Some("This Font Software is licensed under the SIL Open Font License, Version 1.1.".into());
    font.info.license_url = Some("https://openfontlicense.org".into());
    font.info.vendor_id = Some("FRMA".into());
    set_vertical_metrics(&mut font, 975.0, -275.0);
    font
}

/// The `app.*` findings of the font: `(check, severity, glyph)`.
fn app_findings(font: &Font) -> Vec<(String, Severity, Option<String>)> {
    validate_for(font, Target::App)
        .findings
        .into_iter()
        .filter(|finding| finding.check.starts_with("app."))
        .map(|finding| (finding.check, finding.severity, finding.glyph))
        .collect()
}

fn has(font: &Font, check: &str, severity: Severity) -> bool {
    app_findings(font)
        .iter()
        .any(|(id, sev, _)| id == check && *sev == severity)
}

#[test]
fn production_ready_font_has_no_app_findings() {
    assert_eq!(app_findings(&ready_font()), Vec::new());
}

#[test]
fn font_target_ignores_app_checks() {
    let font = clean_font();
    assert!(
        validate(&font)
            .findings
            .iter()
            .all(|f| !f.check.starts_with("app."))
    );
    assert_eq!(
        validate(&font).findings,
        validate_for(&font, Target::Font).findings
    );
}

#[test]
fn license_missing_is_a_warning() {
    let mut font = ready_font();
    font.info.license = None;
    assert!(has(&font, "app.license_missing", Severity::Warning));
}

#[test]
fn vendor_missing_is_a_warning() {
    let mut font = ready_font();
    font.info.vendor_id = None;
    assert!(has(&font, "app.vendor_missing", Severity::Warning));
}

#[test]
fn restricted_embedding_is_a_warning() {
    for embedding in [Embedding::PreviewPrint, Embedding::Restricted] {
        let mut font = ready_font();
        font.info.embedding = embedding;
        assert!(
            has(&font, "app.embedding_restricted", Severity::Warning),
            "{embedding:?}"
        );
    }
    let mut font = ready_font();
    font.info.embedding = Embedding::Editable;
    assert_eq!(app_findings(&font), Vec::new());
}

#[test]
fn letter_above_the_line_is_an_error() {
    let mut font = ready_font();
    add_glyph(
        &mut font,
        "Aacute",
        &[0xC1],
        600.0,
        vec![clean_rect(0, 50, 0, 550, 1010)],
    );
    let findings = app_findings(&font);
    assert!(
        findings.contains(&(
            "app.glyph_above_line".into(),
            Severity::Error,
            Some("Aacute".into())
        )),
        "{findings:?}"
    );
}

#[test]
fn letter_below_the_line_is_an_error() {
    let mut font = ready_font();
    add_glyph(
        &mut font,
        "p",
        &['p' as u32],
        500.0,
        vec![clean_rect(0, 50, -320, 450, 500)],
    );
    let findings = app_findings(&font);
    assert!(
        findings.contains(&(
            "app.glyph_below_line".into(),
            Severity::Error,
            Some("p".into())
        )),
        "{findings:?}"
    );
}

#[test]
fn symbols_outside_the_line_are_not_reported() {
    let mut font = ready_font();
    add_glyph(
        &mut font,
        "bar",
        &['|' as u32],
        200.0,
        vec![clean_rect(0, 50, -400, 150, 1100)],
    );
    assert_eq!(app_findings(&font), Vec::new());
}

#[test]
fn loose_and_tight_lines_are_warnings() {
    let mut font = ready_font();
    set_vertical_metrics(&mut font, 1100.0, -300.0);
    assert!(has(&font, "app.line_height_loose", Severity::Warning));
    let mut font = ready_font();
    set_vertical_metrics(&mut font, 800.0, -200.0);
    assert!(has(&font, "app.line_height_tight", Severity::Warning));
}

#[test]
fn declared_heights_must_match_the_outlines() {
    let mut font = ready_font();
    font.masters[0].metrics.x_height = 530.0;
    font.masters[0].metrics.cap_height = 650.0;
    let findings = app_findings(&font);
    assert!(
        has(&font, "app.xheight_mismatch", Severity::Warning),
        "{findings:?}"
    );
    assert!(
        has(&font, "app.capheight_mismatch", Severity::Warning),
        "{findings:?}"
    );
    // Within 2% of the em it is fine.
    let mut font = ready_font();
    font.masters[0].metrics.x_height = 515.0;
    assert_eq!(app_findings(&font), Vec::new());
}

#[test]
fn unicase_capital_in_a_cased_font_is_a_warning() {
    let mut font = ready_font();
    // `x` is its own glyph, so the font is cased; `H` also answering for
    // `h` is a leftover of a unicase font.
    let h = id_of(&font, "H");
    common::edit_glyph(&mut font, h, |glyph| glyph.unicodes.push('h' as u32));
    let findings = app_findings(&font);
    assert!(
        findings.contains(&(
            "app.unicase_in_cased_font".into(),
            Severity::Warning,
            Some("H".into())
        )),
        "{findings:?}"
    );
}

#[test]
fn unicase_font_is_not_reported() {
    let mut font = clean_font();
    let h = id_of(&font, "H");
    common::edit_glyph(&mut font, h, |glyph| glyph.unicodes.push('h' as u32));
    assert!(
        app_findings(&font)
            .iter()
            .all(|(id, ..)| id != "app.unicase_in_cased_font")
    );
}

#[test]
fn components_count_for_the_line() {
    let mut font = ready_font();
    let mark = add_glyph(
        &mut font,
        "acutecomb",
        &[],
        0.0,
        vec![clean_rect(0, 0, 0, 100, 120)],
    );
    let base = id_of(&font, "H");
    let composite = add_glyph(&mut font, "Hacute", &[0x124], 600.0, Vec::new());
    default_layer(&mut font, composite, |layer| {
        layer.components = vec![
            forma_model::Component {
                base,
                transform: forma_model::Transform::default(),
            },
            forma_model::Component {
                base: mark,
                transform: forma_model::Transform {
                    dx: 250.0,
                    dy: 900.0,
                    ..forma_model::Transform::default()
                },
            },
        ];
    });
    assert!(has(&font, "app.glyph_above_line", Severity::Error));
}

#[test]
fn ordinals_and_letters_without_a_capital_do_not_make_a_font_cased() {
    let mut font = clean_font();
    let h = id_of(&font, "H");
    common::edit_glyph(&mut font, h, |glyph| glyph.unicodes.push('h' as u32));
    // ª º ß µ are lowercase but have no capital of their own to pair with.
    for (name, code) in [
        ("ordfeminine", 0xAA),
        ("ordmasculine", 0xBA),
        ("germandbls", 0xDF),
        ("uni00B5", 0xB5),
    ] {
        add_glyph(
            &mut font,
            name,
            &[code],
            500.0,
            vec![clean_rect(0, 50, 0, 450, 500)],
        );
    }
    assert!(
        app_findings(&font)
            .iter()
            .all(|(id, ..)| id != "app.unicase_in_cased_font")
    );
}

#[test]
fn unexported_reference_letters_are_not_measured() {
    let mut font = ready_font();
    // H is drawn too tall and left out of the export: the cap height is
    // measured on I.
    let h = id_of(&font, "H");
    default_layer(&mut font, h, |layer| {
        layer.paths = vec![clean_rect(0, 50, 0, 550, 800)]
    });
    common::edit_glyph(&mut font, h, |glyph| glyph.export = false);
    assert_eq!(app_findings(&font), Vec::new());
}
