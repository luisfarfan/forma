//! `font_from_image` with the latin profiles (milestone 2.6): lowercase
//! accents composed on the lowercase, `dotlessi` derived from `i`, and the
//! default profile.

use std::path::{Path, PathBuf};

use forma_engine::{Engine, EngineConfig, Policy, ToolError, ToolOutput};

use forma_model::Actor;
use serde_json::{Value, json};

fn setup() -> (Engine, tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().expect("tempdir");
    let source =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tests/fixtures/hito2/specimen.png");
    let image = dir.path().join("specimen.png");
    std::fs::copy(source, &image).expect("copy the specimen");
    let engine = Engine::new(EngineConfig {
        allowed_roots: vec![dir.path().to_path_buf()],
        policy: Policy::Auto,
        ..EngineConfig::default()
    });
    (engine, dir, image)
}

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

fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> String {
    format!("M{x0} {y0} L{x1} {y0} L{x1} {y1} L{x0} {y1} Z")
}

/// Creates a glyph from SVG path data.
fn create(engine: &mut Engine, doc: &str, name: &str, unicodes: &[u32], width: f64, svg: &str) {
    let base = rev(engine, doc);
    ok(
        engine,
        "glyph_create",
        json!({ "doc": doc, "base_rev": base, "name": name, "unicodes": unicodes,
                "advance_width": width, "svg_path": svg }),
    );
}

/// A document with the lowercase `a e i o u n` (an `i` with a separate dot)
/// and the marks for the Spanish accents.
fn lowercase_doc(engine: &mut Engine) -> String {
    let created = ok(engine, "document_create", json!({ "family_name": "Latin" }));
    let doc = created["doc"].as_str().expect("doc").to_owned();
    for name in ["a", "e", "o", "u", "n"] {
        let code = u32::from(name.chars().next().expect("letter"));
        create(
            engine,
            &doc,
            name,
            &[code],
            500.0,
            &rect(50.0, 0.0, 450.0, 500.0),
        );
    }
    let i = format!(
        "{} {}",
        rect(50.0, 0.0, 150.0, 500.0),
        rect(50.0, 600.0, 150.0, 700.0)
    );
    create(engine, &doc, "i", &['i' as u32], 200.0, &i);
    for mark in ["acutecomb", "dieresiscomb", "tildecomb"] {
        create(
            engine,
            &doc,
            mark,
            &[],
            0.0,
            &rect(-50.0, 750.0, 50.0, 850.0),
        );
    }
    doc
}

fn glyph(engine: &mut Engine, doc: &str, name: &str) -> Value {
    ok(engine, "glyph_get", json!({ "doc": doc, "glyph": name }))["glyph"].clone()
}

fn base_of(glyph: &Value) -> Value {
    glyph["components"][0]["base"].clone()
}

#[test]
fn latin_profile_composes_lowercase_accents() {
    let (mut engine, _dir, image) = setup();
    let doc = lowercase_doc(&mut engine);
    let base = rev(&mut engine, &doc);
    ok(
        &mut engine,
        "font_from_image",
        json!({ "doc": doc, "base_rev": base, "path": image, "layout": ["ABCH", "OFMR"],
                "profile": "latin-es-en" }),
    );
    for (name, code, base) in [
        ("aacute", 0xE1, "a"),
        ("eacute", 0xE9, "e"),
        ("iacute", 0xED, "dotlessi"),
        ("oacute", 0xF3, "o"),
        ("uacute", 0xFA, "u"),
        ("udieresis", 0xFC, "u"),
        ("ntilde", 0xF1, "n"),
    ] {
        let g = glyph(&mut engine, &doc, name);
        assert_eq!(base_of(&g), json!(base), "{name}: {g}");
        assert_eq!(g["unicodes"], json!([code]), "{name}");
    }
    // The capitals compose on the capitals and no longer encode lowercase.
    let aacute = glyph(&mut engine, &doc, "Aacute");
    assert_eq!(base_of(&aacute), json!("A"));
    assert_eq!(aacute["unicodes"], json!([0xC1]));
    // dotlessi is i without its dot.
    let dotless = glyph(&mut engine, &doc, "dotlessi");
    assert_eq!(
        dotless["paths"].as_array().expect("paths").len(),
        1,
        "{dotless}"
    );
    assert_eq!(dotless["unicodes"], json!([0x131]));
    // dotlessi is made by the call, so it gets its anchors before composing,
    // and iacute is composed on them and carries the mark's `top`.
    let names = |g: &Value| -> Vec<String> {
        g["anchors"]
            .as_array()
            .map(|list| {
                list.iter()
                    .map(|a| a["name"].as_str().expect("name").to_owned())
                    .collect()
            })
            .unwrap_or_default()
    };
    assert!(names(&dotless).contains(&"top".to_owned()), "{dotless}");
    let iacute = glyph(&mut engine, &doc, "iacute");
    assert!(names(&iacute).contains(&"top".to_owned()), "{iacute}");
}

