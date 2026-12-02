//! `font_set_info`: license metadata, vendor and embedding permissions
//! (milestone 2.6).

use forma_engine::{Engine, EngineConfig, ErrorCode, ToolError, ToolOutput};
use forma_model::Actor;
use serde_json::{Value, json};

fn engine() -> Engine {
    Engine::new(EngineConfig::default())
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

#[track_caller]
fn err(engine: &mut Engine, tool: &str, args: Value) -> ToolError {
    match call(engine, tool, args) {
        Ok(value) => panic!("{tool} succeeded unexpectedly: {value}"),
        Err(error) => error,
    }
}

fn new_doc(engine: &mut Engine) -> String {
    let created = ok(engine, "document_create", json!({ "family_name": "Test" }));
    created["doc"].as_str().expect("doc").to_owned()
}

fn info(engine: &mut Engine, doc: &str) -> Value {
    ok(engine, "document_inspect", json!({ "doc": doc }))["info"].clone()
}

fn set(engine: &mut Engine, doc: &str, rev: u64, fields: Value) -> Result<Value, ToolError> {
    let mut args = fields;
    args["doc"] = json!(doc);
    args["base_rev"] = json!(rev);
    call(engine, "font_set_info", args)
}

#[test]
fn license_preset_ofl_sets_notice_and_url() {
    let mut engine = engine();
    let doc = new_doc(&mut engine);
    set(&mut engine, &doc, 0, json!({ "license_preset": "ofl-1.1" })).expect("preset");
    let info = info(&mut engine, &doc);
    let license = info["license"].as_str().expect("license");
    assert!(
        license.starts_with(
            "This Font Software is licensed under the SIL Open Font License, Version 1.1."
        ),
        "{license}"
    );
    assert!(license.contains("SIL OPEN FONT LICENSE Version 1.1 - 26 February 2007"));
    assert!(
        license
            .trim_end()
            .ends_with("OTHER DEALINGS IN THE FONT SOFTWARE.")
    );
    assert_eq!(info["license_url"], json!("https://openfontlicense.org"));
    // Installable is the default, so it is not even stored.
    assert!(info.get("embedding").is_none_or(|e| e == "installable"));
}

#[test]
fn all_rights_reserved_preset_restricts_embedding() {
    let mut engine = engine();
    let doc = new_doc(&mut engine);
    set(&mut engine, &doc, 0, json!({ "license_preset": "ofl-1.1" })).expect("ofl");
    set(
        &mut engine,
        &doc,
        1,
        json!({ "license_preset": "all-rights-reserved" }),
    )
    .expect("arr");
    let info = info(&mut engine, &doc);
    assert_eq!(info["embedding"], json!("preview_print"));
    assert!(info.get("license").is_none_or(Value::is_null));
    assert!(info.get("license_url").is_none_or(Value::is_null));
}

#[test]
fn explicit_license_overrides_preset() {
    let mut engine = engine();
    let doc = new_doc(&mut engine);
    set(
        &mut engine,
        &doc,
        0,
        json!({ "license_preset": "ofl-1.1", "license": "My own words",
                "embedding": "editable" }),
    )
    .expect("set");
    let info = info(&mut engine, &doc);
    assert_eq!(info["license"], json!("My own words"));
    assert_eq!(info["license_url"], json!("https://openfontlicense.org"));
    assert_eq!(info["embedding"], json!("editable"));
}

#[test]
fn metadata_fields_set_and_remove() {
    let mut engine = engine();
    let doc = new_doc(&mut engine);
    let done = set(
        &mut engine,
        &doc,
        0,
        json!({ "vendor_id": "FRMA", "manufacturer": "FORMA",
                "manufacturer_url": "https://github.com/luisfarfan/forma",
                "designer_url": "https://example.org", "description": "Test",
                "trademark": "None", "sample_text": "Hola" }),
    )
    .expect("set");
    assert_eq!(done["touched"], json!(["font_info"]));
    assert_eq!(done["rev"], json!(1));
    let got = info(&mut engine, &doc);
    assert_eq!(got["vendor_id"], json!("FRMA"));
    assert_eq!(got["sample_text"], json!("Hola"));
    // An empty string removes a text field, as for copyright and designer.
    set(
        &mut engine,
        &doc,
        1,
        json!({ "vendor_id": "", "trademark": "" }),
    )
    .expect("remove");
    let got = info(&mut engine, &doc);
    assert!(got.get("vendor_id").is_none_or(Value::is_null));
    assert!(got.get("trademark").is_none_or(Value::is_null));
    assert_eq!(got["manufacturer"], json!("FORMA"));
}

#[test]
fn vendor_id_must_be_one_to_four_printable_ascii() {
    let mut engine = engine();
    let doc = new_doc(&mut engine);
    for bad in ["ABCDE", "ÁBC", "A\tB"] {
        let error = set(&mut engine, &doc, 0, json!({ "vendor_id": bad })).unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidArgument, "{bad:?}: {error:?}");
    }
    set(&mut engine, &doc, 0, json!({ "vendor_id": "FRM" })).expect("three characters");
}

