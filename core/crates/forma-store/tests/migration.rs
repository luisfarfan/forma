//! Formats v2 (components and kerning) and v3 (glyph provenance), and the
//! migration of v1 and v2 documents.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use forma_model::{
    Component, Font, FontId, Glyph, GlyphId, KernRef, KernSide, KerningGroup, KerningGroupId,
    Layer, MasterId, Node, NodeKind, Transform,
};
use forma_model::{Path as Contour, PathId};
use forma_store::{
    FORMAT_VERSION, READABLE_VERSIONS, StoreError, load, migrate_font_document,
    migrate_glyph_document, save,
};
use rusqlite::Connection;
use serde_json::{Value, json};
use tempfile::TempDir;
use uuid::Uuid;

fn fixtures_v1() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/v1")
}

fn corner(x: f64, y: f64) -> Node {
    Node {
        x,
        y,
        kind: NodeKind::Line,
        smooth: false,
    }
}

fn layer(advance_width: f64, size: f64) -> Layer {
    Layer {
        anchors: Vec::new(),
        advance_width,
        paths: vec![Contour {
            id: PathId(1),
            closed: true,
            nodes: vec![
                corner(50.0, 0.0),
                corner(50.0 + size, 0.0),
                corner(50.0 + size, size),
                corner(50.0, size),
            ],
        }],
        components: Vec::new(),
    }
}

/// A fixed three-glyph font, as format v1 stored it (no components, no
/// kerning). Every id is fixed so that the fixtures are reproducible.
fn sample_v1_font() -> Font {
    let master = MasterId(Uuid::from_u128(0x10));
    let mut font = Font::new("Fixture", 1000);
    font.id = FontId(Uuid::from_u128(0x1));
    font.masters[0].id = master;
    let mut glyphs = BTreeMap::new();
    let mut order = Vec::new();
    for (n, (name, unicode, size)) in [
        ("A", 0x41u32, 600.0),
        ("B", 0x42, 550.0),
        ("space", 0x20, 0.0),
    ]
    .into_iter()
    .enumerate()
    {
        let id = GlyphId(Uuid::from_u128(0x100 + n as u128));
        let mut layers = BTreeMap::new();
        let layer = if size == 0.0 {
            Layer {
                anchors: Vec::new(),
                advance_width: 250.0,
                paths: Vec::new(),
                components: Vec::new(),
            }
        } else {
            layer(700.0, size)
        };
        layers.insert(master, layer);
        glyphs.insert(
            id,
            Arc::new(Glyph {
                id,
                name: name.to_owned(),
                unicodes: vec![unicode],
                export: true,
                layers,
                provenance: None,
            }),
        );
        order.push(id);
    }
    font.glyphs = Arc::new(glyphs);
    font.glyph_order = order;
    font
}

/// Writes the v1 fixtures. Run once, while the format was still version 1:
/// `cargo test -p forma-store --test migration -- --ignored generate_v1_fixtures`.
/// The output is versioned and must keep loading forever.
#[test]
#[ignore = "generates the committed v1 fixtures; only meaningful with FORMAT_VERSION 1"]
fn generate_v1_fixtures() {
    let dir = fixtures_v1();
    std::fs::create_dir_all(&dir).unwrap();
    let font = sample_v1_font();
    forma_store::save(&font, &dir.join("doc.forma")).unwrap();
    forma_store::save(&font, &dir.join("doc.formapackage")).unwrap();
}

fn fixtures_v2() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/v2")
}

/// Writes the v2 fixtures. Run once, while the format was still version 2:
/// `cargo test -p forma-store --test migration -- --ignored generate_v2_fixtures`.
/// The output is versioned and must keep loading forever.
#[test]
#[ignore = "generates the committed v2 fixtures; only meaningful with FORMAT_VERSION 2"]
fn generate_v2_fixtures() {
    let dir = fixtures_v2();
    std::fs::create_dir_all(&dir).unwrap();
    let font = sample_v2_font();
    forma_store::save(&font, &dir.join("doc.forma")).unwrap();
    forma_store::save(&font, &dir.join("doc.formapackage")).unwrap();
}

