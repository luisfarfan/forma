//! OpenType features for FORMA (ADR 0013).
//!
//! - [`categories`] decides the `GDEF` class of every exported glyph with a
//!   written rule, so the compiler never guesses from glyph names.
//! - [`generate`] writes the features a font gets from its glyph names
//!   (`.ss01`, `.alt`, `.sc`, `.case`, figures and `f_i` ligatures).
//! - [`check`] parses and validates feature code with fea-rs, the parser the
//!   compiler uses, against the glyph names of a font; `include` is refused,
//!   so feature code never reads a file.
//! - [`combine`] joins the generated features and the hand-written code of a
//!   font into the feature file that is compiled: a feature the code declares
//!   replaces the generated one with the same tag.
//!
//! `kern`, `mark` and `mkmk` are not written here: the compiler generates
//! them from the kerning and the anchors.

#![forbid(unsafe_code)]

mod categories;
mod check;
mod generate;

pub use categories::{Category, categories};
pub use check::{Diagnostic, MAX_DIAGNOSTICS, check, manual_tags};
pub use generate::{Generated, GeneratedFeature, Skipped, combine, generate};