#[test]
fn license_text_has_a_length_limit() {
    let mut engine = engine();
    let doc = new_doc(&mut engine);
    let long = "x".repeat(16 * 1024 + 1);
    let error = err(
        &mut engine,
        "font_set_info",
        json!({ "doc": doc, "base_rev": 0, "license": long }),
    );
    assert_eq!(error.code, ErrorCode::LimitExceeded, "{error:?}");
    set(
        &mut engine,
        &doc,
        0,
        json!({ "license": "x".repeat(16 * 1024) }),
    )
    .expect("at the limit");
}

#[test]
fn nothing_to_set_is_still_invalid() {
    let mut engine = engine();
    let doc = new_doc(&mut engine);
    let error = set(&mut engine, &doc, 0, json!({})).unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidArgument);
}

#[test]
fn metadata_change_is_undoable() {
    let mut engine = engine();
    let doc = new_doc(&mut engine);
    set(
        &mut engine,
        &doc,
        0,
        json!({ "license_preset": "ofl-1.1", "family_name": "New" }),
    )
    .expect("set");
    ok(&mut engine, "history_undo", json!({ "doc": doc }));
    let got = info(&mut engine, &doc);
    assert!(got.get("license").is_none_or(Value::is_null));
    assert_eq!(got["family_name"], json!("Test"));
}

#[test]
fn validate_target_app_adds_the_app_checks() {
    let mut engine = engine();
    let doc = new_doc(&mut engine);
    let checks = |report: &Value| -> Vec<String> {
        report["report"]["findings"]
            .as_array()
            .expect("findings")
            .iter()
            .map(|f| f["check"].as_str().expect("check").to_owned())
            .collect()
    };
    let plain = ok(&mut engine, "validate", json!({ "doc": doc }));
    assert!(!checks(&plain).iter().any(|c| c.starts_with("app.")));
    let app = ok(
        &mut engine,
        "validate",
        json!({ "doc": doc, "target": "app" }),
    );
    let app_checks = checks(&app);
    assert!(
        app_checks.contains(&"app.license_missing".to_owned()),
        "{app_checks:?}"
    );
    assert!(
        app_checks.contains(&"app.line_height_tight".to_owned()),
        "{app_checks:?}"
    );
    set(
        &mut engine,
        &doc,
        0,
        json!({ "license_preset": "ofl-1.1", "vendor_id": "FRMA" }),
    )
    .expect("set");
    let app = ok(
        &mut engine,
        "validate",
        json!({ "doc": doc, "target": "app" }),
    );
    assert!(!checks(&app).contains(&"app.license_missing".to_owned()));
}