fn fixtures_v3() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/v3")
}

/// The v2 sample with a traced, approved glyph: what a version 3 document
/// adds (provenance). Every id is fixed so that the fixtures are
/// reproducible.
fn sample_v3_font() -> Font {
    use forma_model::{Provenance, ProvenanceDetail, Review, Source};
    let mut font = sample_v2_font();
    let mut glyphs = (*font.glyphs).clone();
    let a = GlyphId(Uuid::from_u128(0x100));
    let mut glyph = (*glyphs[&a]).clone();
    let mut provenance = Provenance::pending(
        Source::Traced,
        1,
        ProvenanceDetail::Traced {
            image_sha256: "ab".repeat(32),
            candidates: vec![3, 4],
            px_rect: [1.0, 2.0, 30.5, 40.0],
            iou_mask: 0.991,
            hausdorff_p95_px: Some(0.4),
            topology_ok: Some(true),
            attempt: Some("subpixel".into()),
            isoline: Some(0.5),
        },
    );
    provenance.review = Review::Approved;
    provenance.approved_geometry = Some("ab".repeat(32));
    glyph.provenance = Some(provenance);
    glyphs.insert(a, Arc::new(glyph));
    font.glyphs = Arc::new(glyphs);
    font
}

/// Writes the v3 fixtures. Run once, while the format was still version 3:
/// `cargo test -p forma-store --test migration -- --ignored generate_v3_fixtures`.
/// The output is versioned and must keep loading forever.
#[test]
#[ignore = "generates the committed v3 fixtures; only meaningful with FORMAT_VERSION 3"]
fn generate_v3_fixtures() {
    let dir = fixtures_v3();
    std::fs::create_dir_all(&dir).unwrap();
    let font = sample_v3_font();
    forma_store::save(&font, &dir.join("doc.forma")).unwrap();
    forma_store::save(&font, &dir.join("doc.formapackage")).unwrap();
}

fn fixtures_v4() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/v4")
}

/// The v3 sample with what a version 4 document adds: license metadata, a
/// vendor and a source label.
fn sample_v4_font() -> Font {
    let mut font = sample_v3_font();
    font.info.license = Some("SIL Open Font License, Version 1.1".into());
    font.info.vendor_id = Some("FRMA".into());
    font.info.embedding = forma_model::Embedding::Editable;
    font
}

/// Writes the v4 fixtures. Run once, while the format was still version 4:
/// `cargo test -p forma-store --test migration -- --ignored generate_v4_fixtures`.
/// The output is versioned and must keep loading forever.
#[test]
#[ignore = "generates the committed v4 fixtures; only meaningful with FORMAT_VERSION 4"]
fn generate_v4_fixtures() {
    let dir = fixtures_v4();
    std::fs::create_dir_all(&dir).unwrap();
    let font = sample_v4_font();
    forma_store::save(&font, &dir.join("doc.forma")).unwrap();
    forma_store::save(&font, &dir.join("doc.formapackage")).unwrap();
}

