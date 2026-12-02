//! A font ready for apps (milestone 2.6, ADR 0012): embedding permission,
//! the vertical metrics rule, measured Windows metrics, license names and
//! `gasp`.

mod common;

use common::{add_glyph, demo_font, edit_glyph, rect, svg};
use forma_compile::{OutputFormat, compile};
use forma_model::{Component, Embedding, Font, Transform};
use read_fonts::types::NameId;
use read_fonts::{FontRef, TableProvider};

fn ttf(font: &Font) -> Vec<u8> {
    compile(font, OutputFormat::Ttf).expect("compiles").0
}

fn names(bytes: &[u8], id: u16) -> Vec<String> {
    let font = FontRef::new(bytes).expect("parses");
    let name = font.name().expect("name");
    name.name_record()
        .iter()
        .filter(|record| record.name_id() == NameId::new(id))
        .map(|record| {
            record
                .string(name.string_data())
                .expect("readable")
                .to_string()
        })
        .collect()
}

#[test]
fn exports_installable_embedding_by_default() {
    let bytes = ttf(&demo_font());
    let font = FontRef::new(&bytes).expect("parses");
    assert_eq!(font.os2().expect("OS/2").fs_type(), 0);
}

#[test]
fn embedding_is_written_as_fs_type() {
    let mut font = demo_font();
    font.info.embedding = Embedding::PreviewPrint;
    let bytes = ttf(&font);
    let parsed = FontRef::new(&bytes).expect("parses");
    assert_eq!(parsed.os2().expect("OS/2").fs_type(), 4);
}

#[test]
fn typo_equals_hhea_with_zero_gaps_and_use_typo_metrics() {
    let bytes = ttf(&demo_font());
    let font = FontRef::new(&bytes).expect("parses");
    let os2 = font.os2().expect("OS/2");
    let hhea = font.hhea().expect("hhea");
    assert_eq!(
        i32::from(os2.s_typo_ascender()),
        i32::from(hhea.ascender().to_i16())
    );
    assert_eq!(
        i32::from(os2.s_typo_descender()),
        i32::from(hhea.descender().to_i16())
    );
    assert_eq!(os2.s_typo_line_gap(), 0);
    assert_eq!(hhea.line_gap().to_i16(), 0);
    // fsSelection bit 7, USE_TYPO_METRICS.
    assert_ne!(os2.fs_selection().bits() & (1 << 7), 0, "USE_TYPO_METRICS");
}

#[test]
fn win_metrics_follow_the_real_bounding_box() {
    let mut font = demo_font();
    add_glyph(
        &mut font,
        "tall",
        &[0x7C],
        200.0,
        svg(&[rect(50.0, -300.0, 150.0, 1100.0)]),
    );
    let bytes = ttf(&font);
    let parsed = FontRef::new(&bytes).expect("parses");
    let os2 = parsed.os2().expect("OS/2");
    assert_eq!(os2.us_win_ascent(), 1100);
    assert_eq!(os2.us_win_descent(), 300);
    // The line itself stays the master's.
    assert_eq!(parsed.hhea().expect("hhea").ascender().to_i16(), 800);
}

#[test]
fn win_metrics_include_components() {
    let mut font = demo_font();
    let mark = add_glyph(
        &mut font,
        "acutecomb",
        &[],
        0.0,
        svg(&[rect(0.0, 0.0, 100.0, 120.0)]),
    );
    edit_glyph(&mut font, mark, |glyph| glyph.export = false);
    let base = font.glyph_by_name("A").expect("A").id;
    let composite = add_glyph(&mut font, "Aacute", &[0xC1], 612.5, Vec::new());
    edit_glyph(&mut font, composite, |glyph| {
        for layer in glyph.layers.values_mut() {
            layer.components = vec![
                Component {
                    base,
                    transform: Transform::default(),
                },
                Component {
                    base: mark,
                    transform: Transform {
                        dx: 250.0,
                        dy: 1010.0,
                        ..Transform::default()
                    },
                },
            ];
        }
    });
    let bytes = ttf(&font);
    let parsed = FontRef::new(&bytes).expect("parses");
    assert_eq!(parsed.os2().expect("OS/2").us_win_ascent(), 1130);
}

#[test]
fn font_without_outlines_still_exports() {
    // The preflight draws a `.notdef`; win covers it, like every glyph.
    let bytes = ttf(&Font::new("Empty", 1000));
    let parsed = FontRef::new(&bytes).expect("parses");
    let os2 = parsed.os2().expect("OS/2");
    let head = parsed.head().expect("head");
    assert_eq!(i32::from(os2.us_win_ascent()), i32::from(head.y_max()));
    assert_eq!(
        i32::from(os2.us_win_descent()),
        -i32::from(head.y_min()).min(0)
    );
}