#[test]
fn charset_check_knows_the_latin_profiles() {
    let mut engine = engine();
    let doc = new_doc(&mut engine);
    for (profile, required) in [
        ("unicase-es", 119),
        ("latin-es-en", 126),
        ("latin-west", 218),
    ] {
        let done = ok(
            &mut engine,
            "charset_check",
            json!({ "doc": doc, "profile": profile }),
        );
        assert_eq!(done["required"], json!(required), "{profile}");
    }
    let error = err(
        &mut engine,
        "charset_check",
        json!({ "doc": doc, "profile": "klingon" }),
    );
    assert_eq!(error.code, ErrorCode::InvalidArgument);
    assert!(
        error
            .message
            .contains("unicase-es, latin-es-en, latin-west"),
        "{}",
        error.message
    );
}

#[test]
fn name_text_has_a_total_budget() {
    let mut engine = engine();
    let doc = new_doc(&mut engine);
    let long = |c: char| -> String { std::iter::repeat_n(c, 16_000).collect() };
    // Each field is within its limit; together they would not fit the name
    // table (at most 64 KiB of UTF-16).
    let error = set(
        &mut engine,
        &doc,
        0,
        json!({ "license": long('a'), "description": long('b'), "trademark": long('c'),
                "sample_text": long('d'), "manufacturer": long('e') }),
    )
    .unwrap_err();
    assert_eq!(error.code, ErrorCode::LimitExceeded, "{error:?}");
    assert!(
        info(&mut engine, &doc)
            .get("license")
            .is_none_or(Value::is_null)
    );
    // Built up over several calls, the one past the budget is refused.
    let medium = |c: char| -> String { std::iter::repeat_n(c, 12_000).collect() };
    set(&mut engine, &doc, 0, json!({ "license": medium('a') })).expect("first");
    set(&mut engine, &doc, 1, json!({ "description": medium('b') })).expect("second");
    let error = set(&mut engine, &doc, 2, json!({ "copyright": medium('c') })).unwrap_err();
    assert_eq!(error.code, ErrorCode::LimitExceeded, "{error:?}");
}

#[test]
fn older_text_fields_have_the_field_limit() {
    let mut engine = engine();
    let doc = new_doc(&mut engine);
    let long = "x".repeat(16 * 1024 + 1);
    for field in ["copyright", "designer", "family_name", "style_name"] {
        let mut fields = json!({});
        fields[field] = json!(long);
        let error = set(&mut engine, &doc, 0, fields).unwrap_err();
        assert_eq!(error.code, ErrorCode::LimitExceeded, "{field}: {error:?}");
    }
}

#[test]
fn vendor_id_follows_the_opentype_tag_rule() {
    let mut engine = engine();
    let doc = new_doc(&mut engine);
    // A tag starts with a non-space and has spaces only at its end.
    for bad in [" AB", "A B"] {
        let error = set(&mut engine, &doc, 0, json!({ "vendor_id": bad })).unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidArgument, "{bad:?}: {error:?}");
    }
    set(&mut engine, &doc, 0, json!({ "vendor_id": "AB " })).expect("trailing space");
    assert_eq!(info(&mut engine, &doc)["vendor_id"], json!("AB"));
    // Only spaces: no vendor, as the empty string.
    set(&mut engine, &doc, 1, json!({ "vendor_id": "   " })).expect("spaces");
    assert!(
        info(&mut engine, &doc)
            .get("vendor_id")
            .is_none_or(Value::is_null)
    );
}

#[test]
fn glyph_synthesize_knows_the_latin_profiles() {
    let mut engine = engine();
    let doc = new_doc(&mut engine);
    let unknown = err(
        &mut engine,
        "glyph_synthesize",
        json!({ "doc": doc, "base_rev": 0, "profile": "klingon" }),
    );
    assert!(
        unknown
            .message
            .contains("unicase-es, latin-es-en, latin-west"),
        "{}",
        unknown.message
    );
    for profile in ["latin-es-en", "latin-west"] {
        // An empty font has no style to measure, but the profile is known.
        let error = err(
            &mut engine,
            "glyph_synthesize",
            json!({ "doc": doc, "base_rev": 0, "profile": profile }),
        );
        assert!(
            !error.message.contains("unknown profile"),
            "{profile}: {}",
            error.message
        );
    }
}