fn copy_dir(from: &std::path::Path, to: &std::path::Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

fn user_version(path: &std::path::Path) -> i64 {
    let conn = Connection::open(path).unwrap();
    conn.pragma_query_value(None, "user_version", |row| row.get(0))
        .unwrap()
}

fn manifest_version(path: &std::path::Path) -> i64 {
    let conn = Connection::open(path).unwrap();
    let text: String = conn
        .query_row(
            "SELECT value FROM manifest WHERE key = 'format_version'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    text.parse().unwrap()
}

/// The v1 sample plus a component, a kerning group and two pairs.
fn sample_v2_font() -> Font {
    let mut font = sample_v1_font();
    let master = font.masters[0].id;
    let a = GlyphId(Uuid::from_u128(0x100));
    let b = GlyphId(Uuid::from_u128(0x101));
    let space = GlyphId(Uuid::from_u128(0x102));
    // Glyph "space" gets a component of "A" (acyclic).
    let mut glyphs = (*font.glyphs).clone();
    let mut glyph = (*glyphs[&space]).clone();
    if let Some(layer) = glyph.layers.get_mut(&master) {
        layer.components.push(Component {
            base: a,
            transform: Transform {
                xx: 0.5,
                xy: 0.0,
                yx: 0.0,
                yy: 0.5,
                dx: 12.5,
                dy: -3.0,
            },
        });
    }
    glyphs.insert(space, Arc::new(glyph));
    font.glyphs = Arc::new(glyphs);
    let group = KerningGroupId(Uuid::from_u128(0x200));
    font.kerning.groups_mut().insert(
        group,
        KerningGroup {
            id: group,
            name: "round".to_owned(),
            side: KernSide::Second,
            members: vec![b],
        },
    );
    font.kerning
        .set_pair(master, KernRef::Glyph(b), KernRef::Glyph(a), Some(-30.0));
    font.kerning.set_pair(
        master,
        KernRef::Glyph(a),
        KernRef::Group(group),
        Some(-12.5),
    );
    font
}

#[test]
fn v1_forma_loads_and_saves_as_v5() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("doc.forma");
    std::fs::copy(fixtures_v1().join("doc.forma"), &path).unwrap();
    assert_eq!(user_version(&path), 1);

    let font = load(&path).unwrap();
    assert_eq!(font, sample_v1_font());
    save(&font, &path).unwrap();
    assert_eq!(user_version(&path), 5);
    assert_eq!(manifest_version(&path), 5);
    assert_eq!(load(&path).unwrap(), font);
    // The v1 original was kept, byte for byte.
    assert_eq!(
        std::fs::read(forma_store::backup_path(&path, 1)).unwrap(),
        std::fs::read(fixtures_v1().join("doc.forma")).unwrap()
    );
}

#[test]
fn v1_package_loads_and_saves_as_v5() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("doc.formapackage");
    copy_dir(&fixtures_v1().join("doc.formapackage"), &path);

    let font = load(&path).unwrap();
    assert_eq!(font, sample_v1_font());
    save(&font, &path).unwrap();
    let manifest: Value =
        serde_json::from_slice(&std::fs::read(path.join("manifest.json")).unwrap()).unwrap();
    assert_eq!(manifest["format_version"], json!(5));
    assert_eq!(load(&path).unwrap(), font);
    assert!(
        forma_store::backup_path(&path, 1)
            .join("manifest.json")
            .is_file()
    );
    // Same content: the font and glyph documents did not change.
    for file in [
        "font.json",
        "glyphs/A_.json",
        "glyphs/B_.json",
        "glyphs/space.json",
    ] {
        assert_eq!(
            std::fs::read(path.join(file)).unwrap(),
            std::fs::read(fixtures_v1().join("doc.formapackage").join(file)).unwrap(),
            "{file}"
        );
    }
}

#[test]
fn v6_is_rejected_with_unsupported_version() {
    let dir = TempDir::new().unwrap();

    let forma = dir.path().join("doc.forma");
    save(&sample_v2_font(), &forma).unwrap();
    Connection::open(&forma)
        .unwrap()
        .pragma_update(None, "user_version", 6)
        .unwrap();
    assert!(matches!(
        load(&forma),
        Err(StoreError::UnsupportedVersion(6))
    ));

    let package = dir.path().join("doc.formapackage");
    save(&sample_v2_font(), &package).unwrap();
    let manifest_path = package.join("manifest.json");
    let mut manifest: Value =
        serde_json::from_slice(&std::fs::read(&manifest_path).unwrap()).unwrap();
    manifest["format_version"] = json!(6);
    std::fs::write(&manifest_path, serde_json::to_vec(&manifest).unwrap()).unwrap();
    assert!(matches!(
        load(&package),
        Err(StoreError::UnsupportedVersion(6))
    ));
}

#[test]
fn versions_are_declared() {
    assert_eq!(FORMAT_VERSION, 5);
    assert_eq!(READABLE_VERSIONS, [1, 2, 3, 4, 5]);
}

