//! Milestone 2.6, acceptance criteria 3 to 5 (spec
//! `docs/superpowers/specs/2026-12-01-hito2-6-fuente-lista-para-produccion-design.md`):
//! an agent makes a font ready for apps through MCP, in both protocol eras:
//! license and vendor, lowercase from an image, the line fitted, `validate`
//! with the `app` target, TTF and WOFF2.
//!
//! The sheet is drawn by the test from Patrick Hand (OFL,
//! `tests/fixtures/patrick-hand`): capitals, lowercase, figures and `& @ €`.
//!
//! When `FORMA_ACCEPTANCE_OUT` names a folder, the legacy-era run leaves
//! `hito2-6.ttf`, `hito2-6.woff2` and `hito2-6-expected.json` there for
//! `tools/oracle/verify_hito2_6.py`. Format of `hito2-6-expected.json`:
//! `family`, `upm`, `fs_type`, `names` (`{id: text}`; name 5 is compared by
//! its start) and `sample` (the text measured in Chrome).

mod mcp_common;

use std::path::Path;
use std::time::{Duration, Instant};

use forma_bench::Degradation;
use forma_bench::degrade::finish;
use forma_bench::render_font::rows_scene;
use mcp_common::{call, close, connect, is_legacy, legacy, modern, path_text, with_timeout_for};
use read_fonts::{FontRef, TableProvider};
use rmcp::ClientLifecycleMode;
use rstest::rstest;
use serde_json::{Value, json};

const FAMILY: &str = "Forma Hand";
const ROWS: [&str; 8] = [
    "ABCDEFGHI",
    "JKLMNOPQR",
    "STUVWXYZ",
    "abcdefghi",
    "jklmnopqr",
    "stuvwxyz",
    "0123456789",
    "&@€",
];
const COPYRIGHT: &str = "Copyright 2026 The FORMA Authors";
const DESIGNER: &str = "The FORMA Authors";
const MANUFACTURER: &str = "FORMA";
const SAMPLE: &str = "Hamburgefonstiv ÁÉÍÓÚÑ áéíóúñ 0123";

#[rstest]
#[case::legacy(legacy())]
#[case::modern(modern())]
#[tokio::test]
async fn production_font_scenario(#[case] mode: ClientLifecycleMode) {
    with_timeout_for(
        "production_font_scenario",
        Duration::from_secs(600),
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

async fn scenario(mode: ClientLifecycleMode) {
    let started = Instant::now();
    let legacy = is_legacy(&mode);
    let (client, root) = connect(mode, &[]).await;
    let root = root.path();
    let scene = rows_scene("patrick-hand", 120, &ROWS).expect("the sheet");
    let (bytes, extension, _) = finish(scene, Degradation::None).expect("render the sheet");
    let image = root.join(format!("sheet.{extension}"));
    std::fs::write(&image, bytes).expect("write the sheet");

    // 1. document_create.
    let created = call(
        &client,
        "document_create",
        json!({ "family_name": FAMILY, "units_per_em": 1000 }),
    )
    .await
    .ok();
    let doc = created["doc"].as_str().expect("doc").to_owned();
    let rev = rev_of(&created);

    // 2. font_set_info: the OFL, the vendor and the people.
    let info = call(
        &client,
        "font_set_info",
        json!({ "doc": doc, "base_rev": rev, "license_preset": "ofl-1.1", "vendor_id": "FRMA",
                "designer": DESIGNER, "copyright": COPYRIGHT, "manufacturer": MANUFACTURER }),
    )
    .await
    .ok();
    let rev = rev_of(&info);

    // 3. font_from_image: capitals and lowercase (latin-es-en by default).
    let args = json!({ "doc": doc, "base_rev": rev, "path": path_text(&image),
                       "layout": ROWS });
    let made = call(&client, "font_from_image", args).await;
    let made = if made.is_error {
        // Under the prompted policy a change this large asks for its plan.
        let error = made.json.expect("error");
        assert_eq!(error["code"], json!("APPROVAL_REQUIRED"), "{error}");
        let token = error["details"]["plan"]["plan_token"]
            .as_str()
            .expect("plan token")
            .to_owned();
        call(&client, "plan_commit", json!({ "plan_token": token }))
            .await
            .ok()
    } else {
        made.json.expect("result")
    };
    let rev = rev_of(&made);
    let charset = call(
        &client,
        "charset_check",
        json!({ "doc": doc, "profile": "latin-es-en" }),
    )
    .await
    .ok();
    assert_eq!(charset["covered"], charset["required"], "{charset}");

    // 4. metrics_fit: the line already fits; fitting again changes nothing.
    let fitted = call(
        &client,
        "metrics_fit",
        json!({ "doc": doc, "base_rev": rev }),
    )
    .await
    .ok();
    let ratio = fitted["line_height_ratio"].as_f64().expect("ratio");
    assert!((1.2..=1.3).contains(&ratio), "{fitted}");
    let rev = rev_of(&fitted);

    // 5. validate for apps: no errors.
    let validated = call(&client, "validate", json!({ "doc": doc, "target": "app" }))
        .await
        .ok();
    assert_eq!(validated["report"]["errors"], json!(0), "{validated}");

    // 6. export_font TTF and WOFF2.
    let ttf_path = root.join("hito2-6.ttf");
    let woff2_path = root.join("hito2-6.woff2");
    for (format, path) in [("ttf", &ttf_path), ("woff2", &woff2_path)] {
        let exported = call(
            &client,
            "export_font",
            json!({ "doc": doc, "base_rev": rev, "format": format, "path": path_text(path) }),
        )
        .await
        .ok();
        assert_eq!(rev_of(&exported), rev, "{exported}");
    }
    let ttf = std::fs::read(&ttf_path).expect("the TTF");
    let font = FontRef::new(&ttf).expect("a readable font");
    let os2 = font.os2().expect("OS/2");
    let hhea = font.hhea().expect("hhea");
    assert_eq!(os2.fs_type(), 0, "installable");
    assert_eq!(os2.ach_vend_id().to_be_bytes(), *b"FRMA");
    assert_eq!(
        i32::from(os2.s_typo_ascender()),
        i32::from(hhea.ascender().to_i16())
    );

    if legacy && let Some(out) = std::env::var_os("FORMA_ACCEPTANCE_OUT") {
        let inspected = call(&client, "document_inspect", json!({ "doc": doc }))
            .await
            .ok();
        let license = inspected["info"]["license"]
            .as_str()
            .expect("license")
            .trim_end()
            .to_owned();
        write_acceptance(Path::new(&out), root, &license);
    }
    eprintln!("[hito2.6] scenario took {:?}", started.elapsed());
    close(client).await;
}

fn write_acceptance(out: &Path, root: &Path, license: &str) {
    std::fs::create_dir_all(out)
        .unwrap_or_else(|error| panic!("cannot create {}: {error}", out.display()));
    for file in ["hito2-6.ttf", "hito2-6.woff2"] {
        std::fs::copy(root.join(file), out.join(file))
            .unwrap_or_else(|error| panic!("cannot copy {file}: {error}"));
    }
    let expected = json!({
        "family": FAMILY,
        "upm": 1000,
        "fs_type": 0,
        "names": {
            "0": COPYRIGHT,
            "1": FAMILY,
            "5": "Version 1.000",
            "8": MANUFACTURER,
            "9": DESIGNER,
            "13": license,
            "14": "https://openfontlicense.org",
        },
        "sample": SAMPLE,
    });
    std::fs::write(
        out.join("hito2-6-expected.json"),
        serde_json::to_string_pretty(&expected).expect("json"),
    )
    .expect("write hito2-6-expected.json");
}