#[test]
fn name_table_carries_license_and_version() {
    let mut font = demo_font();
    font.info.version_major = 1;
    font.info.version_minor = 2;
    font.info.copyright = Some("Copyright 2026 The FORMA Authors".into());
    font.info.designer = Some("Ana".into());
    font.info.manufacturer = Some("FORMA".into());
    font.info.manufacturer_url = Some("https://github.com/luisfarfan/forma".into());
    font.info.designer_url = Some("https://example.org/ana".into());
    font.info.license = Some("Licensed under the SIL Open Font License, Version 1.1.".into());
    font.info.license_url = Some("https://openfontlicense.org".into());
    font.info.vendor_id = Some("FRM".into());
    let bytes = ttf(&font);
    assert_eq!(names(&bytes, 0), vec!["Copyright 2026 The FORMA Authors"]);
    // fontc appends its own stamp (`;fontc 1.0.0`) after the version.
    let version = names(&bytes, 5);
    assert!(version[0].starts_with("Version 1.002;"), "{version:?}");
    assert_eq!(names(&bytes, 8), vec!["FORMA"]);
    assert_eq!(names(&bytes, 9), vec!["Ana"]);
    assert_eq!(
        names(&bytes, 11),
        vec!["https://github.com/luisfarfan/forma"]
    );
    assert_eq!(names(&bytes, 12), vec!["https://example.org/ana"]);
    assert_eq!(
        names(&bytes, 13),
        vec!["Licensed under the SIL Open Font License, Version 1.1."]
    );
    assert_eq!(names(&bytes, 14), vec!["https://openfontlicense.org"]);
    let parsed = FontRef::new(&bytes).expect("parses");
    assert_eq!(
        parsed.os2().expect("OS/2").ach_vend_id().to_be_bytes(),
        *b"FRM "
    );
}

#[test]
fn exports_a_gasp_table() {
    let bytes = ttf(&demo_font());
    let font = FontRef::new(&bytes).expect("parses");
    let gasp = font.gasp().expect("gasp");
    let ranges = gasp.gasp_ranges();
    assert_eq!(ranges.len(), 1);
    assert_eq!(ranges[0].range_max_ppem(), 0xFFFF);
    assert_eq!(ranges[0].range_gasp_behavior().bits(), 0x000F);
}

/// The `(yMin, yMax)` of the `head` table and the win metrics of OS/2.
fn head_and_win(bytes: &[u8]) -> ((i16, i16), (u16, u16)) {
    let font = FontRef::new(bytes).expect("parses");
    let head = font.head().expect("head");
    let os2 = font.os2().expect("OS/2");
    (
        (head.y_min(), head.y_max()),
        (os2.us_win_ascent(), os2.us_win_descent()),
    )
}

#[test]
fn win_metrics_cover_the_quadratic_control_points() {
    // A curve without a point at its extremes: the TrueType conversion puts
    // off-curve points above the exact cubic's top, and `head` counts them.
    let mut font = demo_font();
    let paths = svg(&["M100 -150 L500 -150 C500 1000 100 1400 100 400 Z".to_owned()]);
    add_glyph(&mut font, "O.tall", &[0x1D0F], 600.0, paths);
    let bytes = ttf(&font);
    let ((y_min, y_max), (win_ascent, win_descent)) = head_and_win(&bytes);
    assert_eq!(i32::from(win_ascent), i32::from(y_max));
    assert_eq!(i32::from(win_descent), -i32::from(y_min));
}

#[test]
fn patched_font_keeps_valid_checksums() {
    let mut font = demo_font();
    let paths = svg(&["M100 -150 L500 -150 C500 1000 100 1400 100 400 Z".to_owned()]);
    add_glyph(&mut font, "O.tall", &[0x1D0F], 600.0, paths);
    let bytes = ttf(&font);
    // The whole file sums to 0xB1B0AFBA (OpenType `head` checksum rule).
    let mut padded = bytes.clone();
    padded.resize(bytes.len().div_ceil(4) * 4, 0);
    let sum = padded
        .as_chunks::<4>()
        .0
        .iter()
        .map(|word| u32::from_be_bytes(*word))
        .fold(0u32, u32::wrapping_add);
    assert_eq!(sum, 0xB1B0_AFBA);
    // And the OS/2 record's checksum matches its data.
    let parsed = FontRef::new(&bytes).expect("parses");
    let record = parsed
        .table_directory
        .table_records()
        .iter()
        .find(|record| record.tag() == read_fonts::types::Tag::new(b"OS/2"))
        .expect("OS/2 record");
    let start = record.offset() as usize;
    let mut table = bytes[start..start + record.length() as usize].to_vec();
    table.resize(table.len().div_ceil(4) * 4, 0);
    let table_sum = table
        .as_chunks::<4>()
        .0
        .iter()
        .map(|word| u32::from_be_bytes(*word))
        .fold(0u32, u32::wrapping_add);
    assert_eq!(table_sum, record.checksum());
}

#[test]
fn compile_refuses_to_lose_the_name_table() {
    // Built directly (the editor refuses this much name text): the compiler
    // drops a name table past 64 KiB; the export must fail, not succeed.
    let mut font = demo_font();
    let long = |c: char| -> String { std::iter::repeat_n(c, 16_000).collect() };
    font.info.license = Some(long('a'));
    font.info.description = Some(long('b'));
    font.info.trademark = Some(long('c'));
    font.info.sample_text = Some(long('d'));
    font.info.manufacturer = Some(long('e'));
    assert!(compile(&font, OutputFormat::Ttf).is_err());
}

#[test]
fn name_strings_lose_trailing_whitespace() {
    // fontspector name/trailing_spaces fails on them; the OFL text file ends
    // with a newline.
    let mut font = demo_font();
    font.info.license = Some("Licensed under the OFL.\n".into());
    font.info.designer = Some("Ana  ".into());
    let bytes = ttf(&font);
    assert_eq!(names(&bytes, 13), vec!["Licensed under the OFL."]);
    assert_eq!(names(&bytes, 9), vec!["Ana"]);
}