#[test]
fn an_i_without_a_separate_dot_leaves_iacute_to_design() {
    let (mut engine, _dir, image) = setup();
    let created = ok(
        &mut engine,
        "document_create",
        json!({ "family_name": "Latin" }),
    );
    let doc = created["doc"].as_str().expect("doc").to_owned();
    create(
        &mut engine,
        &doc,
        "i",
        &['i' as u32],
        200.0,
        &rect(50.0, 0.0, 150.0, 700.0),
    );
    create(
        &mut engine,
        &doc,
        "acutecomb",
        &[],
        0.0,
        &rect(-50.0, 750.0, 50.0, 850.0),
    );
    let base = rev(&mut engine, &doc);
    let out = ok(
        &mut engine,
        "font_from_image",
        json!({ "doc": doc, "base_rev": base, "path": image, "layout": ["ABCH", "OFMR"],
                "profile": "latin-es-en" }),
    );
    let attention = out["attention"].to_string();
    assert!(attention.contains("dotlessi"), "{attention}");
    assert!(
        call(
            &mut engine,
            "glyph_get",
            json!({ "doc": doc, "glyph": "iacute" })
        )
        .is_err(),
        "no iacute without a dotless i"
    );
}

#[test]
fn default_profile_stays_unicase_without_lowercase() {
    let (mut engine, _dir, image) = setup();
    let created = ok(
        &mut engine,
        "document_create",
        json!({ "family_name": "Caps" }),
    );
    let doc = created["doc"].as_str().expect("doc").to_owned();
    ok(
        &mut engine,
        "font_from_image",
        json!({ "doc": doc, "base_rev": 0, "path": image, "layout": ["ABCH", "OFMR"] }),
    );
    assert_eq!(
        glyph(&mut engine, &doc, "A")["unicodes"],
        json!([0x41, 0x61])
    );
}

#[test]
fn default_profile_is_latin_when_the_document_has_lowercase() {
    let (mut engine, _dir, image) = setup();
    let doc = lowercase_doc(&mut engine);
    let base = rev(&mut engine, &doc);
    let out = ok(
        &mut engine,
        "font_from_image",
        json!({ "doc": doc, "base_rev": base, "path": image, "layout": ["ABCH", "OFMR"] }),
    );
    assert_eq!(glyph(&mut engine, &doc, "A")["unicodes"], json!([0x41]));
    assert_eq!(base_of(&glyph(&mut engine, &doc, "aacute")), json!("a"));
    // Nothing was left off: no capital tried to take a lowercase.
    assert!(
        !out["attention"].to_string().contains("unicase_skipped"),
        "{out}"
    );
}

#[test]
fn a_base_without_outline_is_skipped_not_fatal() {
    let (mut engine, _dir, image) = setup();
    let created = ok(
        &mut engine,
        "document_create",
        json!({ "family_name": "Latin" }),
    );
    let doc = created["doc"].as_str().expect("doc").to_owned();
    create(
        &mut engine,
        &doc,
        "a",
        &[0x61],
        500.0,
        &rect(50.0, 0.0, 450.0, 500.0),
    );
    create(
        &mut engine,
        &doc,
        "acutecomb",
        &[],
        0.0,
        &rect(-50.0, 750.0, 50.0, 850.0),
    );
    // An `o` created but not drawn yet.
    let base = rev(&mut engine, &doc);
    ok(
        &mut engine,
        "glyph_create",
        json!({ "doc": doc, "base_rev": base, "name": "o", "unicodes": [0x6F],
                "advance_width": 500 }),
    );
    let base = rev(&mut engine, &doc);
    let out = ok(
        &mut engine,
        "font_from_image",
        json!({ "doc": doc, "base_rev": base, "path": image, "layout": ["ABCH", "OFMR"],
                "profile": "latin-es-en" }),
    );
    assert!(
        call(
            &mut engine,
            "glyph_get",
            json!({ "doc": doc, "glyph": "oacute" })
        )
        .is_err()
    );
    assert_eq!(base_of(&glyph(&mut engine, &doc, "aacute")), json!("a"));
    let attention = out["attention"].to_string();
    assert!(attention.contains("oacute"), "{attention}");
}

fn setup_with(policy: Policy) -> (Engine, tempfile::TempDir, PathBuf) {
    let (_, dir, image) = setup();
    let engine = Engine::new(EngineConfig {
        allowed_roots: vec![dir.path().to_path_buf()],
        policy,
        ..EngineConfig::default()
    });
    (engine, dir, image)
}

