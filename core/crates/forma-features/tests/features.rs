//! GDEF categories, generated features and feature code checks.

use std::collections::BTreeMap;
use std::sync::Arc;

use forma_features::{Category, categories, check, combine, generate, manual_tags};
use forma_model::{Anchor, Font, Glyph, GlyphId, Layer, Node, NodeKind, Path, PathId};

/// A font with one square glyph per `(name, code points, anchors)`.
fn font(glyphs: &[(&str, &[u32], &[&str])]) -> Font {
    let mut font = Font::new("Test", 1000);
    let master = font.default_master().id;
    for (n, (name, unicodes, anchors)) in glyphs.iter().enumerate() {
        let corner = |x: f64, y: f64| Node {
            x,
            y,
            kind: NodeKind::Line,
            smooth: false,
        };
        let layer = Layer {
            advance_width: 500.0,
            paths: vec![Path {
                id: PathId(0),
                closed: true,
                nodes: vec![
                    corner(50.0, 0.0),
                    corner(450.0, 0.0),
                    corner(450.0, 600.0),
                    corner(50.0, 600.0),
                ],
            }],
            components: Vec::new(),
            anchors: anchors
                .iter()
                .map(|a| Anchor {
                    name: (*a).to_owned(),
                    x: 250.0,
                    y: 600.0,
                })
                .collect(),
        };
        let id = GlyphId(uuid::Uuid::from_u128(n as u128 + 1));
        let glyph = Glyph {
            id,
            name: (*name).to_owned(),
            unicodes: unicodes.to_vec(),
            export: true,
            layers: BTreeMap::from([(master, layer)]),
            provenance: None,
        };
        Arc::make_mut(&mut font.glyphs).insert(id, Arc::new(glyph));
        font.glyph_order.push(id);
    }
    font
}

fn rules(font: &Font, tag: &str) -> Vec<String> {
    generate(font)
        .features
        .into_iter()
        .find(|f| f.tag == tag)
        .map(|f| f.rules)
        .unwrap_or_default()
}

#[test]
fn marks_ligatures_and_bases_get_their_category() {
    let font = font(&[
        ("A", &[0x41], &["top"]),
        ("f", &[0x66], &[]),
        ("i", &[0x69], &[]),
        ("acutecomb", &[0x301], &["_top", "top"]),
        ("f_i", &[], &[]),
        ("f_x", &[], &[]),
        ("A.ss01", &[], &[]),
    ]);
    let cats = categories(&font);
    assert_eq!(cats["A"], Category::Base);
    assert_eq!(cats["acutecomb"], Category::Mark);
    assert_eq!(cats["f_i"], Category::Ligature);
    // `x` is not a glyph, so `f_x` is not a ligature of the font.
    assert_eq!(cats["f_x"], Category::Base);
    assert_eq!(cats["A.ss01"], Category::Base);
}

#[test]
fn unexported_glyphs_have_no_category_and_feed_no_feature() {
    let mut font = font(&[("A", &[0x41], &[]), ("A.ss01", &[], &[])]);
    let id = font.glyph_by_name("A.ss01").map(|g| g.id).expect("glyph");
    Arc::make_mut(Arc::make_mut(&mut font.glyphs).get_mut(&id).expect("glyph")).export = false;
    assert!(!categories(&font).contains_key("A.ss01"));
    assert!(rules(&font, "ss01").is_empty());
}

#[test]
fn suffixes_generate_their_features() {
    let font = font(&[
        ("A", &[0x41], &[]),
        ("a", &[0x61], &[]),
        ("one", &[0x31], &[]),
        ("hyphen", &[0x2d], &[]),
        ("A.ss01", &[], &[]),
        ("A.ss20", &[], &[]),
        ("a.alt", &[], &[]),
        ("a.sc", &[], &[]),
        ("hyphen.case", &[], &[]),
        ("one.onum", &[], &[]),
        ("one.tnum", &[], &[]),
    ]);
    assert_eq!(rules(&font, "ss01"), ["sub \\A by \\A.ss01;"]);
    assert_eq!(rules(&font, "ss20"), ["sub \\A by \\A.ss20;"]);
    assert_eq!(rules(&font, "salt"), ["sub \\a by \\a.alt;"]);
    assert_eq!(rules(&font, "smcp"), ["sub \\a by \\a.sc;"]);
    assert_eq!(rules(&font, "c2sc"), ["sub \\A by \\a.sc;"]);
    assert_eq!(rules(&font, "case"), ["sub \\hyphen by \\hyphen.case;"]);
    assert_eq!(rules(&font, "onum"), ["sub \\one by \\one.onum;"]);
    assert_eq!(rules(&font, "tnum"), ["sub \\one by \\one.tnum;"]);
    assert_eq!(
        rules(&font, "aalt"),
        ["sub \\A from [\\A.ss01 \\A.ss20];", "sub \\a by \\a.alt;"]
    );
    let fea = generate(&font).fea;
    assert!(fea.starts_with("languagesystem DFLT dflt;\nlanguagesystem latn dflt;\n"));
    // aalt comes first, as the feature file specification requires.
    let aalt = fea.find("feature aalt").expect("aalt");
    let case = fea.find("feature case").expect("case");
    assert!(aalt < case);
    assert!(check(&fea, &names(&font)).is_empty(), "{fea}");
}

