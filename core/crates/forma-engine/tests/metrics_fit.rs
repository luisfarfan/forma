//! `metrics_fit`: the vertical metrics rule of ADR 0012 (rules 4 to 6)
//! applied to a master from its outlines.

use forma_engine::{Engine, EngineConfig, ErrorCode, ToolError, ToolOutput};
use forma_model::Actor;
use serde_json::{Value, json};

fn call(engine: &mut Engine, tool: &str, args: Value) -> Result<Value, ToolError> {
    match engine.call(&Actor::Agent("test".into()), tool, args)? {
        ToolOutput::Json(value) => Ok(value),
        ToolOutput::Image { .. } => panic!("{tool} returned an image"),
    }
}

#[track_caller]
fn ok(engine: &mut Engine, tool: &str, args: Value) -> Value {
    call(engine, tool, args).unwrap_or_else(|error| panic!("{tool} failed: {error:?}"))
}

fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> String {
    format!("M{x0} {y0} L{x1} {y0} L{x1} {y1} L{x0} {y1} Z")
}

/// A document (1000 units per em, cap height 700) with the glyphs
/// `(name, code point, bottom, top)`, each a rectangle; returns the handle
/// and the current revision.
fn font_with(engine: &mut Engine, glyphs: &[(&str, u32, f64, f64)]) -> (String, u64) {
    let created = ok(engine, "document_create", json!({ "family_name": "Fit" }));
    let doc = created["doc"].as_str().expect("doc").to_owned();
    let mut rev = 0;
    for &(name, code, bottom, top) in glyphs {
        let done = ok(
            engine,
            "glyph_create",
            json!({ "doc": doc, "base_rev": rev, "name": name, "unicodes": [code],
                    "advance_width": 600, "svg_path": rect(50.0, bottom, 550.0, top) }),
        );
        rev = done["rev"].as_u64().expect("rev");
    }
    (doc, rev)
}

fn fit(engine: &mut Engine, doc: &str, rev: u64) -> Value {
    ok(
        engine,
        "metrics_fit",
        json!({ "doc": doc, "base_rev": rev }),
    )
}

fn master_metrics(engine: &mut Engine, doc: &str) -> Value {
    ok(engine, "document_inspect", json!({ "doc": doc }))["masters"][0]["metrics"].clone()
}

#[test]
fn centers_caps_at_125_percent() {
    let mut engine = Engine::new(EngineConfig::default());
    let (doc, rev) = font_with(
        &mut engine,
        &[("H", 0x48, 0.0, 700.0), ("x", 0x78, 0.0, 500.0)],
    );
    let done = fit(&mut engine, &doc, rev);
    assert_eq!(done["ascender"], json!(975.0));
    assert_eq!(done["descender"], json!(-275.0));
    assert_eq!(done["line_height_ratio"], json!(1.25));
    assert_eq!(done["cap_height_measured"], json!(700.0));
    assert_eq!(done["x_height_measured"], json!(500.0));
    let metrics = master_metrics(&mut engine, &doc);
    assert_eq!(metrics["ascender"], json!(975.0));
    assert_eq!(metrics["descender"], json!(-275.0));
}

#[test]
fn grows_to_cover_accented_capitals() {
    let mut engine = Engine::new(EngineConfig::default());
    let (doc, rev) = font_with(
        &mut engine,
        &[("H", 0x48, 0.0, 700.0), ("Aacute", 0xC1, 0.0, 1009.4)],
    );
    let done = fit(&mut engine, &doc, rev);
    assert_eq!(done["ascender"], json!(1010.0));
    assert_eq!(done["descender"], json!(-275.0));
}

#[test]
fn grows_to_cover_descenders() {
    let mut engine = Engine::new(EngineConfig::default());
    let (doc, rev) = font_with(
        &mut engine,
        &[("H", 0x48, 0.0, 700.0), ("p", 0x70, -320.0, 500.0)],
    );
    let done = fit(&mut engine, &doc, rev);
    assert_eq!(done["ascender"], json!(975.0));
    assert_eq!(done["descender"], json!(-320.0));
}

