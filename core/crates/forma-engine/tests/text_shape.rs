//! Shaping (Hito 3, ADR 0013): `text_shape` and `preview_text` with
//! `shape: true` run the compiled font through harfrust.

use forma_engine::{Engine, EngineConfig, ErrorCode, ToolError, ToolOutput};
use forma_model::Actor;
use serde_json::{Value, json};

fn call(engine: &mut Engine, tool: &str, args: Value) -> Result<ToolOutput, ToolError> {
    engine.call(&Actor::Agent("test".into()), tool, args)
}

#[track_caller]
fn ok(engine: &mut Engine, tool: &str, args: Value) -> Value {
    match call(engine, tool, args) {
        Ok(ToolOutput::Json(value)) => value,
        Ok(ToolOutput::Image { summary, .. }) => summary,
        Err(error) => panic!("{tool} failed: {error:?}"),
    }
}

fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> String {
    format!("M{x0} {y0} L{x1} {y0} L{x1} {y1} L{x0} {y1} Z")
}

/// `H` (600 wide), `H.ss01`, `f`, `i`, `f_i` (700 wide) and `acutecomb`,
/// with automatic anchors.
fn font(engine: &mut Engine) -> String {
    let created = ok(engine, "document_create", json!({ "family_name": "Shape" }));
    let doc = created["doc"].as_str().expect("doc").to_owned();
    let mut rev = 0;
    for (name, code, advance, path) in [
        ("H", Some(0x48), 600, rect(50.0, 0.0, 550.0, 700.0)),
        ("H.ss01", None, 600, rect(50.0, 0.0, 550.0, 650.0)),
        ("f", Some(0x66), 400, rect(50.0, 0.0, 300.0, 700.0)),
        ("i", Some(0x69), 300, rect(50.0, 0.0, 150.0, 500.0)),
        ("f_i", None, 700, rect(50.0, 0.0, 650.0, 700.0)),
        (
            "acutecomb",
            Some(0x301),
            200,
            rect(200.0, 750.0, 300.0, 850.0),
        ),
    ] {
        let unicodes: Vec<u32> = code.into_iter().collect();
        let done = ok(
            engine,
            "glyph_create",
            json!({ "doc": doc, "base_rev": rev, "name": name, "unicodes": unicodes,
                    "advance_width": advance, "svg_path": path }),
        );
        rev = done["rev"].as_u64().expect("rev");
    }
    ok(
        engine,
        "anchors_auto",
        json!({ "doc": doc, "base_rev": rev }),
    );
    doc
}

fn shape(engine: &mut Engine, doc: &str, text: &str, features: &[&str]) -> Vec<Value> {
    let done = ok(
        engine,
        "text_shape",
        json!({ "doc": doc, "text": text, "features": features }),
    );
    assert!(done["rev"].is_u64());
    done["glyphs"].as_array().expect("glyphs").clone()
}

fn names(glyphs: &[Value]) -> Vec<&str> {
    glyphs
        .iter()
        .map(|g| g["glyph"].as_str().expect("glyph"))
        .collect()
}

#[test]
fn text_shape_applies_liga_and_ss01() {
    let mut engine = Engine::new(EngineConfig::default());
    let doc = font(&mut engine);
    assert_eq!(names(&shape(&mut engine, &doc, "fi", &[])), ["f_i"]);
    assert_eq!(
        names(&shape(&mut engine, &doc, "fi", &["-liga"])),
        ["f", "i"]
    );
    assert_eq!(names(&shape(&mut engine, &doc, "H", &["ss01"])), ["H.ss01"]);
    let plain = shape(&mut engine, &doc, "Hfi", &[]);
    assert_eq!(names(&plain), ["H", "f_i"]);
    assert_eq!(plain[1]["cluster"], json!(1));
    assert_eq!(plain[1]["x_advance"], json!(700));
}

#[test]
fn text_shape_positions_mark_by_anchors() {
    let mut engine = Engine::new(EngineConfig::default());
    let doc = font(&mut engine);
    let glyphs = shape(&mut engine, &doc, "H\u{301}", &[]);
    assert_eq!(names(&glyphs), ["H", "acutecomb"]);
    // The mark has no advance and sits with its `_top` (250, 710) on the
    // base's `top` (300, 700): back over the base by its advance.
    assert_eq!(glyphs[1]["x_advance"], json!(0));
    assert_eq!(glyphs[1]["x_offset"], json!(50 - 600));
    assert_eq!(glyphs[1]["y_offset"], json!(-10));
}

#[test]
fn text_shape_limits() {
    let mut engine = Engine::new(EngineConfig::default());
    let doc = font(&mut engine);
    let long = "H".repeat(1025);
    let error = call(
        &mut engine,
        "text_shape",
        json!({ "doc": doc, "text": long }),
    )
    .expect_err("too long");
    assert_eq!(error.code, ErrorCode::LimitExceeded);
    let many: Vec<String> = (0..33).map(|n| format!("ss{:02}", n % 20 + 1)).collect();
    let error = call(
        &mut engine,
        "text_shape",
        json!({ "doc": doc, "text": "H", "features": many }),
    )
    .expect_err("too many features");
    assert_eq!(error.code, ErrorCode::LimitExceeded);
    let error = call(
        &mut engine,
        "text_shape",
        json!({ "doc": doc, "text": "H", "features": ["no good"] }),
    )
    .expect_err("bad feature");
    assert_eq!(error.code, ErrorCode::InvalidArgument);
    let error =
        call(&mut engine, "text_shape", json!({ "doc": doc, "text": "" })).expect_err("empty");
    assert_eq!(error.code, ErrorCode::InvalidArgument);
}

#[test]
fn preview_text_shape_draws_the_ligature() {
    let mut engine = Engine::new(EngineConfig::default());
    let doc = font(&mut engine);
    let plain = ok(
        &mut engine,
        "preview_text",
        json!({ "doc": doc, "text": "fi", "height": 100 }),
    );
    let shaped = ok(
        &mut engine,
        "preview_text",
        json!({ "doc": doc, "text": "fi", "height": 100, "shape": true }),
    );
    let unligated = ok(
        &mut engine,
        "preview_text",
        json!({ "doc": doc, "text": "fi", "height": 100, "shape": true, "features": ["-liga"] }),
    );
    let width = |v: &Value| v["width"].as_u64().expect("width");
    // f + i is 700 units, like the ligature: the same width either way, so
    // the shaped image differs from the plain one only in what it draws.
    assert_eq!(width(&plain), width(&unligated));
    assert_eq!(width(&shaped), width(&plain));
    assert_eq!(shaped["glyphs"], json!(["f_i"]));
    assert_eq!(unligated["glyphs"], json!(["f", "i"]));
}
