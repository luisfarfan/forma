//! `SetAnchors` and `SetFeatures`.

mod common;

use common::{base_font, by_name, glyph, id_of, layer};
use std::collections::BTreeSet;

use forma_edit::{Command, EditError, mark_design_changes};
use forma_model::{
    Anchor, EntityKey, Features, Font, MasterId, Provenance, ProvenanceDetail, Review, Source,
};

fn apply(font: &Font, cmd: &Command) -> Result<(Font, BTreeSet<EntityKey>), EditError> {
    let (mut next, touched) = forma_edit::apply(font, cmd)?;
    mark_design_changes(font, &mut next, &touched)?;
    Ok((next, touched))
}

fn anchor(name: &str, x: f64, y: f64) -> Anchor {
    Anchor {
        name: name.into(),
        x,
        y,
    }
}

fn set_anchors(name: &str, anchors: Vec<Anchor>) -> Command {
    Command::SetAnchors {
        glyph: by_name(name),
        master: None,
        anchors,
    }
}

#[test]
fn set_anchors_replaces_the_set_and_touches_the_glyph() {
    let font = base_font();
    let (next, touched) = apply(
        &font,
        &set_anchors(
            "A",
            vec![anchor("top", 300.0, 700.0), anchor("bottom", 300.0, 0.0)],
        ),
    )
    .expect("set");
    assert_eq!(
        touched,
        BTreeSet::from([EntityKey::Glyph(id_of(&font, "A"))])
    );
    assert_eq!(layer(&next, "A").anchors.len(), 2);
    let (next, _) = apply(&next, &set_anchors("A", vec![anchor("top", 1.0, 2.0)])).expect("set");
    assert_eq!(layer(&next, "A").anchors, vec![anchor("top", 1.0, 2.0)]);
    // The same set again changes nothing.
    let (_, again) = apply(&next, &set_anchors("A", vec![anchor("top", 1.0, 2.0)])).expect("set");
    assert!(again.is_empty());
}

#[test]
fn setting_anchors_keeps_an_approval() {
    let font = base_font();
    let mut provenance = Provenance::pending(
        Source::Traced,
        1,
        ProvenanceDetail::Traced {
            image_sha256: "00".repeat(32),
            candidates: vec![0],
            px_rect: [0.0, 0.0, 10.0, 10.0],
            iou_mask: 0.99,
            hausdorff_p95_px: None,
            topology_ok: None,
            attempt: None,
            isoline: None,
        },
    );
    provenance.review = Review::Approved;
    provenance.approved_geometry = Some(forma_geometry::design_hash(&font, glyph(&font, "A")));
    let (font, _) = apply(
        &font,
        &Command::SetProvenance {
            glyph: by_name("A"),
            provenance: Some(provenance),
        },
    )
    .expect("approve");
    let (next, _) =
        apply(&font, &set_anchors("A", vec![anchor("top", 300.0, 700.0)])).expect("set");
    let provenance = glyph(&next, "A").provenance.as_ref().expect("provenance");
    assert_eq!(provenance.review, Review::Approved);
    assert!(!provenance.edited);
}

#[test]
fn invalid_anchor_sets_are_refused() {
    let font = base_font();
    for anchors in [
        vec![anchor("top", 0.0, 0.0), anchor("top", 1.0, 1.0)],
        vec![anchor("t op", 0.0, 0.0)],
        vec![anchor("top", f64::NAN, 0.0)],
    ] {
        assert!(matches!(
            apply(&font, &set_anchors("A", anchors)),
            Err(EditError::InvalidArgument(_))
        ));
    }
    let missing = Command::SetAnchors {
        glyph: by_name("A"),
        master: Some(MasterId::new()),
        anchors: Vec::new(),
    };
    assert!(matches!(
        apply(&font, &missing),
        Err(EditError::NotFound(_))
    ));
}

#[test]
fn lsb_shift_moves_the_anchors_with_the_outline() {
    let font = base_font();
    let (font, _) =
        apply(&font, &set_anchors("A", vec![anchor("top", 300.0, 700.0)])).expect("set");
    let (next, _) = apply(
        &font,
        &Command::SetMetrics {
            glyph: by_name("A"),
            master: None,
            advance_width: None,
            lsb: Some(50.0),
            rsb: None,
        },
    )
    .expect("lsb");
    // The outline started at x = 100: it moved 50 units left, and so did the anchor.
    assert_eq!(layer(&next, "A").anchors, vec![anchor("top", 250.0, 700.0)]);
}

#[test]
fn set_features_touches_only_the_features_entity() {
    let font = base_font();
    let code = "feature ss01 { sub A by B; } ss01;".to_owned();
    let cmd = Command::SetFeatures {
        code: Some(code.clone()),
        automatic: Some(false),
    };
    let (next, touched) = apply(&font, &cmd).expect("set");
    assert_eq!(touched, BTreeSet::from([EntityKey::Features]));
    assert_eq!(
        next.features,
        Features {
            code,
            automatic: false
        }
    );
    let (_, again) = apply(&next, &cmd).expect("set again");
    assert!(again.is_empty());
    let only_auto = Command::SetFeatures {
        code: None,
        automatic: Some(true),
    };
    let (back, _) = apply(&next, &only_auto).expect("auto");
    assert!(back.features.automatic);
    assert_eq!(back.features.code, next.features.code);
}

#[test]
fn set_features_needs_something_to_set() {
    let font = base_font();
    let nothing = Command::SetFeatures {
        code: None,
        automatic: None,
    };
    assert!(matches!(
        apply(&font, &nothing),
        Err(EditError::InvalidArgument(_))
    ));
}