#[test]
fn migrate_documents_are_pure() {
    let font_doc = json!({"id": "x", "units_per_em": 1000});
    let glyph_doc = json!({"id": "y", "layers": {}});
    for version in READABLE_VERSIONS {
        assert_eq!(
            migrate_font_document(version, font_doc.clone()).unwrap(),
            migrate_font_document(version, font_doc.clone()).unwrap()
        );
        assert_eq!(
            migrate_glyph_document(version, glyph_doc.clone()).unwrap(),
            migrate_glyph_document(version, glyph_doc.clone()).unwrap()
        );
    }
    // v5 -> v5 is the identity, and v1 to v4 -> v5 change nothing.
    for version in [1, 2, 3, 4, 5] {
        assert_eq!(
            migrate_font_document(version, font_doc.clone()).unwrap(),
            font_doc
        );
        assert_eq!(
            migrate_glyph_document(version, glyph_doc.clone()).unwrap(),
            glyph_doc
        );
    }
    assert_eq!(
        migrate_font_document(2, font_doc.clone()).unwrap(),
        font_doc
    );
    assert_eq!(
        migrate_glyph_document(2, glyph_doc.clone()).unwrap(),
        glyph_doc
    );
    assert_eq!(
        migrate_font_document(1, font_doc.clone()).unwrap(),
        font_doc
    );
    assert_eq!(
        migrate_glyph_document(1, glyph_doc.clone()).unwrap(),
        glyph_doc
    );
    assert!(matches!(
        migrate_font_document(6, font_doc),
        Err(StoreError::UnsupportedVersion(6))
    ));
    assert!(matches!(
        migrate_glyph_document(0, glyph_doc),
        Err(StoreError::Invalid(_))
    ));
}

#[test]
fn kerning_and_components_roundtrip_both_formats() {
    let font = sample_v2_font();
    assert_eq!(font.validate_invariants(), Ok(()));
    let dir = TempDir::new().unwrap();
    for name in ["k.forma", "k.formapackage"] {
        let path = dir.path().join(name);
        save(&font, &path).unwrap();
        assert_eq!(load(&path).unwrap(), font, "{name}");
        save(&font, &path).unwrap();
        assert_eq!(load(&path).unwrap(), font, "{name} again");
    }
}

#[test]
fn kerning_in_font_json_is_one_entry_per_pair() {
    let font = sample_v2_font();
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("k.formapackage");
    save(&font, &path).unwrap();
    let doc: Value =
        serde_json::from_slice(&std::fs::read(path.join("font.json")).unwrap()).unwrap();
    let master = font.masters[0].id.to_string();
    let pairs = doc["kerning"]["pairs"][&master].as_array().unwrap();
    assert_eq!(pairs.len(), 2);
    // Sorted by (first, second); glyph references sort before groups, and
    // g.…100 (A) before g.…101 (B).
    assert_eq!(
        pairs[0]["first"],
        json!("g.00000000-0000-0000-0000-000000000100")
    );
    assert_eq!(
        pairs[0]["second"],
        json!("k.00000000-0000-0000-0000-000000000200")
    );
    assert_eq!(pairs[0]["value"], json!(-12.5));
    assert_eq!(
        pairs[1]["first"],
        json!("g.00000000-0000-0000-0000-000000000101")
    );
    assert_eq!(doc["kerning"]["groups"].as_array().unwrap().len(), 1);
}

#[test]
fn non_finite_component_and_kerning_values_are_refused_on_save() {
    let dir = TempDir::new().unwrap();
    let master = sample_v2_font().masters[0].id;
    let space = GlyphId(Uuid::from_u128(0x102));

    let mut font = sample_v2_font();
    let mut glyphs = (*font.glyphs).clone();
    let mut glyph = (*glyphs[&space]).clone();
    glyph.layers.get_mut(&master).unwrap().components[0]
        .transform
        .dx = f64::NAN;
    glyphs.insert(space, Arc::new(glyph));
    font.glyphs = Arc::new(glyphs);
    assert!(save(&font, &dir.path().join("a.forma")).is_err());

    let mut font = sample_v2_font();
    let a = KernRef::Glyph(GlyphId(Uuid::from_u128(0x100)));
    font.kerning.set_pair(master, a, a, Some(f64::INFINITY));
    assert!(save(&font, &dir.path().join("b.formapackage")).is_err());
}

