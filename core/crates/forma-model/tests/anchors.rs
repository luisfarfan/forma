//! Anchors on layers and the font's feature code (format v5).

use std::collections::BTreeMap;
use std::sync::Arc;

use forma_model::{
    Anchor, EntityKey, Features, Font, Glyph, GlyphId, Layer, MAX_ANCHORS_PER_LAYER,
    MAX_FEATURE_CODE_BYTES, ModelError, is_valid_anchor_name,
};
use uuid::Uuid;

fn anchor(name: &str, x: f64, y: f64) -> Anchor {
    Anchor {
        name: name.to_owned(),
        x,
        y,
    }
}

fn font_with_anchors(anchors: Vec<Anchor>) -> Font {
    let mut font = Font::new("Test", 1000);
    let master = font.default_master().id;
    let id = GlyphId(Uuid::from_u128(1));
    let mut layers = BTreeMap::new();
    layers.insert(
        master,
        Layer {
            advance_width: 500.0,
            paths: Vec::new(),
            components: Vec::new(),
            anchors,
        },
    );
    let glyph = Glyph {
        id,
        name: "A".to_owned(),
        unicodes: vec![0x41],
        export: true,
        layers,
        provenance: None,
    };
    Arc::make_mut(&mut font.glyphs).insert(id, Arc::new(glyph));
    font.glyph_order.push(id);
    font
}

#[test]
fn anchors_round_trip_through_json() {
    let font = font_with_anchors(vec![anchor("top", 250.0, 700.0), anchor("_top", 1.5, -2.0)]);
    let json = serde_json::to_string(&font).expect("serializes");
    assert!(json.contains("\"anchors\""));
    let back: Font = serde_json::from_str(&json).expect("parses");
    assert_eq!(back, font);
    assert_eq!(back.validate_invariants(), Ok(()));
}

#[test]
fn a_layer_without_anchors_omits_them() {
    let font = font_with_anchors(Vec::new());
    let json = serde_json::to_string(&font).expect("serializes");
    assert!(!json.contains("anchors"));
}

#[test]
fn anchor_names_follow_the_glyph_name_rules() {
    for ok in ["top", "_top", "top_1", "caret_2", "a.b"] {
        assert!(is_valid_anchor_name(ok), "{ok}");
    }
    let long = "x".repeat(64);
    for bad in ["", "to p", "tóp", long.as_str()] {
        assert!(!is_valid_anchor_name(bad), "{bad}");
    }
    let font = font_with_anchors(vec![anchor("to p", 0.0, 0.0)]);
    assert!(matches!(
        font.validate_invariants(),
        Err(ModelError::InvalidAnchor { .. })
    ));
}

#[test]
fn duplicate_anchor_in_a_layer_is_rejected() {
    let font = font_with_anchors(vec![anchor("top", 0.0, 0.0), anchor("top", 1.0, 1.0)]);
    assert!(matches!(
        font.validate_invariants(),
        Err(ModelError::DuplicateAnchor { .. })
    ));
}

#[test]
fn non_finite_or_far_anchor_is_rejected() {
    for (x, y) in [(f64::NAN, 0.0), (0.0, f64::INFINITY), (40_000.0, 0.0)] {
        let font = font_with_anchors(vec![anchor("top", x, y)]);
        assert!(
            matches!(
                font.validate_invariants(),
                Err(ModelError::InvalidAnchor { .. })
            ),
            "{x} {y}"
        );
    }
}

#[test]
fn too_many_anchors_are_rejected() {
    let anchors = (0..=MAX_ANCHORS_PER_LAYER)
        .map(|i| anchor(&format!("a{i}"), 0.0, 0.0))
        .collect();
    let font = font_with_anchors(anchors);
    assert!(matches!(
        font.validate_invariants(),
        Err(ModelError::TooManyAnchors { .. })
    ));
}

#[test]
fn features_default_is_omitted_from_json() {
    let font = Font::new("Test", 1000);
    assert_eq!(font.features, Features::default());
    assert!(font.features.automatic);
    assert!(font.features.code.is_empty());
    let json = serde_json::to_string(&font).expect("serializes");
    assert!(!json.contains("features"));

    let mut custom = font.clone();
    custom.features = Features {
        code: "feature liga { sub f i by f_i; } liga;".to_owned(),
        automatic: false,
    };
    let json = serde_json::to_string(&custom).expect("serializes");
    let back: Font = serde_json::from_str(&json).expect("parses");
    assert_eq!(back.features, custom.features);
}

#[test]
fn feature_code_over_the_limit_is_rejected() {
    let mut font = Font::new("Test", 1000);
    font.features.code = "#".repeat(MAX_FEATURE_CODE_BYTES + 1);
    assert!(matches!(
        font.validate_invariants(),
        Err(ModelError::FeatureCodeTooLong(_))
    ));
}

#[test]
fn features_entity_key_round_trips() {
    assert_eq!(EntityKey::Features.to_string(), "features");
    assert_eq!("features".parse::<EntityKey>(), Ok(EntityKey::Features));
}
