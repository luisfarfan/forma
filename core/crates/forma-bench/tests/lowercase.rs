//! Milestone 2.6, acceptance criteria 1 and 2: lowercase from an image.
//! The images are rendered from Patrick Hand (OFL, `tests/fixtures`).

use std::path::{Path, PathBuf};

use forma_bench::Degradation;
use forma_bench::degrade::finish;
use forma_bench::render_font::{font_bytes, outline, rows_scene};
use forma_engine::{Engine, EngineConfig, Policy, ToolError, ToolOutput};
use forma_model::Actor;
use kurbo::Shape;
use serde_json::{Value, json};

const FONT: &str = "patrick-hand";
const CAP_PX: u32 = 120;
const CAPITALS: [&str; 3] = ["ABCDEFGHI", "JKLMNOPQR", "STUVWXYZ"];
const LOWERCASE: [&str; 3] = ["abcdefghi", "jklmnopqr", "stuvwxyz"];
/// A sheet for a production font has its figures: a handwriting's `1` and
/// `8` do not follow a skeleton. `& @ €` have no recipe at all.
const FIGURES: &str = "0123456789";
const SYMBOLS: &str = "&@€";
/// ±2 % of the em (1000 units).
const TOLERANCE: f64 = 20.0;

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

fn rev(engine: &mut Engine, doc: &str) -> u64 {
    ok(engine, "document_inspect", json!({ "doc": doc }))["rev"]
        .as_u64()
        .expect("rev")
}

/// Writes the image of `rows` into `dir`.
fn sheet(dir: &Path, name: &str, rows: &[&str]) -> PathBuf {
    let scene = rows_scene(FONT, CAP_PX, rows).expect("scene");
    let (bytes, extension, _) = finish(scene, Degradation::None).expect("render");
    let path = dir.join(format!("{name}.{extension}"));
    std::fs::write(&path, bytes).expect("write the sheet");
    path
}

fn engine(dir: &Path) -> Engine {
    Engine::new(EngineConfig {
        allowed_roots: vec![dir.to_path_buf()],
        policy: Policy::Auto,
        ..EngineConfig::default()
    })
}

fn new_doc(engine: &mut Engine) -> String {
    ok(engine, "document_create", json!({ "family_name": "Hand" }))["doc"]
        .as_str()
        .expect("doc")
        .to_owned()
}

fn glyph(engine: &mut Engine, doc: &str, name: &str) -> Value {
    ok(engine, "glyph_get", json!({ "doc": doc, "glyph": name }))["glyph"].clone()
}

fn metrics(engine: &mut Engine, doc: &str) -> Value {
    ok(engine, "document_inspect", json!({ "doc": doc }))["masters"][0]["metrics"].clone()
}

/// The top of a glyph's outline, from its nodes.
fn top(glyph: &Value) -> f64 {
    glyph["paths"]
        .as_array()
        .expect("paths")
        .iter()
        .flat_map(|p| p["nodes"].as_array().expect("nodes").iter())
        .map(|n| n["y"].as_f64().expect("y"))
        .fold(f64::MIN, f64::max)
}

/// Patrick Hand's x-height at a cap height of `cap` units, measured on its
/// own `x` and `H`.
fn source_x_height(cap: f64) -> f64 {
    let bytes = font_bytes(FONT).expect("font");
    let x = outline(bytes, 'x').expect("x").path.bounding_box();
    let h = outline(bytes, 'H').expect("H").path.bounding_box();
    x.height() / h.height() * cap
}

#[test]
fn criterion1_lowercase_font_is_complete() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut rows: Vec<&str> = CAPITALS.to_vec();
    rows.extend(LOWERCASE);
    rows.push(FIGURES);
    rows.push(SYMBOLS);
    let image = sheet(dir.path(), "sheet", &rows);
    let mut engine = engine(dir.path());
    let doc = new_doc(&mut engine);
    let cap = metrics(&mut engine, &doc)["cap_height"]
        .as_f64()
        .expect("cap");
    // No profile: the sheet has lowercase, so latin-es-en.
    let out = ok(
        &mut engine,
        "font_from_image",
        json!({ "doc": doc, "base_rev": 0, "path": image, "layout": rows }),
    );
    let charset = ok(
        &mut engine,
        "charset_check",
        json!({ "doc": doc, "profile": "latin-es-en" }),
    );
    assert_eq!(
        charset["covered"], charset["required"],
        "{charset}\nattention: {}",
        out["attention"]
    );
    // a and A are two glyphs.
    assert_eq!(glyph(&mut engine, &doc, "A")["unicodes"], json!([0x41]));
    assert_eq!(glyph(&mut engine, &doc, "a")["unicodes"], json!([0x61]));
    // The accents are components on the lowercase, í on dotlessi.
    for (name, base) in [
        ("aacute", "a"),
        ("eacute", "e"),
        ("iacute", "dotlessi"),
        ("oacute", "o"),
        ("uacute", "u"),
        ("udieresis", "u"),
        ("ntilde", "n"),
    ] {
        let g = glyph(&mut engine, &doc, name);
        assert_eq!(g["components"][0]["base"], json!(base), "{name}: {g}");
    }
    // The measured x-height is the font's own.
    let measured = metrics(&mut engine, &doc)["x_height"].as_f64().expect("x");
    let expected = source_x_height(cap);
    assert!(
        (measured - expected).abs() <= TOLERANCE,
        "x-height {measured}, Patrick Hand's {expected:.1}"
    );
}