/// Writes the format v2 fuzz seeds: a `.forma` file with components and
/// kerning, and a package manifest of version 2 (first byte: the index of the
/// file in the `load_package` target, 0 for the manifest).
/// `cargo test -p forma-store --test migration -- --ignored generate_v2_fuzz_seeds`
#[test]
#[ignore = "regenerates the committed fuzz seeds"]
fn generate_v2_fuzz_seeds() {
    let seeds = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fuzz/seeds");
    let font = sample_v2_font();
    let dir = TempDir::new().unwrap();
    save(&font, &dir.path().join("doc.forma")).unwrap();
    std::fs::copy(
        dir.path().join("doc.forma"),
        seeds.join("load_forma/valid_v2.seed"),
    )
    .unwrap();

    // The font id of the other `load_package` seeds, so the package still
    // loads when only the manifest is replaced by this one.
    let manifest = "{\n  \"font_id\": \"36572393-700e-4a1e-854f-89655a574bc1\",\n  \"format\": \"formapackage\",\n  \"format_version\": 2,\n  \"generator\": \"forma 0.0.1\"\n}\n";
    let mut bytes = vec![0u8];
    bytes.extend_from_slice(manifest.as_bytes());
    std::fs::write(seeds.join("load_package/manifest_v2.seed"), bytes).unwrap();
}

#[test]
fn v2_forma_migrates_to_v5_with_a_single_backup() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("doc.forma");
    std::fs::copy(fixtures_v2().join("doc.forma"), &path).unwrap();
    assert_eq!(user_version(&path), 2);
    let font = load(&path).unwrap();
    assert_eq!(font, sample_v2_font());
    assert!(font.glyphs.values().all(|glyph| glyph.provenance.is_none()));
    save(&font, &path).unwrap();
    assert_eq!(user_version(&path), 5);
    let backup = forma_store::backup_path(&path, 2);
    let original = std::fs::read(fixtures_v2().join("doc.forma")).unwrap();
    assert_eq!(std::fs::read(&backup).unwrap(), original);
    // A second save (now over a v5 document) leaves the backup alone.
    save(&font, &path).unwrap();
    assert_eq!(std::fs::read(&backup).unwrap(), original);
    assert!(!forma_store::backup_path(&path, 5).exists());
}

#[test]
fn v2_package_migrates_to_v5_losing_nothing() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("doc.formapackage");
    copy_dir(&fixtures_v2().join("doc.formapackage"), &path);
    let font = load(&path).unwrap();
    assert_eq!(font, sample_v2_font());
    save(&font, &path).unwrap();
    assert_eq!(load(&path).unwrap(), font);
    // Field by field: every glyph document and the font document are
    // unchanged; only the manifest declares the new version.
    for file in [
        "font.json",
        "glyphs/A_.json",
        "glyphs/B_.json",
        "glyphs/space.json",
    ] {
        assert_eq!(
            std::fs::read(path.join(file)).unwrap(),
            std::fs::read(fixtures_v2().join("doc.formapackage").join(file)).unwrap(),
            "{file}"
        );
    }
    let backup = forma_store::backup_path(&path, 2);
    assert_eq!(
        std::fs::read(backup.join("glyphs/space.json")).unwrap(),
        std::fs::read(fixtures_v2().join("doc.formapackage/glyphs/space.json")).unwrap()
    );
}

#[test]
fn migration_is_deterministic() {
    let dir = TempDir::new().unwrap();
    let mut outputs = Vec::new();
    for n in 0..2 {
        let path = dir.path().join(format!("doc{n}.formapackage"));
        copy_dir(&fixtures_v2().join("doc.formapackage"), &path);
        let font = load(&path).unwrap();
        save(&font, &path).unwrap();
        let mut files = Vec::new();
        for file in [
            "manifest.json",
            "font.json",
            "glyphs/A_.json",
            "glyphs/space.json",
        ] {
            files.push(std::fs::read(path.join(file)).unwrap());
        }
        outputs.push(files);
    }
    assert_eq!(outputs[0], outputs[1]);
}

