//! The feature code corpus: 30 valid files that compile and 10 invalid
//! ones whose first error is at the line and column their first line
//! declares (`# expect: L:C`).

use std::path::PathBuf;

use forma_features::check;

/// The glyphs the corpus files may name.
const GLYPHS: &[&str] = &[
    "A",
    "B",
    "C",
    "D",
    "E",
    "F",
    "a",
    "b",
    "c",
    "d",
    "e",
    "f",
    "i",
    "l",
    "o",
    "n",
    "s",
    "t",
    "one",
    "two",
    "zero",
    "period",
    "comma",
    "hyphen",
    "space",
    "acutecomb",
    "gravecomb",
    "f_i",
    "f_l",
    "A.ss01",
    "A.alt",
    "a.sc",
    "b.sc",
    "c.sc",
    "one.onum",
    "two.onum",
    "one.tnum",
    "hyphen.case",
    "i.loclTRK",
];

fn files(kind: &str) -> Vec<(String, String)> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fea")
        .join(kind);
    let mut files: Vec<(String, String)> = std::fs::read_dir(&dir)
        .expect("corpus folder")
        .map(|entry| {
            let path = entry.expect("entry").path();
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
            (
                name.unwrap_or_default(),
                std::fs::read_to_string(&path).expect("utf-8 file"),
            )
        })
        .collect();
    files.sort();
    files
}

#[test]
fn corpus_valid_fea_has_no_diagnostics() {
    let files = files("valid");
    assert_eq!(files.len(), 30);
    for (name, code) in files {
        let diagnostics = check(&code, GLYPHS);
        assert!(diagnostics.is_empty(), "{name}: {diagnostics:?}");
    }
}

#[test]
fn corpus_invalid_fea_reports_line_and_column() {
    let files = files("invalid");
    assert_eq!(files.len(), 10);
    for (name, code) in files {
        let expect = code
            .lines()
            .next()
            .and_then(|line| line.strip_prefix("# expect: "))
            .and_then(|pos| pos.split_once(':'))
            .map(|(l, c)| {
                (
                    l.parse::<u32>().expect("line"),
                    c.parse::<u32>().expect("column"),
                )
            })
            .expect("an expect line");
        let diagnostics = check(&code, GLYPHS);
        let first = diagnostics
            .first()
            .unwrap_or_else(|| panic!("{name}: accepted"));
        assert_eq!(
            (first.line, first.column),
            expect,
            "{name}: {diagnostics:?}"
        );
        assert!(!first.message.is_empty(), "{name}");
    }
}