#[test]
fn symbols_do_not_loosen_the_line() {
    let mut engine = Engine::new(EngineConfig::default());
    let (doc, rev) = font_with(
        &mut engine,
        &[("H", 0x48, 0.0, 700.0), ("bar", 0x7C, -400.0, 1100.0)],
    );
    let done = fit(&mut engine, &doc, rev);
    assert_eq!(done["ascender"], json!(975.0));
    assert_eq!(done["descender"], json!(-275.0));
}

#[test]
fn loose_line_is_reported() {
    let mut engine = Engine::new(EngineConfig::default());
    let (doc, rev) = font_with(
        &mut engine,
        &[
            ("H", 0x48, 0.0, 700.0),
            ("Aring", 0xC5, 0.0, 1100.0),
            ("g", 0x67, -300.0, 500.0),
        ],
    );
    let done = fit(&mut engine, &doc, rev);
    assert_eq!(done["ascender"], json!(1100.0));
    assert_eq!(done["descender"], json!(-300.0));
    assert_eq!(done["line_height_ratio"], json!(1.4));
    let notes = done["notes"].to_string();
    assert!(notes.contains("LINE_HEIGHT_LOOSE"), "{notes}");
}

#[test]
fn dry_run_changes_nothing() {
    let mut engine = Engine::new(EngineConfig::default());
    let (doc, rev) = font_with(&mut engine, &[("H", 0x48, 0.0, 700.0)]);
    let planned = ok(
        &mut engine,
        "metrics_fit",
        json!({ "doc": doc, "base_rev": rev, "dry_run": true }),
    );
    assert_eq!(planned["rev"], json!(rev));
    let summary = planned["plan"]["summary"].as_str().expect("summary");
    assert!(
        summary.contains("ascender 975, descender -275"),
        "{summary}"
    );
    assert_eq!(master_metrics(&mut engine, &doc)["ascender"], json!(800.0));
}

#[test]
fn applies_through_history() {
    let mut engine = Engine::new(EngineConfig::default());
    let (doc, rev) = font_with(&mut engine, &[("H", 0x48, 0.0, 700.0)]);
    let done = fit(&mut engine, &doc, rev);
    assert_eq!(done["rev"], json!(rev + 1));
    ok(&mut engine, "history_undo", json!({ "doc": doc }));
    assert_eq!(master_metrics(&mut engine, &doc)["ascender"], json!(800.0));
}

#[test]
fn no_outlines_is_invalid_argument() {
    let mut engine = Engine::new(EngineConfig::default());
    let (doc, rev) = font_with(&mut engine, &[]);
    let error = call(
        &mut engine,
        "metrics_fit",
        json!({ "doc": doc, "base_rev": rev }),
    )
    .expect_err("nothing to measure");
    assert_eq!(error.code, ErrorCode::InvalidArgument);
    assert!(
        error.message.contains("no outlines to measure"),
        "{}",
        error.message
    );
}

#[test]
fn unexported_glyphs_do_not_set_the_line() {
    let mut engine = Engine::new(EngineConfig::default());
    let created = ok(
        &mut engine,
        "document_create",
        json!({ "family_name": "Fit" }),
    );
    let doc = created["doc"].as_str().expect("doc").to_owned();
    // A rejected, unexported H twice too tall, and no layer-less surprises:
    // the line centers on I.
    ok(
        &mut engine,
        "glyph_create",
        json!({ "doc": doc, "base_rev": 0, "name": "H", "unicodes": [0x48], "export": false,
                "advance_width": 600, "svg_path": rect(50.0, 0.0, 550.0, 1400.0) }),
    );
    let done = ok(
        &mut engine,
        "glyph_create",
        json!({ "doc": doc, "base_rev": 1, "name": "I", "unicodes": [0x49],
                "advance_width": 300, "svg_path": rect(50.0, 0.0, 250.0, 700.0) }),
    );
    let rev = done["rev"].as_u64().expect("rev");
    let done = fit(&mut engine, &doc, rev);
    assert_eq!(done["cap_height_measured"], json!(700.0));
    assert_eq!(done["ascender"], json!(975.0));
}
