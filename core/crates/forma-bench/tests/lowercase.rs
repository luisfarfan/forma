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

/// Calls `tool`; when the change needs approval (a destructive retrace),
/// commits its plan, as an agent does once the user agrees.
#[track_caller]
fn approved(engine: &mut Engine, tool: &str, args: Value) -> Value {
    match call(engine, tool, args) {
        Ok(value) => value,
        Err(error) if error.code == forma_engine::ErrorCode::ApprovalRequired => {
            let token = error.details["plan"]["plan_token"]
                .as_str()
                .expect("plan token")
                .to_owned();
            ok(engine, "plan_commit", json!({ "plan_token": token }))
        }
        Err(error) => panic!("{tool} failed: {error:?}"),
    }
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

/// The glyphs a side of a kerning pair stands for: a glyph, or the members
/// of a group (`@name` or the group's own name).
fn kern_side(kerning: &Value, side: &str, name: &str) -> Vec<String> {
    let groups = kerning["groups"].as_array().expect("groups");
    let bare = name.trim_start_matches('@');
    groups
        .iter()
        .find(|g| {
            g["side"].as_str() == Some(side)
                && g["name"].as_str().map(|n| n.trim_start_matches('@')) == Some(bare)
        })
        .map_or_else(
            || vec![name.to_owned()],
            |g| {
                g["members"]
                    .as_array()
                    .expect("members")
                    .iter()
                    .map(|m| m.as_str().expect("member").to_owned())
                    .collect()
            },
        )
}

/// Every (left, right) glyph pair the kerning of the document gives a value,
/// read from the full report `kerning_get` writes (its answer lists only the
/// first pairs).
fn kerned_pairs(engine: &mut Engine, doc: &str) -> Vec<(String, String)> {
    let answer = ok(engine, "kerning_get", json!({ "doc": doc }));
    let report = std::fs::read_to_string(answer["report_path"].as_str().expect("report"))
        .expect("read the kerning report");
    let kerning = serde_json::from_str::<Value>(&report).expect("report json")["body"].clone();
    let mut out = Vec::new();
    for pair in kerning["pairs"].as_array().expect("pairs") {
        if pair["value"].as_f64() == Some(0.0) {
            continue;
        }
        let lefts = kern_side(&kerning, "first", pair["first"].as_str().expect("first"));
        let rights = kern_side(&kerning, "second", pair["second"].as_str().expect("second"));
        for l in &lefts {
            for r in &rights {
                out.push((l.clone(), r.clone()));
            }
        }
    }
    out
}

/// The horizontal extent of a glyph's outline, from its nodes.
fn x_extent(glyph: &Value) -> (f64, f64) {
    glyph["paths"]
        .as_array()
        .expect("paths")
        .iter()
        .flat_map(|p| p["nodes"].as_array().expect("nodes").iter())
        .map(|n| n["x"].as_f64().expect("x"))
        .fold((f64::MAX, f64::MIN), |(lo, hi), x| (lo.min(x), hi.max(x)))
}

fn stage<'a>(out: &'a Value, name: &str) -> &'a Value {
    out["stages"]
        .as_array()
        .expect("stages")
        .iter()
        .find(|s| s["name"] == json!(name))
        .unwrap_or_else(|| panic!("no stage {name}: {out}"))
}

#[test]
fn lowercase_listed_first_replace_a_unicase_font() {
    let dir = tempfile::tempdir().expect("tempdir");
    let capitals = sheet(dir.path(), "capitals", &CAPITALS);
    let mut engine = engine(dir.path());
    let doc = new_doc(&mut engine);
    ok(
        &mut engine,
        "font_from_image",
        json!({ "doc": doc, "base_rev": 0, "path": capitals, "layout": CAPITALS }),
    );
    // The lowercase rows come before the capitals, which A (holding U+0061
    // as a unicase capital) is traced again in.
    let mut rows: Vec<&str> = LOWERCASE.to_vec();
    rows.extend(CAPITALS);
    let both = sheet(dir.path(), "both", &rows);
    let base = rev(&mut engine, &doc);
    approved(
        &mut engine,
        "font_from_image",
        json!({ "doc": doc, "base_rev": base, "path": both, "layout": rows }),
    );
    assert_eq!(glyph(&mut engine, &doc, "A")["unicodes"], json!([0x41]));
    assert_eq!(glyph(&mut engine, &doc, "a")["unicodes"], json!([0x61]));
}

/// A full sheet of capitals and lowercase in EB Garamond, then traced again
/// over a Patrick Hand one.
#[test]
fn full_sheets_are_kerned_and_retracing_i_derives_dotlessi_again() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut rows: Vec<&str> = CAPITALS.to_vec();
    rows.extend(LOWERCASE);
    let garamond = {
        let scene = rows_scene("eb-garamond", CAP_PX, &rows).expect("scene");
        let (bytes, extension, _) = finish(scene, Degradation::None).expect("render");
        let path = dir.path().join(format!("garamond.{extension}"));
        std::fs::write(&path, bytes).expect("write");
        path
    };
    let hand = sheet(dir.path(), "hand", &rows);
    let mut engine = engine(dir.path());
    let doc = new_doc(&mut engine);
    let first = ok(
        &mut engine,
        "font_from_image",
        json!({ "doc": doc, "base_rev": 0, "path": garamond, "layout": rows }),
    );
    // A full sheet is kerned on the first run.
    assert_eq!(stage(&first, "kern")["status"], json!("ok"), "{first}");
    let before = kerned_pairs(&mut engine, &doc);
    assert!(
        before.iter().any(|(l, r)| l == "T" && r == "o"),
        "To is kerned"
    );
    let base = rev(&mut engine, &doc);
    let again = approved(
        &mut engine,
        "font_from_image",
        json!({ "doc": doc, "base_rev": base, "path": hand, "layout": rows }),
    );
    // ... and on a retrace its kerning is made again, never only wiped.
    assert_eq!(stage(&again, "kern")["status"], json!("ok"), "{again}");
    assert!(!kerned_pairs(&mut engine, &doc).is_empty(), "kerning kept");
    // dotlessi follows the new i: the same stem.
    let (i0, i1) = x_extent(&glyph(&mut engine, &doc, "i"));
    let (d0, d1) = x_extent(&glyph(&mut engine, &doc, "dotlessi"));
    assert!(
        (i0 - d0).abs() <= 10.0 && (i1 - d1).abs() <= 10.0,
        "i {i0}..{i1}, dotlessi {d0}..{d1}"
    );
}

