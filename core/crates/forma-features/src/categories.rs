//! The `GDEF` class of each exported glyph.

use std::collections::{BTreeMap, HashSet};

use forma_model::{Font, Glyph};

/// The `GDEF` glyph class FORMA gives a glyph.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Category {
    /// A glyph marks attach to, or any glyph that is not a mark or a
    /// ligature.
    Base,
    /// A combining mark: it has an anchor whose name starts with `_`.
    Mark,
    /// A ligature: its name, before any suffix, is two or more glyph names
    /// joined by `_` (`f_i`, `f_f_i.dlig`).
    Ligature,
}

/// The category of every exported glyph, by name.
///
/// A glyph with an anchor `_x` in any layer is a mark; otherwise a glyph
/// whose name before the last `.` splits on `_` into two or more names of
/// exported glyphs is a ligature; every other exported glyph is a base.
#[must_use]
pub fn categories(font: &Font) -> BTreeMap<String, Category> {
    let exported = exported_names(font);
    font.glyph_order
        .iter()
        .filter_map(|id| font.glyphs.get(id))
        .filter(|glyph| glyph.is_exported())
        .map(|glyph| (glyph.name.clone(), category_of(glyph, &exported)))
        .collect()
}

fn category_of(glyph: &Glyph, exported: &HashSet<&str>) -> Category {
    if is_mark(glyph) {
        Category::Mark
    } else if ligature_parts(&glyph.name, exported).is_some() {
        Category::Ligature
    } else {
        Category::Base
    }
}

/// Whether the glyph has a mark anchor (`_x`) in any layer.
#[must_use]
pub(crate) fn is_mark(glyph: &Glyph) -> bool {
    glyph
        .layers
        .values()
        .flat_map(|layer| &layer.anchors)
        .any(|anchor| anchor.name.starts_with('_'))
}

/// The names of the exported glyphs.
pub(crate) fn exported_names(font: &Font) -> HashSet<&str> {
    font.glyphs
        .values()
        .filter(|glyph| glyph.is_exported())
        .map(|glyph| glyph.name.as_str())
        .collect()
}

/// The part of a glyph name before its last `.` and the suffix after it
/// (`"A.ss01"` → `("A", Some("ss01"))`). A name whose only `.` is the first
/// character has no suffix.
pub(crate) fn split_suffix(name: &str) -> (&str, Option<&str>) {
    match name.rfind('.') {
        Some(at) if at > 0 => (&name[..at], Some(&name[at + 1..])),
        _ => (name, None),
    }
}

/// The component names of a ligature glyph (`f_f_i` → `[f, f, i]`), when
/// its name before the suffix joins two or more exported glyph names with
/// `_`.
pub(crate) fn ligature_parts<'a>(name: &'a str, exported: &HashSet<&str>) -> Option<Vec<&'a str>> {
    let (stem, _) = split_suffix(name);
    let parts: Vec<&str> = stem.split('_').collect();
    (parts.len() >= 2
        && parts
            .iter()
            .all(|part| !part.is_empty() && exported.contains(part)))
    .then_some(parts)
}
