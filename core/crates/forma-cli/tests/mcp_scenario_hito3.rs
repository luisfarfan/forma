//! Milestone 3, acceptance criteria 1, 2, 3 and 6 (spec
//! `docs/superpowers/specs/2026-12-02-hito3-anclas-y-features-design.md`):
//! an agent builds "Gota Demo", an original liquid font drawn by code
//! (`forma_bench::liquid`), through MCP in both protocol eras: the image to
//! a font with its marks composed by anchors, the license, the line fitted,
//! `validate` for apps, the alternates and the ligature shaped, TTF and
//! WOFF2.
//!
//! The legacy-era run also builds a mixed-case font from Patrick Hand (OFL,
//! `tests/fixtures/patrick-hand`) with `latin-es-en`, and when
//! `FORMA_ACCEPTANCE_OUT` names a folder leaves there `hito3-gota.ttf`,
//! `hito3-gota.woff2`, `hito3-latin.ttf`, their `-expected.json` for
//! `tools/oracle/verify_hito3.py`, and `hito3-proof.html`, the proof sheet
//! the owner approves by eye.

mod mcp_common;

use std::collections::BTreeMap;
use std::path::Path;
use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use forma_bench::Degradation;
use forma_bench::degrade::finish;
use forma_bench::liquid::{LAYOUT, NAMED, liquid_sheet};
use forma_bench::render_font::rows_scene;
use mcp_common::{call, close, connect, is_legacy, legacy, modern, path_text, with_timeout_for};
use rmcp::ClientLifecycleMode;
use rstest::rstest;
use serde_json::{Value, json};

const GOTA: &str = "Gota Demo";
const LATIN: &str = "Forma Hand Marks";
const LATIN_ROWS: [&str; 8] = [
    "ABCDEFGHI",
    "JKLMNOPQR",
    "STUVWXYZ",
    "abcdefghi",
    "jklmnopqr",
    "stuvwxyz",
    "0123456789",
    "&@€",
];
const MARKS: [&str; 5] = [
    "acutecomb",
    "gravecomb",
    "dieresiscomb",
    "tildecomb",
    "circumflexcomb",
];

#[rstest]
#[case::legacy(legacy())]
#[case::modern(modern())]
#[tokio::test]
async fn liquid_font_scenario(#[case] mode: ClientLifecycleMode) {
    with_timeout_for(
        "liquid_font_scenario",
        Duration::from_secs(900),
        scenario(mode),
    )
    .await;
}

/// The revision a result reports.
fn rev_of(value: &Value) -> u64 {
    value["rev"]
        .as_u64()
        .unwrap_or_else(|| panic!("no rev: {value}"))
}

/// Calls a mutating tool, committing its plan when the policy asks for one.
async fn mutate(client: &mcp_common::Client, tool: &str, args: Value) -> Value {
    let done = call(client, tool, args).await;
    if !done.is_error {
        return done.json.expect("result");
    }
    let error = done.json.expect("error");
    assert_eq!(error["code"], json!("APPROVAL_REQUIRED"), "{tool}: {error}");
    let token = error["details"]["plan"]["plan_token"]
        .as_str()
        .expect("plan token")
        .to_owned();
    call(client, "plan_commit", json!({ "plan_token": token }))
        .await
        .ok()
}

/// A glyph's anchors, by name.
type Anchors = BTreeMap<String, (f64, f64)>;