fn specimen_doc(engine: &mut Engine, image: &Path, extra: Value) -> (String, Value) {
    let created = ok(
        engine,
        "document_create",
        json!({ "family_name": "Specimen" }),
    );
    let doc = created["doc"].as_str().expect("doc").to_owned();
    let mut args = json!({ "doc": doc, "base_rev": 0, "path": image, "layout": ["ABCH", "OFMR"] });
    if let (Some(args), Some(extra)) = (args.as_object_mut(), extra.as_object()) {
        for (key, value) in extra {
            args.insert(key.clone(), value.clone());
        }
    }
    // Under the prompted policy a large change may ask for its plan to be
    // committed.
    let out = match call(engine, "font_from_image", args) {
        Ok(out) => out,
        Err(error) if error.code == forma_engine::ErrorCode::ApprovalRequired => {
            let token = error.details["plan"]["plan_token"]
                .as_str()
                .expect("plan token")
                .to_owned();
            ok(engine, "plan_commit", json!({ "plan_token": token }))
        }
        Err(error) => panic!("font_from_image failed: {error:?}"),
    };
    (doc, out)
}

#[test]
fn add_rejects_existing_glyphs() {
    let (mut engine, _dir, image) = setup();
    let (doc, _) = specimen_doc(&mut engine, &image, json!({}));
    let base = rev(&mut engine, &doc);
    let error = call(
        &mut engine,
        "font_from_image",
        json!({ "doc": doc, "base_rev": base, "path": image, "layout": ["ABCH", "OFMR"],
                "mode": "add" }),
    )
    .expect_err("the glyphs exist");
    assert_eq!(error.code, forma_engine::ErrorCode::InvalidArgument);
    for name in ["A", "B", "C", "H", "O", "F", "M", "R"] {
        assert!(error.message.contains(name), "{name}: {}", error.message);
    }
    assert_eq!(rev(&mut engine, &doc), base, "nothing applied");
}

#[test]
fn source_label_is_recorded_in_provenance() {
    // An AI-generated sheet: every traced glyph waits for a look, even
    // under the prompted policy and with clean gates.
    let (mut engine, _dir, image) = setup_with(Policy::Prompted);
    let (doc, _) = specimen_doc(
        &mut engine,
        &image,
        json!({ "source_label": "imagen generada por IA" }),
    );
    let a = glyph(&mut engine, &doc, "A");
    assert_eq!(a["provenance"]["source_label"], "imagen generada por IA");
    let attention = a["provenance"]["attention"].to_string();
    assert!(attention.contains("generated by AI"), "{attention}");
    // Another label under the prompted policy is only recorded.
    let (doc, _) = specimen_doc(
        &mut engine,
        &image,
        json!({ "source_label": "escaneo de 1920" }),
    );
    let a = glyph(&mut engine, &doc, "A");
    assert_eq!(a["provenance"]["source_label"], "escaneo de 1920");
    assert!(
        !a["provenance"]["attention"].to_string().contains("source"),
        "{a}"
    );
    // Under the auto policy any label waits for a look.
    let (mut engine, _dir, image) = setup_with(Policy::Auto);
    let (doc, _) = specimen_doc(
        &mut engine,
        &image,
        json!({ "source_label": "escaneo de 1920" }),
    );
    let a = glyph(&mut engine, &doc, "A");
    assert!(
        a["provenance"]["attention"].to_string().contains("source"),
        "{a}"
    );
}

#[test]
fn fit_metrics_stage_runs_by_default() {
    let (mut engine, _dir, image) = setup();
    let (doc, out) = specimen_doc(&mut engine, &image, json!({}));
    let stage = out["stages"]
        .as_array()
        .expect("stages")
        .iter()
        .find(|s| s["name"] == "fit_metrics")
        .cloned()
        .unwrap_or_else(|| panic!("no fit_metrics stage: {out}"));
    assert_eq!(stage["status"], "ok", "{stage}");
    let metrics =
        ok(&mut engine, "document_inspect", json!({ "doc": doc }))["masters"][0]["metrics"].clone();
    let ratio = (metrics["ascender"].as_f64().expect("asc")
        - metrics["descender"].as_f64().expect("desc"))
        / 1000.0;
    assert!((1.2..=1.3).contains(&ratio), "{metrics}");
    // Turned off, the master keeps its metrics.
    let (doc, out) = specimen_doc(
        &mut engine,
        &image,
        json!({ "stages": { "fit_metrics": false } }),
    );
    let off = out["stages"]
        .as_array()
        .expect("stages")
        .iter()
        .find(|s| s["name"] == "fit_metrics")
        .cloned()
        .unwrap_or(Value::Null);
    assert_eq!(off["status"], "skipped", "{out}");
    let metrics =
        ok(&mut engine, "document_inspect", json!({ "doc": doc }))["masters"][0]["metrics"].clone();
    assert_eq!(metrics["ascender"], json!(800.0), "{metrics}");
}