#[test]
fn criterion2_add_lowercase_to_unicase_font() {
    let dir = tempfile::tempdir().expect("tempdir");
    let capitals = sheet(dir.path(), "capitals", &CAPITALS);
    let lowercase = sheet(dir.path(), "lowercase", &LOWERCASE);
    let mut engine = engine(dir.path());
    let doc = new_doc(&mut engine);
    // Capitals only: unicase-es, A also answers for a.
    ok(
        &mut engine,
        "font_from_image",
        json!({ "doc": doc, "base_rev": 0, "path": capitals, "layout": CAPITALS }),
    );
    assert_eq!(
        glyph(&mut engine, &doc, "A")["unicodes"],
        json!([0x41, 0x61])
    );
    let letters: Vec<String> = CAPITALS
        .iter()
        .flat_map(|row| row.chars())
        .map(|c| c.to_string())
        .collect();
    let before: Vec<Value> = letters
        .iter()
        .map(|name| glyph(&mut engine, &doc, name)["paths"].clone())
        .collect();
    let x_height = metrics(&mut engine, &doc)["x_height"].as_f64().expect("x");
    let base = rev(&mut engine, &doc);
    let out = ok(
        &mut engine,
        "font_from_image",
        json!({ "doc": doc, "base_rev": base, "path": lowercase, "layout": LOWERCASE,
                "mode": "add" }),
    );
    // The capitals' outlines stay as they were.
    for (name, paths) in letters.iter().zip(&before) {
        assert_eq!(&glyph(&mut engine, &doc, name)["paths"], paths, "{name}");
    }
    // The lowercase code points moved to the new glyphs, and the plan says
    // so.
    assert_eq!(glyph(&mut engine, &doc, "A")["unicodes"], json!([0x41]));
    assert_eq!(glyph(&mut engine, &doc, "a")["unicodes"], json!([0x61]));
    assert_eq!(
        glyph(&mut engine, &doc, "Aacute")["unicodes"],
        json!([0xC1])
    );
    assert_eq!(
        glyph(&mut engine, &doc, "aacute")["unicodes"],
        json!([0xE1])
    );
    let attention = out["attention"].to_string();
    assert!(
        attention.contains("codepoint_moved") && attention.contains("U+0061 from A to a"),
        "{attention}"
    );
    // The lowercase measure the master's x-height.
    let x_top = top(&glyph(&mut engine, &doc, "x"));
    assert!(
        (x_top - x_height).abs() <= TOLERANCE,
        "x top {x_top}, master x-height {x_height}"
    );
}

#[test]
fn lowercase_without_x_height_letters_is_never_guessed() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut engine = engine(dir.path());
    // Alone, a row of ascender letters has no line to scale from: refused,
    // and the attention says why.
    let alone = sheet(dir.path(), "alone", &["bdfhkl"]);
    let doc = new_doc(&mut engine);
    let error = call(
        &mut engine,
        "font_from_image",
        json!({ "doc": doc, "base_rev": 0, "path": alone, "layout": ["bdfhkl"] }),
    )
    .expect_err("nothing to scale from");
    assert_eq!(error.code, forma_engine::ErrorCode::InvalidArgument);
    assert!(
        error.details.to_string().contains("row_unscalable"),
        "{error:?}"
    );
    // With a row of x-height letters on the sheet, it takes the sheet's
    // scale.
    let both = sheet(dir.path(), "both", &["bdfhkl", "xnoa"]);
    let doc = new_doc(&mut engine);
    let out = ok(
        &mut engine,
        "font_from_image",
        json!({ "doc": doc, "base_rev": 0, "path": both, "layout": ["bdfhkl", "xnoa"] }),
    );
    assert!(
        !out["attention"].to_string().contains("row_unscalable"),
        "{out}"
    );
    let x_height = metrics(&mut engine, &doc)["x_height"].as_f64().expect("x");
    let x_top = top(&glyph(&mut engine, &doc, "x"));
    assert!(
        (x_top - x_height).abs() <= TOLERANCE,
        "{x_top} vs {x_height}"
    );
    // b keeps its drawn proportion: taller than the x-height.
    assert!(top(&glyph(&mut engine, &doc, "b")) > x_height + 100.0);
}