/// The anchors of a glyph, by name.
async fn anchors(client: &mcp_common::Client, doc: &str, glyph: &str) -> Anchors {
    let got = call(client, "glyph_get", json!({ "doc": doc, "glyph": glyph }))
        .await
        .ok();
    got["glyph"]["anchors"]
        .as_array()
        .map(|list| {
            list.iter()
                .map(|a| {
                    (
                        a["name"].as_str().expect("name").to_owned(),
                        (a["x"].as_f64().expect("x"), a["y"].as_f64().expect("y")),
                    )
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The glyph names `text_shape` gives `text` with `features`.
async fn shaped_names(
    client: &mcp_common::Client,
    doc: &str,
    text: &str,
    features: &[&str],
) -> Vec<String> {
    let shaped = call(
        client,
        "text_shape",
        json!({ "doc": doc, "text": text, "features": features }),
    )
    .await
    .ok();
    shaped["glyphs"]
        .as_array()
        .expect("glyphs")
        .iter()
        .map(|g| g["glyph"].as_str().expect("glyph").to_owned())
        .collect()
}

/// A mark case for the oracle: `base` followed by `marks`, with the offsets
/// the anchors give (each mark's `_x` on the `x` of the last mark that has
/// it, or of the base), checked against `text_shape` within one unit.
async fn mark_case(
    client: &mcp_common::Client,
    doc: &str,
    base: &str,
    chars: &str,
    marks: &[&str],
) -> Value {
    let shaped = call(client, "text_shape", json!({ "doc": doc, "text": chars }))
        .await
        .ok();
    let glyphs = shaped["glyphs"].as_array().expect("glyphs").clone();
    let names: Vec<&str> = glyphs
        .iter()
        .map(|g| g["glyph"].as_str().expect("glyph"))
        .collect();
    let mut expected_names = vec![base];
    expected_names.extend(marks);
    assert_eq!(names, expected_names, "{chars:?}: {shaped}");
    let advance = glyphs[0]["x_advance"].as_f64().expect("advance");
    let base_anchors = anchors(client, doc, base).await;
    let mut placed: Vec<(Anchors, (f64, f64))> = Vec::new();
    let mut positions = vec![json!([0, 0])];
    for mark in marks {
        let own = anchors(client, doc, mark).await;
        let attach = own
            .keys()
            .find_map(|name| name.strip_prefix('_'))
            .unwrap_or_else(|| panic!("{mark} has no attaching anchor: {own:?}"))
            .to_owned();
        let target = placed
            .iter()
            .rev()
            .find_map(|(a, (ox, oy))| a.get(&attach).map(|(x, y)| (x + ox, y + oy)))
            .or_else(|| base_anchors.get(&attach).copied())
            .unwrap_or_else(|| panic!("nothing offers {attach} for {mark}"));
        let (mx, my) = own[&format!("_{attach}")];
        let offset = (target.0 - mx, target.1 - my);
        positions.push(json!([(offset.0 - advance).round(), offset.1.round()]));
        placed.push((own, offset));
    }
    for (glyph, position) in glyphs.iter().zip(&positions) {
        for (key, index) in [("x_offset", 0), ("y_offset", 1)] {
            let got = glyph[key].as_f64().expect("offset");
            let want = position[index].as_f64().expect("expected");
            assert!(
                (got - want).abs() <= 1.0,
                "{chars:?}: {glyph} vs {position}"
            );
        }
    }
    json!({ "text": chars, "glyphs": expected_names, "positions": positions })
}

async fn scenario(mode: ClientLifecycleMode) {
    let started = Instant::now();
    let legacy = is_legacy(&mode);
    let (client, root) = connect(mode, &[]).await;
    let root = root.path();
    let (bytes, extension, _) = finish(liquid_sheet(), Degradation::None).expect("the sheet");
    let image = root.join(format!("gota.{extension}"));
    std::fs::write(&image, bytes).expect("write the sheet");

    // 1. document_create; 2. font_set_info with the OFL.
    let created = call(
        &client,
        "document_create",
        json!({ "family_name": GOTA, "units_per_em": 1000 }),
    )
    .await
    .ok();
    let doc = created["doc"].as_str().expect("doc").to_owned();
    let info = call(
        &client,
        "font_set_info",
        json!({ "doc": doc, "base_rev": rev_of(&created), "license_preset": "ofl-1.1",
                "vendor_id": "FRMA", "designer": "The FORMA Authors",
                "copyright": "Copyright 2026 The FORMA Authors" }),
    )
    .await
    .ok();

    // 3. font_from_image: the unicase alphabet, its marks and the named pieces.
    let extra: Vec<Value> = NAMED
        .iter()
        .enumerate()
        .map(|(index, name)| json!({ "row": 3, "index": index, "name": name }))
        .collect();
    let made = mutate(
        &client,
        "font_from_image",
        json!({ "doc": doc, "base_rev": rev_of(&info), "path": path_text(&image),
                "layout": LAYOUT, "extra": extra, "profile": "unicase-es" }),
    )
    .await;
    let rev = rev_of(&made);

    // 4. The accented capitals were composed by anchors: each carries the
    // `top` of its mark.
    for name in ["Aacute", "Eacute", "Iacute", "Oacute", "Uacute", "Ntilde"] {
        let carried = anchors(&client, &doc, name).await;
        assert!(
            carried.contains_key("top"),
            "{name} was not composed by anchors: {carried:?}"
        );
    }

    // 5. text_shape: ss01, liga and -liga.
    let substitutions = [
        ("A", vec!["ss01"], vec!["A.ss01"]),
        ("R", vec!["ss01"], vec!["R.ss01"]),
        ("TT", vec![], vec!["T_T"]),
        ("TT", vec!["-liga"], vec!["T", "T"]),
    ];
    let mut subs_expected = Vec::new();
    for (text, features, glyphs) in &substitutions {
        assert_eq!(
            &shaped_names(&client, &doc, text, features).await,
            glyphs,
            "{text} {features:?}"
        );
        subs_expected
            .push(json!({ "text": text, "features": features.join(","), "glyphs": glyphs }));
    }
    let mut marks = vec![
        mark_case(&client, &doc, "N", "N\u{301}", &["acutecomb"]).await,
        mark_case(&client, &doc, "X", "X\u{303}", &["tildecomb"]).await,
    ];
    marks.push(
        mark_case(
            &client,
            &doc,
            "X",
            "X\u{301}\u{308}",
            &["acutecomb", "dieresiscomb"],
        )
        .await,
    );

    // 6. metrics_fit, validate for apps, TTF and WOFF2.
    let fitted = call(
        &client,
        "metrics_fit",
        json!({ "doc": doc, "base_rev": rev }),
    )
    .await
    .ok();
    let rev = rev_of(&fitted);
    let validated = call(&client, "validate", json!({ "doc": doc, "target": "app" }))
        .await
        .ok();
    assert_eq!(validated["report"]["errors"], json!(0), "{validated}");
    for (format, file) in [("ttf", "hito3-gota.ttf"), ("woff2", "hito3-gota.woff2")] {
        let exported = call(
            &client,
            "export_font",
            json!({ "doc": doc, "base_rev": rev, "format": format,
                    "path": path_text(&root.join(file)) }),
        )
        .await
        .ok();
        assert_eq!(rev_of(&exported), rev, "{exported}");
    }
    let gota_expected = json!({
        "family": GOTA,
        "marks": marks,
        "substitutions": subs_expected,
        "marks_gdef": MARKS,
        "ligatures_gdef": ["T_T"],
        "aalt": true,
    });

    if legacy {
        let latin_expected = latin_font(&client, root).await;
        if let Some(out) = std::env::var_os("FORMA_ACCEPTANCE_OUT") {
            write_acceptance(Path::new(&out), root, &gota_expected, &latin_expected);
        }
    }
    eprintln!("[hito3] scenario took {:?}", started.elapsed());
    close(client).await;
}

/// The mixed-case font from Patrick Hand: lowercase marks by anchors and
/// stacked marks (criteria 1 and 2). Returns its expected file.
async fn latin_font(client: &mcp_common::Client, root: &Path) -> Value {
    let scene = rows_scene("patrick-hand", 120, &LATIN_ROWS).expect("the sheet");
    let (bytes, extension, _) = finish(scene, Degradation::None).expect("render the sheet");
    let image = root.join(format!("latin.{extension}"));
    std::fs::write(&image, bytes).expect("write the sheet");
    let created = call(
        client,
        "document_create",
        json!({ "family_name": LATIN, "units_per_em": 1000 }),
    )
    .await
    .ok();
    let doc = created["doc"].as_str().expect("doc").to_owned();
    let made = mutate(
        client,
        "font_from_image",
        json!({ "doc": doc, "base_rev": rev_of(&created), "path": path_text(&image),
                "layout": LATIN_ROWS }),
    )
    .await;
    let rev = rev_of(&made);
    for name in [
        "aacute", "eacute", "iacute", "oacute", "uacute", "ntilde", "Aacute", "Ntilde",
    ] {
        let carried = anchors(client, &doc, name).await;
        assert!(
            carried.contains_key("top"),
            "{name} was not composed by anchors: {carried:?}"
        );
    }
    let marks = vec![
        mark_case(client, &doc, "n", "n\u{301}", &["acutecomb"]).await,
        mark_case(client, &doc, "x", "x\u{303}", &["tildecomb"]).await,
        mark_case(
            client,
            &doc,
            "x",
            "x\u{301}\u{308}",
            &["acutecomb", "dieresiscomb"],
        )
        .await,
        // A mark on a precomposed letter rides on its propagated anchor.
        mark_case(client, &doc, "aacute", "\u{e1}\u{308}", &["dieresiscomb"]).await,
    ];
    let validated = call(client, "validate", json!({ "doc": doc })).await.ok();
    assert_eq!(validated["report"]["errors"], json!(0), "{validated}");
    let exported = call(
        client,
        "export_font",
        json!({ "doc": doc, "base_rev": rev, "format": "ttf",
                "path": path_text(&root.join("hito3-latin.ttf")) }),
    )
    .await
    .ok();
    assert_eq!(rev_of(&exported), rev, "{exported}");
    json!({
        "family": LATIN,
        "marks": marks,
        "substitutions": [],
        "marks_gdef": ["acutecomb", "tildecomb", "dieresiscomb"],
        "ligatures_gdef": [],
        "aalt": false,
    })
}

fn write_acceptance(out: &Path, root: &Path, gota: &Value, latin: &Value) {
    std::fs::create_dir_all(out)
        .unwrap_or_else(|error| panic!("cannot create {}: {error}", out.display()));
    for file in ["hito3-gota.ttf", "hito3-gota.woff2", "hito3-latin.ttf"] {
        std::fs::copy(root.join(file), out.join(file))
            .unwrap_or_else(|error| panic!("cannot copy {file}: {error}"));
    }
    for (file, value) in [
        ("hito3-gota-expected.json", gota),
        ("hito3-latin-expected.json", latin),
    ] {
        std::fs::write(
            out.join(file),
            serde_json::to_string_pretty(value).expect("json"),
        )
        .unwrap_or_else(|error| panic!("cannot write {file}: {error}"));
    }
    let woff2 = std::fs::read(root.join("hito3-gota.woff2")).expect("the WOFF2");
    std::fs::write(
        out.join("hito3-proof.html"),
        proof_page(&STANDARD.encode(woff2)),
    )
    .expect("write hito3-proof.html");
}

/// The proof sheet: the alphabet, the accented capitals, the alternates
/// with and without ss01, the ligature with and without liga, and marks
/// typed after their letter. One self-contained page.
fn proof_page(woff2_base64: &str) -> String {
    let line = |label: &str, text: &str, settings: &str| {
        format!(
            "<section><h2>{label}</h2><p style=\"font-feature-settings: {settings}\">{text}</p></section>\n"
        )
    };
    let mut body = String::new();
    body.push_str(&line("Alfabeto", "ABCDEFGHIJKLMNOPQRSTUVWXYZ", "normal"));
    body.push_str(&line(
        "Acentuadas (compuestas por anclas)",
        "ÁÉÍÓÚÑÜ",
        "normal",
    ));
    body.push_str(&line(
        "Marcas tecleadas tras la letra (mark y mkmk)",
        "N\u{301} X\u{303} O\u{308} A\u{300} E\u{302} X\u{301}\u{308}",
        "normal",
    ));
    body.push_str(&line("Sin ss01", "ARRASTRAR", "'ss01' 0"));
    body.push_str(&line("Con ss01", "ARRASTRAR", "'ss01' 1"));
    body.push_str(&line("Con liga (T_T)", "OTTO ATTILA", "'liga' 1"));
    body.push_str(&line("Sin liga", "OTTO ATTILA", "'liga' 0"));
    format!(
        "<!DOCTYPE html>\n<html lang=\"es\"><head><meta charset=\"utf-8\">\
         <title>Gota Demo: hoja de prueba</title><style>\
         @font-face {{ font-family: 'Gota Demo'; src: url(data:font/woff2;base64,{woff2_base64}) format('woff2'); }}\
         body {{ font-family: system-ui, sans-serif; margin: 2rem; }}\
         h2 {{ font-size: 0.9rem; color: #555; font-weight: normal; margin: 1.5rem 0 0; }}\
         p {{ font-family: 'Gota Demo'; font-size: 64px; margin: 0.3rem 0; }}\
         </style></head><body><h1>Gota Demo</h1>\
         <p style=\"font-family: system-ui; font-size: 1rem\">Fuente original dibujada por código \
         (FORMA, Hito 3). OFL. Revisa acentos, alternativas y la ligadura.</p>\n{body}</body></html>\n"
    )
}