#[test]
fn ligatures_longest_first() {
    let font = font(&[
        ("f", &[0x66], &[]),
        ("i", &[0x69], &[]),
        ("l", &[0x6c], &[]),
        ("f_i", &[], &[]),
        ("f_f_i", &[], &[]),
        ("f_l.dlig", &[], &[]),
        ("f_l", &[], &[]),
    ]);
    assert_eq!(
        rules(&font, "liga"),
        [
            "sub \\f \\f \\i by \\f_f_i;",
            "sub \\f \\i by \\f_i;",
            "sub \\f \\l by \\f_l;"
        ]
    );
    assert_eq!(rules(&font, "dlig"), ["sub \\f \\l by \\f_l.dlig;"]);
}

#[test]
fn alternate_without_base_is_skipped() {
    let font = font(&[("A", &[0x41], &[]), ("B.ss01", &[], &[])]);
    let generated = generate(&font);
    assert!(rules(&font, "ss01").is_empty());
    assert!(
        generated
            .skipped
            .iter()
            .any(|s| s.glyph == "B.ss01" && s.reason.contains("B"))
    );
}

#[test]
fn manual_feature_replaces_automatic_tag() {
    let mut font = font(&[
        ("A", &[0x41], &[]),
        ("B", &[0x42], &[]),
        ("A.ss01", &[], &[]),
        ("A.ss02", &[], &[]),
    ]);
    font.features.code = "languagesystem latn TRK;\nfeature ss01 { sub A by B; } ss01;\n".into();
    assert_eq!(
        manual_tags(&font.features.code),
        ["ss01".to_owned()].into_iter().collect()
    );
    let fea = combine(&font).expect("combines");
    assert_eq!(fea.matches("feature ss01").count(), 1);
    assert!(fea.contains("sub A by B;"));
    assert!(fea.contains("feature ss02"));
    // The language systems of the manual code join the header.
    let header_end = fea.find("feature").expect("a feature");
    assert!(fea[..header_end].contains("languagesystem latn TRK;"));
    assert_eq!(fea.matches("languagesystem latn TRK;").count(), 1);

    font.features.automatic = false;
    let fea = combine(&font).expect("combines");
    assert!(!fea.contains("feature ss02"));
}

#[test]
fn include_is_rejected_with_position() {
    let code = "languagesystem DFLT dflt;\ninclude(other.fea);\n";
    let diagnostics = check(code, &["A"]);
    assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    assert_eq!(diagnostics[0].line, 2);
    assert!(diagnostics[0].message.contains("include"));
}

#[test]
fn unknown_glyph_is_reported_with_line_and_column() {
    let code = "feature liga {\n    sub A B by AB;\n} liga;\n";
    let diagnostics = check(code, &["A", "B"]);
    assert!(!diagnostics.is_empty());
    let first = &diagnostics[0];
    assert_eq!((first.line, first.column), (2, 16), "{diagnostics:?}");
    assert!(first.message.contains("AB"), "{diagnostics:?}");
}

#[test]
fn invalid_stored_code_fails_combine() {
    let mut font = font(&[("A", &[0x41], &[])]);
    font.features.code = "feature ss01 { sub A by Missing; } ss01;".into();
    assert!(combine(&font).is_err());
}

#[test]
fn names_that_feature_code_cannot_spell_are_skipped() {
    let font = font(&[
        ("A", &[0x41], &[]),
        ("A#.ss01", &[], &[]),
        ("A.ss01", &[], &[]),
    ]);
    let generated = generate(&font);
    assert!(generated.skipped.iter().any(|s| s.glyph == "A#.ss01"));
    assert!(check(&generated.fea, &names(&font)).is_empty());
}

fn names(font: &Font) -> Vec<&str> {
    font.glyph_order
        .iter()
        .filter_map(|id| font.glyphs.get(id))
        .map(|g| g.name.as_str())
        .collect()
}
