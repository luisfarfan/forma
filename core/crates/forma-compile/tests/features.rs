//! Anchors, categories and features in the compiled binary (ADR 0013):
//! `GDEF` classes from FORMA's categories, `mark` from the anchors, zero
//! advance for marks, and `GSUB` features from glyph names.

mod common;

use common::{add_glyph, demo_font, edit_glyph, rect, svg};
use forma_compile::{CompileError, OutputFormat, compile};
use forma_model::{Anchor, Font};
use read_fonts::tables::gdef::GlyphClassDef;
use read_fonts::tables::gpos::PositionLookup;
use read_fonts::types::{GlyphId16, Tag};
use read_fonts::{FontRef, TableProvider};

fn anchor(name: &str, x: f64, y: f64) -> Anchor {
    Anchor {
        name: name.into(),
        x,
        y,
    }
}

/// The demo font with anchors on `A` and `o`, an `acutecomb` mark, an
/// `A.ss01` alternate and an `n_o` ligature.
fn featured() -> Font {
    let mut font = demo_font();
    for (name, x, y) in [("A", 306.0, 700.0), ("o", 250.0, 500.0)] {
        let id = font.glyph_by_name(name).expect("glyph").id;
        edit_glyph(&mut font, id, |glyph| {
            for layer in glyph.layers.values_mut() {
                layer.anchors = vec![anchor("top", x, y)];
            }
        });
    }
    let mark = add_glyph(
        &mut font,
        "acutecomb",
        &[0x301],
        200.0,
        svg(&[rect(40.0, 740.0, 160.0, 840.0)]),
    );
    edit_glyph(&mut font, mark, |glyph| {
        for layer in glyph.layers.values_mut() {
            layer.anchors = vec![anchor("_top", 100.0, 710.0), anchor("top", 100.0, 840.0)];
        }
    });
    add_glyph(
        &mut font,
        "A.ss01",
        &[],
        612.5,
        svg(&[rect(50.0, 0.0, 560.0, 650.0)]),
    );
    add_glyph(
        &mut font,
        "n_o",
        &[],
        1000.0,
        svg(&[rect(50.0, 0.0, 950.0, 500.0)]),
    );
    font
}

fn gid(font: &FontRef, name: &str) -> GlyphId16 {
    let post = font.post().expect("post");
    (0..font.maxp().expect("maxp").num_glyphs())
        .map(GlyphId16::new)
        .find(|&gid| post.glyph_name(gid) == Some(name))
        .unwrap_or_else(|| panic!("no glyph {name}"))
}

#[test]
fn gdef_classes_follow_forma_categories() {
    let (bytes, _) = compile(&featured(), OutputFormat::Ttf).expect("compiles");
    let font = FontRef::new(&bytes).expect("parses");
    let classes = font
        .gdef()
        .expect("GDEF")
        .glyph_class_def()
        .expect("class def")
        .expect("class def");
    let class = |name: &str| GlyphClassDef::new(classes.get(gid(&font, name)));
    assert_eq!(class("acutecomb"), GlyphClassDef::Mark);
    assert_eq!(class("n_o"), GlyphClassDef::Ligature);
    assert_eq!(class("A"), GlyphClassDef::Base);
}

#[test]
fn compiled_font_has_mark_lookups_from_anchors() {
    let (bytes, _) = compile(&featured(), OutputFormat::Ttf).expect("compiles");
    let font = FontRef::new(&bytes).expect("parses");
    let gpos = font.gpos().expect("GPOS");
    let features = gpos.feature_list().expect("features");
    let tags: Vec<Tag> = features
        .feature_records()
        .iter()
        .map(|record| record.feature_tag())
        .collect();
    assert!(tags.contains(&Tag::new(b"mark")), "{tags:?}");
    assert!(tags.contains(&Tag::new(b"mkmk")), "{tags:?}");
    let lookups = gpos.lookup_list().expect("lookups");
    let has_mark_to_base = lookups
        .lookups()
        .iter()
        .any(|lookup| matches!(lookup, Ok(PositionLookup::MarkToBase(_))));
    assert!(has_mark_to_base);
}

#[test]
fn marks_export_with_zero_advance() {
    let (bytes, _) = compile(&featured(), OutputFormat::Ttf).expect("compiles");
    let font = FontRef::new(&bytes).expect("parses");
    let hmtx = font.hmtx().expect("hmtx");
    assert_eq!(hmtx.advance(gid(&font, "acutecomb").into()), Some(0));
    assert_eq!(hmtx.advance(gid(&font, "A").into()), Some(613));
}

#[test]
fn liga_and_ss01_come_from_names() {
    let (bytes, _) = compile(&featured(), OutputFormat::Ttf).expect("compiles");
    let font = FontRef::new(&bytes).expect("parses");
    let gsub = font.gsub().expect("GSUB");
    let tags: Vec<Tag> = gsub
        .feature_list()
        .expect("features")
        .feature_records()
        .iter()
        .map(|record| record.feature_tag())
        .collect();
    for tag in [b"ss01", b"liga", b"aalt"] {
        assert!(tags.contains(&Tag::new(tag)), "{tags:?}");
    }
}

#[test]
fn invalid_stored_fea_fails_the_compilation() {
    let mut font = featured();
    font.features.code = "feature ss02 {\n  sub A by Nope;\n} ss02;\n".into();
    match compile(&font, OutputFormat::Ttf) {
        Err(CompileError::Features(diagnostics)) => {
            assert_eq!((diagnostics[0].line, diagnostics[0].column), (2, 12));
        }
        other => panic!("{:?}", other.map(|_| ())),
    }
}