#[test]
fn added_lowercase_kern_against_the_capitals() {
    let dir = tempfile::tempdir().expect("tempdir");
    let capitals = sheet(dir.path(), "capitals", &CAPITALS);
    let lowercase = sheet(dir.path(), "lowercase", &LOWERCASE);
    let mut engine = engine(dir.path());
    let doc = new_doc(&mut engine);
    ok(
        &mut engine,
        "font_from_image",
        json!({ "doc": doc, "base_rev": 0, "path": capitals, "layout": CAPITALS }),
    );
    let before = kerned_pairs(&mut engine, &doc);
    let base = rev(&mut engine, &doc);
    ok(
        &mut engine,
        "font_from_image",
        json!({ "doc": doc, "base_rev": base, "path": lowercase, "layout": LOWERCASE,
                "mode": "add" }),
    );
    let after = kerned_pairs(&mut engine, &doc);
    // The pairs of a capital then a new lowercase (To, Va, Ty...) are kerned.
    let mixed: Vec<_> = after
        .iter()
        .filter(|(l, r)| {
            CAPITALS.iter().any(|row| row.contains(l.as_str()))
                && LOWERCASE.iter().any(|row| row.contains(r.as_str()))
                && l.len() == 1
                && r.len() == 1
        })
        .collect();
    assert!(!mixed.is_empty(), "no capital-lowercase pair is kerned");
    // The pairs among the capitals stay as they were.
    for pair in &before {
        assert!(after.contains(pair), "{pair:?} was lost");
    }
}

#[test]
fn a_lowercase_sheet_added_to_a_full_font_is_kerned() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut rows: Vec<&str> = CAPITALS.to_vec();
    rows.push(FIGURES);
    let capitals = sheet(dir.path(), "capitals", &rows);
    let lowercase = sheet(dir.path(), "lowercase", &LOWERCASE);
    let mut engine = engine(dir.path());
    let doc = new_doc(&mut engine);
    ok(
        &mut engine,
        "font_from_image",
        json!({ "doc": doc, "base_rev": 0, "path": capitals, "layout": rows }),
    );
    // Every synthesized glyph approved: a full unicase font to kern against.
    let listed = ok(
        &mut engine,
        "glyph_list",
        json!({ "doc": doc, "limit": 500 }),
    );
    let synthesized: Vec<Value> = listed["glyphs"]
        .as_array()
        .expect("glyphs")
        .iter()
        .filter(|g| g["source"] == json!("synthesized"))
        .map(|g| g["name"].clone())
        .collect();
    assert!(!synthesized.is_empty());
    let base = rev(&mut engine, &doc);
    approved(
        &mut engine,
        "glyph_review",
        json!({ "doc": doc, "base_rev": base, "glyphs": synthesized, "decision": "approve" }),
    );
    let base = rev(&mut engine, &doc);
    let out = approved(
        &mut engine,
        "font_from_image",
        json!({ "doc": doc, "base_rev": base, "path": lowercase, "layout": LOWERCASE,
                "mode": "add" }),
    );
    // The new lowercase are kerned among themselves even when the pairs
    // against every old glyph do not fit in one transaction.
    assert_eq!(stage(&out, "kern")["status"], json!("ok"), "{out}");
    let lower = |name: &str| LOWERCASE.iter().any(|row| row.contains(name)) && name.len() == 1;
    assert!(
        kerned_pairs(&mut engine, &doc)
            .iter()
            .any(|(l, r)| lower(l) && lower(r)),
        "no lowercase pair is kerned"
    );
}

#[test]
fn a_dotlessi_edited_by_hand_is_not_derived_again() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut rows: Vec<&str> = CAPITALS.to_vec();
    rows.extend(LOWERCASE);
    let hand = sheet(dir.path(), "hand", &rows);
    let garamond = {
        let scene = rows_scene("eb-garamond", CAP_PX, &rows).expect("scene");
        let (bytes, extension, _) = finish(scene, Degradation::None).expect("render");
        let path = dir.path().join(format!("garamond.{extension}"));
        std::fs::write(&path, bytes).expect("write");
        path
    };
    let mut engine = engine(dir.path());
    let doc = new_doc(&mut engine);
    ok(
        &mut engine,
        "font_from_image",
        json!({ "doc": doc, "base_rev": 0, "path": hand, "layout": rows }),
    );
    let base = rev(&mut engine, &doc);
    approved(
        &mut engine,
        "glyph_set_outline",
        json!({ "doc": doc, "base_rev": base, "glyph": "dotlessi",
                "svg_path": "M100 0 L177 0 L177 400 L100 400 Z" }),
    );
    let base = rev(&mut engine, &doc);
    approved(
        &mut engine,
        "font_from_image",
        json!({ "doc": doc, "base_rev": base, "path": garamond, "layout": rows }),
    );
    assert_eq!(
        x_extent(&glyph(&mut engine, &doc, "dotlessi")),
        (100.0, 177.0)
    );
}
