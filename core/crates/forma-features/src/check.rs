//! Checking feature code with fea-rs, without ever reading a file.

use std::collections::BTreeSet;
use std::ops::Range;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use fea_rs::compile::{NopFeatureProvider, NopVariationInfo, Opts};
use fea_rs::parse::{ParseTree, SourceLoadError, SourceResolver};
use fea_rs::typed::{self, AstNode};
use fea_rs::{DiagnosticSet, GlyphMap};

/// The most diagnostics [`check`] returns.
pub const MAX_DIAGNOSTICS: usize = 50;

/// The name the code is parsed under; an `include` of anything is refused.
const ROOT: &str = "features.fea";

/// Why an `include` cannot be loaded.
const INCLUDE_REFUSED: &str = "include is not allowed: FORMA does not read files from feature code";

/// A problem in feature code, at a position of the text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    /// The line, from 1.
    pub line: u32,
    /// The column, from 1, in characters.
    pub column: u32,
    /// What is wrong. It may quote the code, which is data.
    pub message: String,
}

/// Serves the code being checked and nothing else.
struct OnlyRoot(Arc<str>);

impl SourceResolver for OnlyRoot {
    fn get_contents(&self, path: &Path) -> Result<Arc<str>, SourceLoadError> {
        if path == Path::new(ROOT) {
            Ok(Arc::clone(&self.0))
        } else {
            Err(SourceLoadError::new(path.to_path_buf(), INCLUDE_REFUSED))
        }
    }
}

/// Parses `code` with `glyph_map` (if any) to tell glyph names from
/// keywords.
fn parse(
    code: &str,
    glyph_map: Option<&GlyphMap>,
) -> Result<(ParseTree, DiagnosticSet), SourceLoadError> {
    fea_rs::parse::parse_root(
        PathBuf::from(ROOT),
        glyph_map,
        Box::new(OnlyRoot(Arc::from(code))),
    )
}

/// Checks `code` against the glyphs named `glyph_names` (the glyphs the
/// compiled font will have, besides `.notdef`): it is parsed, validated and
/// compiled with fea-rs. Returns the errors, at most [`MAX_DIAGNOSTICS`],
/// in the order fea-rs reports them; none means the code compiles. An
/// `include` statement is an error at its position.
#[must_use]
pub fn check(code: &str, glyph_names: &[&str]) -> Vec<Diagnostic> {
    let outcome = catch_unwind(AssertUnwindSafe(|| check_unguarded(code, glyph_names)));
    outcome.unwrap_or_else(|_| {
        vec![Diagnostic {
            line: 1,
            column: 1,
            message: "the feature code could not be checked".into(),
        }]
    })
}

fn check_unguarded(code: &str, glyph_names: &[&str]) -> Vec<Diagnostic> {
    let mut names: Vec<&str> = vec![".notdef"];
    names.extend(
        glyph_names
            .iter()
            .copied()
            .filter(|name| *name != ".notdef"),
    );
    let map = match GlyphMap::new(names) {
        Ok(map) => map,
        Err(error) => {
            return vec![Diagnostic {
                line: 1,
                column: 1,
                message: format!("the font's glyphs cannot be listed for the check: {error}"),
            }];
        }
    };
    let (tree, parsed) = match parse(code, Some(&map)) {
        Ok(parsed) => parsed,
        Err(error) => {
            return vec![Diagnostic {
                line: 1,
                column: 1,
                message: error.to_string(),
            }];
        }
    };
    let mut found = errors(code, &parsed);
    if found.is_empty() {
        found = errors(
            code,
            &fea_rs::compile::validate(&tree, &map, None::<&NopVariationInfo>),
        );
    }
    if found.is_empty()
        && let Err(diagnostics) = fea_rs::compile::compile(
            &tree,
            &map,
            None::<&NopVariationInfo>,
            None::<&NopFeatureProvider>,
            Opts::new(),
        )
    {
        found = errors(code, &diagnostics);
    }
    found.truncate(MAX_DIAGNOSTICS);
    found
}

/// The errors of a diagnostic set, positioned in `code`.
fn errors(code: &str, set: &DiagnosticSet) -> Vec<Diagnostic> {
    set.diagnostics()
        .iter()
        .filter(|diagnostic| diagnostic.is_error())
        .map(|diagnostic| {
            let span = diagnostic.span();
            let (line, column) = line_column(code, span.start);
            let mut message = diagnostic.text().to_owned();
            // Name what the message is about when it does not say: "glyph
            // not in font" becomes "glyph not in font: AB".
            if let Some(quoted) = code.get(span)
                && !quoted.is_empty()
                && quoted.chars().count() <= 64
                && !quoted.contains('\n')
                && !message.contains(quoted)
            {
                message = format!("{message}: {quoted}");
            }
            Diagnostic {
                line,
                column,
                message,
            }
        })
        .collect()
}

/// The 1-based line and character column of byte `offset` of `text`.
fn line_column(text: &str, offset: usize) -> (u32, u32) {
    let offset = offset.min(text.len());
    let before = text.get(..offset).unwrap_or(text);
    let line = before.matches('\n').count() + 1;
    let line_start = before.rfind('\n').map_or(0, |at| at + 1);
    let column = before[line_start..].chars().count() + 1;
    (
        u32::try_from(line).unwrap_or(u32::MAX),
        u32::try_from(column).unwrap_or(u32::MAX),
    )
}

/// The tags of the `feature` blocks of `code`, in any order; code that does
/// not parse yields the blocks fea-rs could still read.
#[must_use]
pub fn manual_tags(code: &str) -> BTreeSet<String> {
    let Ok((tree, _)) = parse(code, None) else {
        return BTreeSet::new();
    };
    tree.typed_root()
        .statements()
        .filter_map(typed::Feature::cast)
        .filter_map(|feature| feature.iter().find_map(typed::Tag::cast))
        .map(|tag| tag.text().to_string())
        .collect()
}

/// The `languagesystem` statements of `code` (their text, whitespace
/// collapsed) and the code with them removed.
pub(crate) fn split_language_systems(code: &str) -> (Vec<String>, String) {
    let Ok((tree, _)) = parse(code, None) else {
        return (Vec::new(), code.to_owned());
    };
    let ranges: Vec<Range<usize>> = tree
        .typed_root()
        .statements()
        .filter_map(typed::LanguageSystem::cast)
        .map(|statement| statement.range())
        .collect();
    let mut systems = Vec::new();
    let mut rest = String::with_capacity(code.len());
    let mut at = 0;
    for range in ranges {
        let (Some(keep), Some(statement)) = (code.get(at..range.start), code.get(range.clone()))
        else {
            continue;
        };
        rest.push_str(keep);
        let mut text = statement
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .replace(" ;", ";");
        if !text.ends_with(';') {
            text.push(';');
        }
        systems.push(text);
        at = range.end;
        // The statement's semicolon may sit right after the node.
        if code[at..].starts_with(';') {
            at += 1;
        }
    }
    rest.push_str(code.get(at..).unwrap_or_default());
    (systems, rest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_count_characters() {
        assert_eq!(line_column("ab\ncdé f", 9), (2, 6));
        assert_eq!(line_column("", 0), (1, 1));
    }

    #[test]
    fn language_systems_are_lifted() {
        let (systems, rest) = split_language_systems(
            "languagesystem  latn   TRK ;\nfeature ss01 { sub A by B; } ss01;\n",
        );
        assert_eq!(systems, ["languagesystem latn TRK;"]);
        assert!(!rest.contains("languagesystem"));
        assert!(rest.contains("feature ss01"));
    }
}