#[test]
fn provenance_roundtrips_both_formats() {
    let font = sample_v3_font();
    let dir = TempDir::new().unwrap();
    for name in ["doc.forma", "doc.formapackage"] {
        let path = dir.path().join(name);
        save(&font, &path).unwrap();
        assert_eq!(load(&path).unwrap(), font, "{name}");
    }
}

#[test]
fn non_finite_provenance_is_refused_on_save() {
    use forma_model::{Provenance, ProvenanceDetail, Source};
    let mut font = sample_v2_font();
    let mut glyphs = (*font.glyphs).clone();
    let a = GlyphId(Uuid::from_u128(0x100));
    let mut glyph = (*glyphs[&a]).clone();
    glyph.provenance = Some(Provenance::pending(
        Source::Synthesized,
        1,
        ProvenanceDetail::Synthesized {
            recipe: "x".into(),
            recipe_version: 1,
            strategy: String::new(),
            sources: vec![],
            style_score: f64::NAN,
        },
    ));
    glyphs.insert(a, Arc::new(glyph));
    font.glyphs = Arc::new(glyphs);
    let dir = TempDir::new().unwrap();
    assert!(matches!(
        save(&font, &dir.path().join("doc.forma")),
        Err(StoreError::Invalid(_))
    ));
}

#[test]
fn unreadable_old_document_is_not_replaced_without_a_backup() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("doc.forma");
    std::fs::write(&path, b"this is not a database at all, but it is something").unwrap();
    let error = save(&sample_v2_font(), &path).unwrap_err();
    assert!(matches!(error, StoreError::Io(_)), "{error:?}");
    assert_eq!(
        std::fs::read(&path).unwrap(),
        b"this is not a database at all, but it is something"
    );
}

#[test]
fn backup_of_a_package_path_with_a_trailing_separator_is_a_sibling() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("doc.formapackage");
    copy_dir(&fixtures_v2().join("doc.formapackage"), &path);
    let mut with_slash = path.clone().into_os_string();
    with_slash.push(std::path::MAIN_SEPARATOR_STR);
    let with_slash = PathBuf::from(with_slash);
    let font = load(&with_slash).unwrap();
    save(&font, &with_slash).unwrap();
    assert!(
        dir.path()
            .join("doc.formapackage.v2.bak")
            .join("manifest.json")
            .is_file()
    );
    assert!(!path.join(".v2.bak").exists());
}

#[test]
fn v3_forma_migrates_to_v5_with_defaults() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("doc.forma");
    std::fs::copy(fixtures_v3().join("doc.forma"), &path).unwrap();
    assert_eq!(user_version(&path), 3);
    let font = load(&path).unwrap();
    assert_eq!(font, sample_v3_font());
    assert_eq!(font.info.license, None);
    assert_eq!(font.info.vendor_id, None);
    assert_eq!(font.info.embedding, forma_model::Embedding::Installable);
    save(&font, &path).unwrap();
    assert_eq!(user_version(&path), 5);
    assert_eq!(manifest_version(&path), 5);
    assert_eq!(load(&path).unwrap(), font);
    assert_eq!(
        std::fs::read(forma_store::backup_path(&path, 3)).unwrap(),
        std::fs::read(fixtures_v3().join("doc.forma")).unwrap()
    );
}

#[test]
fn v3_package_migrates_to_v5_losing_nothing() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("doc.formapackage");
    copy_dir(&fixtures_v3().join("doc.formapackage"), &path);
    let font = load(&path).unwrap();
    assert_eq!(font, sample_v3_font());
    save(&font, &path).unwrap();
    assert_eq!(load(&path).unwrap(), font);
    for file in [
        "font.json",
        "glyphs/A_.json",
        "glyphs/B_.json",
        "glyphs/space.json",
    ] {
        assert_eq!(
            std::fs::read(path.join(file)).unwrap(),
            std::fs::read(fixtures_v3().join("doc.formapackage").join(file)).unwrap(),
            "{file}"
        );
    }
    assert!(
        forma_store::backup_path(&path, 3)
            .join("manifest.json")
            .is_file()
    );
}

