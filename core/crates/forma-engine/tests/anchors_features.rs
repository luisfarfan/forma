//! Anchors and features (Hito 3, ADR 0013): `anchor_set`, `anchors_auto`,
//! `glyph_compose` by anchors, `features_get`, `features_set`,
//! `features_generate`, and what `validate` and `export_font` say about them.

use std::path::Path;

use forma_engine::{Engine, EngineConfig, ErrorCode, ToolError, ToolOutput};
use forma_model::Actor;
use serde_json::{Value, json};

fn engine_in(root: &Path) -> Engine {
    Engine::new(EngineConfig {
        allowed_roots: vec![root.to_path_buf()],
        ..EngineConfig::default()
    })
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

/// Runs a call, committing its plan when it needs approval.
#[track_caller]
fn approved(engine: &mut Engine, tool: &str, args: Value) -> Value {
    match call(engine, tool, args) {
        Ok(value) => value,
        Err(error) if error.code == ErrorCode::ApprovalRequired => {
            let token = error.details["plan"]["plan_token"].clone();
            ok(engine, "plan_commit", json!({ "plan_token": token }))
        }
        Err(error) => panic!("{tool} failed: {error:?}"),
    }
}

fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> String {
    format!("M{x0} {y0} L{x1} {y0} L{x1} {y1} L{x0} {y1} Z")
}

/// A document with `H`, `n`, `f`, `i`, the marks `acutecomb` (above) and
/// `cedillacomb` (below), and the ligature `f_i`. Returns the handle and
/// the revision.
fn font(engine: &mut Engine) -> (String, u64) {
    let created = ok(
        engine,
        "document_create",
        json!({ "family_name": "Anchors" }),
    );
    let doc = created["doc"].as_str().expect("doc").to_owned();
    let mut rev = 0;
    for (name, code, path) in [
        ("H", Some(0x48), rect(50.0, 0.0, 550.0, 700.0)),
        ("n", Some(0x6E), rect(50.0, 0.0, 450.0, 500.0)),
        ("f", Some(0x66), rect(50.0, 0.0, 300.0, 700.0)),
        ("i", Some(0x69), rect(50.0, 0.0, 150.0, 500.0)),
        ("acutecomb", Some(0x301), rect(200.0, 750.0, 300.0, 850.0)),
        (
            "cedillacomb",
            Some(0x327),
            rect(220.0, -200.0, 280.0, -50.0),
        ),
        ("f_i", None, rect(50.0, 0.0, 950.0, 700.0)),
    ] {
        let unicodes: Vec<u32> = code.into_iter().collect();
        let done = ok(
            engine,
            "glyph_create",
            json!({ "doc": doc, "base_rev": rev, "name": name, "unicodes": unicodes,
                    "advance_width": 600, "svg_path": path }),
        );
        rev = done["rev"].as_u64().expect("rev");
    }
    (doc, rev)
}

fn anchors(engine: &mut Engine, doc: &str, glyph: &str) -> Vec<(String, f64, f64)> {
    let got = ok(engine, "glyph_get", json!({ "doc": doc, "glyph": glyph }));
    got["glyph"]["anchors"]
        .as_array()
        .map(|list| {
            list.iter()
                .map(|a| {
                    (
                        a["name"].as_str().expect("name").to_owned(),
                        a["x"].as_f64().expect("x"),
                        a["y"].as_f64().expect("y"),
                    )
                })
                .collect()
        })
        .unwrap_or_default()
}

fn rev_of(value: &Value) -> u64 {
    value["rev"].as_u64().expect("rev")
}

fn auto(engine: &mut Engine, doc: &str, rev: u64, extra: Value) -> u64 {
    let mut args = json!({ "doc": doc, "base_rev": rev });
    if let (Some(args), Some(extra)) = (args.as_object_mut(), extra.as_object()) {
        args.extend(extra.clone());
    }
    rev_of(&approved(engine, "anchors_auto", args))
}

#[test]
fn anchor_set_upserts_and_removes() {
    let dir = tempfile::tempdir().expect("tmp");
    let mut engine = engine_in(dir.path());
    let (doc, rev) = font(&mut engine);
    let done = ok(
        &mut engine,
        "anchor_set",
        json!({ "doc": doc, "base_rev": rev, "glyph": "H",
                "set": [{"name": "top", "x": 300, "y": 700}, {"name": "bottom", "x": 300, "y": 0}] }),
    );
    let rev = rev_of(&done);
    assert_eq!(
        anchors(&mut engine, &doc, "H"),
        [("top".into(), 300.0, 700.0), ("bottom".into(), 300.0, 0.0)]
    );
    let done = ok(
        &mut engine,
        "anchor_set",
        json!({ "doc": doc, "base_rev": rev, "glyph": "H",
                "set": [{"name": "top", "x": 310, "y": 720}], "remove": ["bottom"] }),
    );
    assert_eq!(
        anchors(&mut engine, &doc, "H"),
        [("top".into(), 310.0, 720.0)]
    );
    let missing = call(
        &mut engine,
        "anchor_set",
        json!({ "doc": doc, "base_rev": rev_of(&done), "glyph": "H", "remove": ["nope"] }),
    )
    .expect_err("unknown anchor");
    assert_eq!(missing.code, ErrorCode::NotFound);
}

#[test]
fn anchors_auto_places_bases_and_marks_by_box() {
    let dir = tempfile::tempdir().expect("tmp");
    let mut engine = engine_in(dir.path());
    let (doc, rev) = font(&mut engine);
    auto(&mut engine, &doc, rev, json!({}));
    assert_eq!(
        anchors(&mut engine, &doc, "H"),
        [("top".into(), 300.0, 700.0), ("bottom".into(), 300.0, 0.0)]
    );
    // The gap is 4% of the em: 40 units.
    assert_eq!(
        anchors(&mut engine, &doc, "acutecomb"),
        [("_top".into(), 250.0, 710.0), ("top".into(), 250.0, 850.0)]
    );
    assert_eq!(
        anchors(&mut engine, &doc, "cedillacomb"),
        [
            ("_bottom".into(), 250.0, -10.0),
            ("bottom".into(), 250.0, -200.0)
        ]
    );
    assert_eq!(
        anchors(&mut engine, &doc, "f_i"),
        [
            ("top_1".into(), 275.0, 700.0),
            ("top_2".into(), 725.0, 700.0),
            ("bottom_1".into(), 275.0, 0.0),
            ("bottom_2".into(), 725.0, 0.0)
        ]
    );
}

#[test]
fn anchors_auto_keeps_existing_unless_replace() {
    let dir = tempfile::tempdir().expect("tmp");
    let mut engine = engine_in(dir.path());
    let (doc, rev) = font(&mut engine);
    let done = ok(
        &mut engine,
        "anchor_set",
        json!({ "doc": doc, "base_rev": rev, "glyph": "H",
                "set": [{"name": "top", "x": 280, "y": 760}, {"name": "ogonek", "x": 500, "y": 0}] }),
    );
    let rev = auto(&mut engine, &doc, rev_of(&done), json!({ "glyphs": ["H"] }));
    let kept = anchors(&mut engine, &doc, "H");
    assert!(kept.contains(&("top".into(), 280.0, 760.0)), "{kept:?}");
    assert!(kept.contains(&("bottom".into(), 300.0, 0.0)), "{kept:?}");
    auto(
        &mut engine,
        &doc,
        rev,
        json!({ "glyphs": ["H"], "replace": true }),
    );
    let replaced = anchors(&mut engine, &doc, "H");
    assert!(
        replaced.contains(&("top".into(), 300.0, 700.0)),
        "{replaced:?}"
    );
    // Anchors the rule does not make are kept either way.
    assert!(
        replaced.contains(&("ogonek".into(), 500.0, 0.0)),
        "{replaced:?}"
    );
}

fn transforms(engine: &mut Engine, doc: &str, glyph: &str) -> Vec<(String, f64, f64)> {
    let got = ok(engine, "glyph_get", json!({ "doc": doc, "glyph": glyph }));
    got["glyph"]["components"]
        .as_array()
        .expect("components")
        .iter()
        .map(|c| {
            (
                c["base"].as_str().expect("base").to_owned(),
                c["transform"]["dx"].as_f64().expect("dx"),
                c["transform"]["dy"].as_f64().expect("dy"),
            )
        })
        .collect()
}

#[test]
fn compose_by_anchor_matches_compose_above() {
    let dir = tempfile::tempdir().expect("tmp");
    let mut engine = engine_in(dir.path());
    let (doc, rev) = font(&mut engine);
    let rev = auto(&mut engine, &doc, rev, json!({}));
    let done = ok(
        &mut engine,
        "glyph_compose",
        json!({ "doc": doc, "base_rev": rev, "name": "H.box", "base": "H",
                "marks": [{"glyph": "acutecomb", "position": "above"}] }),
    );
    ok(
        &mut engine,
        "glyph_compose",
        json!({ "doc": doc, "base_rev": rev_of(&done), "name": "H.anchor", "base": "H",
                "marks": [{"glyph": "acutecomb", "position": "anchor"}] }),
    );
    assert_eq!(
        transforms(&mut engine, &doc, "H.box"),
        transforms(&mut engine, &doc, "H.anchor")
    );
}

#[test]
fn second_mark_stacks_on_first_mark_top_and_the_composite_carries_anchors() {
    let dir = tempfile::tempdir().expect("tmp");
    let mut engine = engine_in(dir.path());
    let (doc, rev) = font(&mut engine);
    let rev = auto(&mut engine, &doc, rev, json!({}));
    ok(
        &mut engine,
        "glyph_compose",
        json!({ "doc": doc, "base_rev": rev, "name": "H.two", "base": "H",
                "marks": [{"glyph": "acutecomb", "position": "anchor"},
                          {"glyph": "acutecomb", "position": "anchor", "anchor": "top"}] }),
    );
    let placed = transforms(&mut engine, &doc, "H.two");
    // First: base top (300, 700) - mark _top (250, 710) = (50, -10).
    assert_eq!(placed[1], ("acutecomb".into(), 50.0, -10.0));
    // Second: on the first mark's top, (250 + 50, 850 - 10) - (250, 710).
    assert_eq!(placed[2], ("acutecomb".into(), 50.0, 130.0));
    let carried = anchors(&mut engine, &doc, "H.two");
    assert!(
        carried.contains(&("top".into(), 300.0, 980.0)),
        "{carried:?}"
    );
    assert!(
        carried.contains(&("bottom".into(), 300.0, 0.0)),
        "{carried:?}"
    );
}

#[test]
fn missing_anchor_is_not_found_with_a_reason() {
    let dir = tempfile::tempdir().expect("tmp");
    let mut engine = engine_in(dir.path());
    let (doc, rev) = font(&mut engine);
    let error = call(
        &mut engine,
        "glyph_compose",
        json!({ "doc": doc, "base_rev": rev, "name": "Hacute", "base": "H",
                "marks": [{"glyph": "acutecomb", "position": "anchor", "anchor": "top"}] }),
    )
    .expect_err("no anchors yet");
    assert_eq!(error.code, ErrorCode::NotFound);
    assert_eq!(error.details["reason"], json!("anchor_missing"));
    assert_eq!(error.details["anchor"], json!("_top"));
}

#[test]
fn features_set_rejects_invalid_code_and_keeps_the_document() {
    let dir = tempfile::tempdir().expect("tmp");
    let mut engine = engine_in(dir.path());
    let (doc, rev) = font(&mut engine);
    let error = call(
        &mut engine,
        "features_set",
        json!({ "doc": doc, "base_rev": rev,
                "code": "feature liga {\n    sub f i by fi;\n} liga;\n" }),
    )
    .expect_err("unknown glyph");
    assert_eq!(error.code, ErrorCode::InvalidArgument);
    assert_eq!(error.details["reason"], json!("fea_invalid"));
    assert_eq!(error.details["diagnostics"][0]["line"], json!(2));
    assert_eq!(error.details["diagnostics"][0]["column"], json!(16));
    let got = ok(&mut engine, "features_get", json!({ "doc": doc }));
    assert_eq!(rev_of(&got), rev);
    assert_eq!(got["code"], json!(""));

    let include = call(
        &mut engine,
        "features_set",
        json!({ "doc": doc, "base_rev": rev, "code": "include(../../secret.fea);" }),
    )
    .expect_err("include");
    assert_eq!(include.details["reason"], json!("fea_invalid"));
    let message = include.details["diagnostics"][0]["message"]
        .as_str()
        .expect("message");
    assert!(message.contains("include is not allowed"), "{message}");
}

#[test]
fn features_get_lists_origins_and_generate_changes_nothing() {
    let dir = tempfile::tempdir().expect("tmp");
    let mut engine = engine_in(dir.path());
    let (doc, rev) = font(&mut engine);
    let rev = auto(&mut engine, &doc, rev, json!({}));
    let done = ok(
        &mut engine,
        "glyph_create",
        json!({ "doc": doc, "base_rev": rev, "name": "H.ss01", "advance_width": 600,
                "svg_path": rect(50.0, 0.0, 550.0, 650.0) }),
    );
    let done = ok(
        &mut engine,
        "features_set",
        json!({ "doc": doc, "base_rev": rev_of(&done),
                "code": "feature ss02 { sub H by n; } ss02;" }),
    );
    let rev = rev_of(&done);
    let got = ok(&mut engine, "features_get", json!({ "doc": doc }));
    let origin = |tag: &str| -> Option<String> {
        got["features"]
            .as_array()
            .expect("features")
            .iter()
            .find(|f| f["tag"] == json!(tag))
            .map(|f| f["origin"].as_str().expect("origin").to_owned())
    };
    assert_eq!(origin("ss01").as_deref(), Some("automatic"));
    assert_eq!(origin("liga").as_deref(), Some("automatic"));
    assert_eq!(origin("ss02").as_deref(), Some("manual"));
    assert_eq!(origin("mark").as_deref(), Some("fontc"));
    assert_eq!(origin("mkmk").as_deref(), Some("fontc"));
    assert!(
        got["combined"]
            .as_str()
            .expect("combined")
            .contains("feature ss02")
    );

    let generated = ok(&mut engine, "features_generate", json!({ "doc": doc }));
    assert_eq!(rev_of(&generated), rev);
    assert!(
        generated["fea"]
            .as_str()
            .expect("fea")
            .contains("sub \\f \\i by \\f_i;")
    );
}

#[test]
fn a_deleted_glyph_used_by_feature_code_fails_validate_and_export() {
    let dir = tempfile::tempdir().expect("tmp");
    let mut engine = engine_in(dir.path());
    let (doc, rev) = font(&mut engine);
    let done = ok(
        &mut engine,
        "features_set",
        json!({ "doc": doc, "base_rev": rev, "code": "feature ss03 { sub H by n; } ss03;" }),
    );
    let deleted = approved(
        &mut engine,
        "glyph_delete",
        json!({ "doc": doc, "base_rev": rev_of(&done), "glyphs": ["n"] }),
    );
    let report = ok(&mut engine, "validate", json!({ "doc": doc }));
    let finding = report["report"]["findings"]
        .as_array()
        .expect("findings")
        .iter()
        .find(|f| f["check"] == json!("features.invalid"))
        .cloned()
        .expect("features.invalid");
    assert_eq!(finding["severity"], json!("error"));
    assert!(
        finding["message"]
            .as_str()
            .expect("message")
            .contains("line 1")
    );

    let path = dir.path().join("out.ttf");
    let error = call(
        &mut engine,
        "export_font",
        json!({ "doc": doc, "base_rev": rev_of(&deleted), "format": "ttf", "path": path }),
    )
    .expect_err("feature code no longer compiles");
    assert_eq!(error.code, ErrorCode::CompileFailed);
    assert_eq!(error.details["reason"], json!("fea_invalid"));
    assert!(!path.exists());
}

#[test]
fn a_mark_without_a_base_anchor_warns() {
    let dir = tempfile::tempdir().expect("tmp");
    let mut engine = engine_in(dir.path());
    let (doc, rev) = font(&mut engine);
    ok(
        &mut engine,
        "anchor_set",
        json!({ "doc": doc, "base_rev": rev, "glyph": "acutecomb",
                "set": [{"name": "_top", "x": 250, "y": 710}] }),
    );
    let report = ok(&mut engine, "validate", json!({ "doc": doc }));
    let finding = report["report"]["findings"]
        .as_array()
        .expect("findings")
        .iter()
        .find(|f| f["check"] == json!("anchors.mark_unattached"))
        .cloned()
        .expect("anchors.mark_unattached");
    assert_eq!(finding["severity"], json!("warning"));
}

#[test]
fn clearing_written_feature_code_needs_approval() {
    // Review finding: erasing hand-written feature code is destructive and
    // asks for a plan under the default policy, as features_set says.
    let dir = tempfile::tempdir().expect("tmp");
    let mut engine = engine_in(dir.path());
    let (doc, rev) = font(&mut engine);
    let code = "languagesystem DFLT dflt;\n";
    let written = ok(
        &mut engine,
        "features_set",
        json!({ "doc": doc, "base_rev": rev, "code": code }),
    );
    let rev = rev_of(&written);
    let error = call(
        &mut engine,
        "features_set",
        json!({ "doc": doc, "base_rev": rev, "code": "" }),
    )
    .expect_err("clearing written code needs approval");
    assert_eq!(error.code, ErrorCode::ApprovalRequired, "{error:?}");
    let got = ok(&mut engine, "features_get", json!({ "doc": doc }));
    assert_eq!(got["code"], json!(code));
    // Writing code where there was none, or toggling `automatic`, does not.
    let toggled = ok(
        &mut engine,
        "features_set",
        json!({ "doc": doc, "base_rev": rev, "automatic": false }),
    );
    assert!(rev_of(&toggled) > rev);
}

#[test]
fn glyph_compose_describes_composing_by_anchors() {
    // Review finding: agents find tools by their descriptions, and composing
    // by anchors is this milestone's main path.
    let description = forma_engine::find("glyph_compose")
        .expect("registered")
        .description;
    for needle in ["\"anchor\"", "`anchor`", "anchor_missing", "carries"] {
        assert!(description.contains(needle), "{needle}: {description}");
    }
    assert!(description.chars().count() <= 1000, "{description}");
}
