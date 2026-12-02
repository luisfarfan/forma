//! "Gota Demo" (Milestone 3, criterion 6): the original liquid sheet goes
//! through `font_from_image` into a font with traced marks, alternates and
//! a ligature that work through the automatic features.

use forma_bench::Degradation;
use forma_bench::degrade::finish;
use forma_bench::liquid::{LAYOUT, NAMED, liquid_sheet};
use forma_engine::{Engine, EngineConfig, ErrorCode, ToolOutput};
use forma_model::Actor;
use serde_json::{Value, json};

fn ok(engine: &mut Engine, tool: &str, args: Value) -> Value {
    let actor = Actor::Agent("test".into());
    let out = match engine.call(&actor, tool, args) {
        Ok(out) => out,
        Err(error) if error.code == ErrorCode::ApprovalRequired => {
            let token = error.details["plan"]["plan_token"].clone();
            engine
                .call(&actor, "plan_commit", json!({ "plan_token": token }))
                .unwrap_or_else(|error| panic!("plan_commit failed: {error:?}"))
        }
        Err(error) => panic!("{tool} failed: {error:?}"),
    };
    match out {
        ToolOutput::Json(value) => value,
        ToolOutput::Image { summary, .. } => summary,
    }
}

fn shaped(engine: &mut Engine, doc: &str, text: &str, features: &[&str]) -> Vec<String> {
    ok(
        engine,
        "text_shape",
        json!({ "doc": doc, "text": text, "features": features }),
    )["glyphs"]
        .as_array()
        .expect("glyphs")
        .iter()
        .map(|g| g["glyph"].as_str().expect("glyph").to_owned())
        .collect()
}

#[test]
fn the_liquid_sheet_becomes_gota_demo() {
    let dir = tempfile::tempdir().expect("tmp");
    let (bytes, extension, _) = finish(liquid_sheet(), Degradation::None).expect("render");
    let image = dir.path().join(format!("gota.{extension}"));
    std::fs::write(&image, bytes).expect("write");
    let mut engine = Engine::new(EngineConfig {
        allowed_roots: vec![dir.path().to_path_buf()],
        ..EngineConfig::default()
    });
    let doc = ok(
        &mut engine,
        "document_create",
        json!({ "family_name": "Gota Demo" }),
    )["doc"]
        .as_str()
        .expect("doc")
        .to_owned();
    let extra: Vec<Value> = NAMED
        .iter()
        .enumerate()
        .map(|(index, name)| json!({ "row": 3, "index": index, "name": name }))
        .collect();
    let made = ok(
        &mut engine,
        "font_from_image",
        json!({ "doc": doc, "base_rev": 0, "path": image, "layout": LAYOUT,
                "extra": extra, "profile": "unicase-es" }),
    );
    let stage = |name: &str| -> Value {
        made["stages"]
            .as_array()
            .and_then(|s| s.iter().find(|s| s["name"] == name))
            .cloned()
            .unwrap_or_else(|| panic!("no stage {name}: {made}"))
    };
    assert_eq!(
        stage("trace")["counts"]["glyphs"],
        json!(26 + 5 + 3),
        "{made}"
    );
    assert!(
        stage("anchors")["counts"]["glyphs"].as_u64() > Some(30),
        "{made}"
    );
    for name in [
        "Aacute",
        "Eacute",
        "Iacute",
        "Oacute",
        "Uacute",
        "Ntilde",
        "Udieresis",
    ] {
        let glyph = ok(
            &mut engine,
            "glyph_get",
            json!({ "doc": doc, "glyph": name }),
        );
        let anchors = glyph["glyph"]["anchors"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        assert!(
            anchors.iter().any(|a| a["name"] == "top"),
            "{name} was not composed by anchors: {glyph}"
        );
    }
    let mark = ok(
        &mut engine,
        "glyph_get",
        json!({ "doc": doc, "glyph": "acutecomb" }),
    );
    let anchors = mark["glyph"]["anchors"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    assert!(anchors.iter().any(|a| a["name"] == "_top"), "{mark}");

    assert_eq!(shaped(&mut engine, &doc, "A", &["ss01"]), ["A.ss01"]);
    assert_eq!(shaped(&mut engine, &doc, "R", &["ss01"]), ["R.ss01"]);
    assert_eq!(shaped(&mut engine, &doc, "TT", &[]), ["T_T"]);
    assert_eq!(shaped(&mut engine, &doc, "TT", &["-liga"]), ["T", "T"]);
    assert_eq!(
        shaped(&mut engine, &doc, "N\u{301}", &[]),
        ["N", "acutecomb"]
    );
    let report = ok(&mut engine, "validate", json!({ "doc": doc }));
    assert_eq!(report["report"]["errors"], json!(0), "{report}");
}