#[test]
fn v4_round_trips_new_info_fields() {
    let mut font = sample_v3_font();
    font.info.license =
        Some("This Font Software is licensed under the SIL Open Font License, Version 1.1.".into());
    font.info.license_url = Some("https://openfontlicense.org".into());
    font.info.vendor_id = Some("FRMA".into());
    font.info.manufacturer = Some("FORMA".into());
    font.info.manufacturer_url = Some("https://github.com/luisfarfan/forma".into());
    font.info.designer_url = Some("https://example.org/designer".into());
    font.info.description = Some("A test font".into());
    font.info.trademark = Some("No trademark".into());
    font.info.sample_text = Some("Hola, ¿qué tal?".into());
    font.info.embedding = forma_model::Embedding::PreviewPrint;
    let mut glyphs = (*font.glyphs).clone();
    let a = GlyphId(Uuid::from_u128(0x100));
    let mut glyph = (*glyphs[&a]).clone();
    if let Some(p) = glyph.provenance.as_mut() {
        p.source_label = Some("imagen generada por IA".into());
    }
    glyphs.insert(a, Arc::new(glyph));
    font.glyphs = Arc::new(glyphs);
    let dir = TempDir::new().unwrap();
    for name in ["doc.forma", "doc.formapackage"] {
        let path = dir.path().join(name);
        save(&font, &path).unwrap();
        assert_eq!(load(&path).unwrap(), font, "{name}");
    }
}

#[test]
fn v4_document_opens_and_saves_as_v5_with_backup() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("doc.forma");
    std::fs::copy(fixtures_v4().join("doc.forma"), &path).unwrap();
    assert_eq!(user_version(&path), 4);
    let font = load(&path).unwrap();
    assert_eq!(font, sample_v4_font());
    assert_eq!(font.features, forma_model::Features::default());
    save(&font, &path).unwrap();
    assert_eq!(user_version(&path), 5);
    assert_eq!(manifest_version(&path), 5);
    assert_eq!(load(&path).unwrap(), font);
    assert_eq!(
        std::fs::read(forma_store::backup_path(&path, 4)).unwrap(),
        std::fs::read(fixtures_v4().join("doc.forma")).unwrap()
    );

    let package = dir.path().join("doc.formapackage");
    copy_dir(&fixtures_v4().join("doc.formapackage"), &package);
    let font = load(&package).unwrap();
    assert_eq!(font, sample_v4_font());
    save(&font, &package).unwrap();
    let manifest: Value =
        serde_json::from_slice(&std::fs::read(package.join("manifest.json")).unwrap()).unwrap();
    assert_eq!(manifest["format_version"], json!(5));
    for file in ["font.json", "glyphs/A_.json", "glyphs/space.json"] {
        assert_eq!(
            std::fs::read(package.join(file)).unwrap(),
            std::fs::read(fixtures_v4().join("doc.formapackage").join(file)).unwrap(),
            "{file}"
        );
    }
    assert!(
        forma_store::backup_path(&package, 4)
            .join("manifest.json")
            .is_file()
    );
}

#[test]
fn anchors_and_features_survive_save_and_load() {
    let mut font = sample_v4_font();
    let mut glyphs = (*font.glyphs).clone();
    let a = GlyphId(Uuid::from_u128(0x100));
    let mut glyph = (*glyphs[&a]).clone();
    for layer in glyph.layers.values_mut() {
        layer.anchors = vec![
            forma_model::Anchor {
                name: "top".into(),
                x: 250.0,
                y: 712.5,
            },
            forma_model::Anchor {
                name: "_bottom".into(),
                x: -3.0,
                y: 0.0,
            },
        ];
    }
    glyphs.insert(a, Arc::new(glyph));
    font.glyphs = Arc::new(glyphs);
    font.features = forma_model::Features {
        code: "languagesystem DFLT dflt;\nfeature ss01 { sub A by B; } ss01;\n".into(),
        automatic: false,
    };
    assert_eq!(font.validate_invariants(), Ok(()));
    let dir = TempDir::new().unwrap();
    for name in ["f.forma", "f.formapackage"] {
        let path = dir.path().join(name);
        save(&font, &path).unwrap();
        assert_eq!(load(&path).unwrap(), font, "{name}");
    }
}
