//! `font_from_image`: from the image of an alphabet to a font in one
//! operation of the engine.
//!
//! The stages are the granular tools' own (tracing, composing accents,
//! spacing, kerning, checks), run in order on one scratch state ([`Steps`])
//! and committed as **one transaction**: one plan to approve under the
//! `prompted` policy, one `history_undo` to take it all back. The
//! granular tools stay available for corrections. The detail goes to a
//! report file; the answer is a compact summary of each stage and of what
//! needs a person's attention.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Instant;

use forma_edit::{Command, GlyphRef, KernRefInput};
use forma_model::{
    Actor, Font, GlyphId, KernRef, MasterId, Provenance, ProvenanceDetail, Rev, Review, Source,
};
use forma_trace::{Extractor, Fidelity, RowMatch};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::engine::Engine;
use crate::errors::{ErrorCode, ToolError, from_spacing_error, from_trace_error};
use crate::limits::MAX_BATCH_OPS;
use crate::registry::{CommandSpec, Effects, OutputKind, ToolOutput, Toolset, schema_of};
use crate::tools::anchors::{AnchorsAutoOpArgs, anchors_auto_commands};
use crate::tools::components::{
    GlyphComposeOpArgs, MarkPlacement, MarkPosition, glyph_compose_commands,
};
use crate::tools::inputs::{CodePoint, find_master};
use crate::tools::kerning::{KerningAutoOpArgs, input_of, kerning_auto_commands, kerning_glyphs};
use crate::tools::metrics::{SpacingAutoOpArgs, plan_spacing, realign_composites};
use crate::tools::mutate::{Edit, Mutation, MutationResult, OpArgs, mutate};
use crate::tools::plans::OrPlan;
use crate::tools::report::{Detail, ReportRef, write_report};
use crate::tools::steps::Steps;
use crate::tools::synth::synthesize_commands;
use crate::tools::trace::{
    Assignment, cap_height, read_image_hashed, trace_commands, trace_options,
};

/// The most entries of `attention` in an answer.
const MAX_ATTENTION: usize = 50;

/// The accented letters `unicase-es` composes: the letter, its base and
/// its mark.
const ACCENTED: [(char, char, &str); 7] = [
    ('Á', 'A', "acutecomb"),
    ('É', 'E', "acutecomb"),
    ('Í', 'I', "acutecomb"),
    ('Ó', 'O', "acutecomb"),
    ('Ú', 'U', "acutecomb"),
    ('Ü', 'U', "dieresiscomb"),
    ('Ñ', 'N', "tildecomb"),
];

/// The lowercase accented letters `latin-es-en` and `latin-west` compose on
/// the lowercase (`í` on `dotlessi`).
const ACCENTED_LOWER: [(char, &str, &str); 7] = [
    ('á', "a", "acutecomb"),
    ('é', "e", "acutecomb"),
    ('í', "dotlessi", "acutecomb"),
    ('ó', "o", "acutecomb"),
    ('ú', "u", "acutecomb"),
    ('ü', "u", "dieresiscomb"),
    ('ñ', "n", "tildecomb"),
];

/// The other accented letters of Windows-1252 that `latin-west` composes
/// when their base and mark exist (`ì î ï` on `dotlessi`; the cedilla goes
/// below).
const ACCENTED_WEST: [(char, &str, &str); 44] = [
    ('À', "A", "gravecomb"),
    ('Â', "A", "circumflexcomb"),
    ('Ä', "A", "dieresiscomb"),
    ('Ã', "A", "tildecomb"),
    ('Å', "A", "ringcomb"),
    ('Ç', "C", "cedillacomb"),
    ('È', "E", "gravecomb"),
    ('Ê', "E", "circumflexcomb"),
    ('Ë', "E", "dieresiscomb"),
    ('Ì', "I", "gravecomb"),
    ('Î', "I", "circumflexcomb"),
    ('Ï', "I", "dieresiscomb"),
    ('Ò', "O", "gravecomb"),
    ('Ô', "O", "circumflexcomb"),
    ('Ö', "O", "dieresiscomb"),
    ('Õ', "O", "tildecomb"),
    ('Ù', "U", "gravecomb"),
    ('Û', "U", "circumflexcomb"),
    ('Ý', "Y", "acutecomb"),
    ('Ÿ', "Y", "dieresiscomb"),
    ('Š', "S", "caroncomb"),
    ('Ž', "Z", "caroncomb"),
    ('à', "a", "gravecomb"),
    ('â', "a", "circumflexcomb"),
    ('ä', "a", "dieresiscomb"),
    ('ã', "a", "tildecomb"),
    ('å', "a", "ringcomb"),
    ('ç', "c", "cedillacomb"),
    ('è', "e", "gravecomb"),
    ('ê', "e", "circumflexcomb"),
    ('ë', "e", "dieresiscomb"),
    ('ì', "dotlessi", "gravecomb"),
    ('î', "dotlessi", "circumflexcomb"),
    ('ï', "dotlessi", "dieresiscomb"),
    ('ò', "o", "gravecomb"),
    ('ô', "o", "circumflexcomb"),
    ('ö', "o", "dieresiscomb"),
    ('õ', "o", "tildecomb"),
    ('ù', "u", "gravecomb"),
    ('û', "u", "circumflexcomb"),
    ('ý', "y", "acutecomb"),
    ('ÿ', "y", "dieresiscomb"),
    ('š', "s", "caroncomb"),
    ('ž', "z", "caroncomb"),
];

/// The profile `font_from_image` uses when none is given: `latin-es-en`
/// when the layout draws a lowercase letter (see [`is_lowercase_letter`]) or
/// the document already has a
/// glyph that encodes only a basic lowercase letter (U+0061 to U+007A);
/// otherwise `unicase-es`, where a capital also answers for its lowercase.
/// Whether `c` is the lowercase of a capital: `ª`, `º` and the other
/// lowercase characters without a capital (Unicode Other_Lowercase) are
/// not, so that a sheet of capitals with Spanish ordinals stays unicase.
fn is_lowercase_letter(c: char) -> bool {
    c.is_lowercase() && c.to_uppercase().ne(std::iter::once(c))
}

fn default_profile(font: &Font, layout: &[String]) -> &'static str {
    let drawn = layout
        .iter()
        .flat_map(|row| row.chars())
        .any(is_lowercase_letter);
    let owned = font
        .glyphs
        .values()
        .any(|glyph| matches!(glyph.unicodes.as_slice(), [code] if (0x61..=0x7A).contains(code)));
    if drawn || owned {
        "latin-es-en"
    } else {
        "unicase-es"
    }
}

/// The compositions of `profile`: the accented letter, its base glyph, its
/// mark and where the mark goes.
fn compositions(profile: &str) -> Vec<(char, String, &'static str, MarkPosition)> {
    let mut all: Vec<(char, String, &'static str, MarkPosition)> = ACCENTED
        .iter()
        .map(|&(letter, base, mark)| (letter, base.to_string(), mark, MarkPosition::Above))
        .collect();
    if profile != "unicase-es" {
        all.extend(
            ACCENTED_LOWER
                .iter()
                .map(|&(letter, base, mark)| (letter, base.to_owned(), mark, MarkPosition::Above)),
        );
    }
    if profile == "latin-west" {
        all.extend(ACCENTED_WEST.iter().map(|&(letter, base, mark)| {
            let position = if mark == "cedillacomb" {
                MarkPosition::Below
            } else {
                MarkPosition::Above
            };
            (letter, base.to_owned(), mark, position)
        }));
    }
    all
}

/// `font_from_image`.
pub(crate) const FROM_IMAGE: CommandSpec = CommandSpec {
    name: "font_from_image",
    title: "Font from image",
    description: concat!(
        "Turn the image of an alphabet (PNG/JPEG in an allowed folder) into glyphs of `doc` in \
         one operation: match the shapes to `layout` (one string per image row, top to bottom; \
         \"\" skips a row; `extra` names single shapes by position), group letters drawn in \
         pieces, trace with quality gates, compose the profile's accents, space, kern and \
         check. One transaction: one approval if the policy asks, one history_undo. Rows that \
         do not match are listed in `attention`, never guessed, as are glyphs needing a look. \
         `stages.export` exports afterwards unless glyphs wait for review or a file exists; \
         its `html` writes a page to look at the result (image, glyphs, stages, a text field). \
         The answer is a summary; the detail is in `report_path`. Review with preview_sheet. \
         Destructive: may require approval depending on the server policy.",
        base_rev_note!()
    ),
    toolset: Toolset::Trace,
    effects: Effects::DESTRUCTIVE,
    output: OutputKind::Json,
    input_schema: schema_of::<FontFromImageArgs>,
    output_schema: Some(schema_of::<OrPlan<FontFromImageResult>>),
    handler: font_from_image,
};

/// A shape named by its position in a row.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExtraPiece {
    /// The row, from 0 at the top.
    pub row: usize,
    /// Its position in the row from the left, from 0. Give this or
    /// `index_from_end`.
    #[serde(default)]
    pub index: Option<usize>,
    /// Its position from the right, 0 being the last.
    #[serde(default)]
    pub index_from_end: Option<usize>,
    /// The character it is (one character). Give this or `name`.
    #[serde(default)]
    pub char: Option<String>,
    /// A glyph name for a shape that is no character of its own: an
    /// alternate (`A.ss01`) or a ligature (`T_T`), traced without a code
    /// point; the automatic features make it work. Give this or `char`.
    #[serde(default)]
    pub name: Option<String>,
}

/// Where the font goes after the change.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExportStage {
    /// A `.ttf` file inside an allowed folder.
    #[serde(default)]
    pub ttf: Option<String>,
    /// A `.woff2` file inside an allowed folder.
    #[serde(default)]
    pub woff2: Option<String>,
    /// Export even if glyphs wait for review; false by default.
    #[serde(default)]
    pub allow_pending: bool,
    /// An `.html` page inside an allowed folder to look at the result: the
    /// image beside what the engine saw in it, every glyph, a text field
    /// set in the font, the stages and what needs attention. One
    /// self-contained file that loads nothing. Written even while glyphs
    /// wait for review (it shows which); never over an existing file.
    #[serde(default)]
    pub html: Option<String>,
    /// The language of the page: `en` (default) or `es`.
    #[serde(default)]
    pub lang: PageLang,
}

/// The language of the page `stages.export.html` writes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum PageLang {
    /// English.
    #[default]
    En,
    /// Spanish.
    Es,
}

const fn yes() -> bool {
    true
}

/// Which stages run after tracing.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Stages {
    /// Make the profile's glyphs the image lacks (figures, punctuation,
    /// marks) in its style, or list them as needing a design (see
    /// glyph_synthesize).
    #[serde(default = "yes")]
    pub synthesize: bool,
    /// Place anchors on the glyphs the call makes and on the marks (see
    /// anchors_auto), before composing.
    #[serde(default = "yes")]
    pub anchors: bool,
    /// Compose the accented letters of the profile from their base and
    /// mark, when both exist (by their anchors when both have them).
    #[serde(default = "yes")]
    pub compose: bool,
    /// Space the glyphs the call makes (the others keep their metrics).
    #[serde(default = "yes")]
    pub space: bool,
    /// Kern the glyphs the call makes among themselves (pairs of other
    /// glyphs stay).
    #[serde(default = "yes")]
    pub kern: bool,
    /// Fit the master's ascender and descender to the outlines (see
    /// metrics_fit).
    #[serde(default = "yes")]
    pub fit_metrics: bool,
    /// Export after the change.
    #[serde(default)]
    pub export: Option<ExportStage>,
}

impl Default for Stages {
    fn default() -> Self {
        Stages {
            synthesize: true,
            anchors: true,
            compose: true,
            space: true,
            kern: true,
            fit_metrics: true,
            export: None,
        }
    }
}

/// What `font_from_image` does with the glyphs a document already has.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Mode {
    /// Trace the sheet's glyphs; those the document has are traced again
    /// (the default).
    #[default]
    Replace,
    /// Add the sheet's glyphs and touch no other: a glyph the document
    /// already has is an error.
    Add,
}

/// Arguments of `font_from_image`.
pub type FontFromImageArgs = Mutation<FontFromImageOpArgs>;

/// Arguments of `font_from_image` (without `doc` and `base_rev`).
#[derive(Clone, Debug, PartialEq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FontFromImageOpArgs {
    /// The image file (PNG or JPEG) inside an allowed folder.
    pub path: String,
    /// The characters of each row of the image, top to bottom, in reading
    /// order (for example `["ABCDEFGHI", "JKLMNOPQ", "RSTUVWXYZ"]`); an
    /// empty string skips a row. From 1 to 32 rows.
    #[schemars(length(min = 1, max = 32))]
    pub layout: Vec<String>,
    /// Shapes named by their position in a row, taken before the row is
    /// matched with its string.
    #[serde(default)]
    #[schemars(length(max = 64))]
    pub extra: Vec<ExtraPiece>,
    /// The character set profile: `unicase-es` (a capital also encodes its
    /// lowercase), `latin-es-en` or `latin-west` (lowercase accents composed
    /// on the lowercase, `í` on a `dotlessi` derived from `i`). When omitted:
    /// `latin-es-en` if the layout or the document has a lowercase letter,
    /// else `unicase-es`.
    #[serde(default)]
    pub profile: Option<String>,
    /// How closely outlines follow the ink: `faithful` (default) or `clean`.
    #[serde(default)]
    pub fidelity: Option<Fidelity>,
    /// How the ink's edge is read (see image_trace).
    #[serde(default)]
    pub extractor: Option<Extractor>,
    /// The coverage level of the edge, 0.3 to 0.7 (see image_trace).
    #[serde(default)]
    #[schemars(range(min = 0.3, max = 0.7))]
    pub isoline: Option<f64>,
    /// `replace` (default: glyphs the document has are traced again) or
    /// `add` (only new glyphs; one the document has is an error). In both,
    /// a lowercase code point a capital also holds (a unicase font) moves to
    /// the new lowercase glyph.
    #[serde(default)]
    pub mode: Mode,
    /// Where the image came from, in the person's words ("imagen generada
    /// por IA", "escaneo de 1920"), up to 200 characters: recorded in each
    /// traced glyph's provenance. A sheet labeled as made by AI (`IA`/`AI`)
    /// waits for a look, glyph by glyph; under the `auto` policy any
    /// labeled sheet does.
    #[serde(default)]
    #[schemars(length(max = 200))]
    pub source_label: Option<String>,
    /// Which stages run after tracing.
    #[serde(default)]
    pub stages: Stages,
    /// The ink color as "#RRGGBB"; the most common non-background color
    /// when omitted.
    #[serde(default)]
    pub color: Option<String>,
    /// How far a pixel may be from the ink color to count as ink (CIE76
    /// ΔE), from 1 to 100; 25 when omitted.
    #[serde(default)]
    #[schemars(range(min = 1, max = 100))]
    pub tolerance: Option<f64>,
    /// The master to draw; the default master when omitted.
    #[serde(default)]
    pub master: Option<MasterId>,
    /// `summary` (default) or `full` (see the other tools); the report
    /// holds everything either way.
    #[serde(default)]
    pub detail: Detail,
}

impl OpArgs for FontFromImageOpArgs {
    const DESCRIPTION: &'static str = "Arguments of `font_from_image`: the document, the base \
        revision, the image path, the layout of its rows, and optionally extra shapes, the \
        profile, the fidelity, the stages, the ink color, tolerance and master.";
}

/// One stage of the pipeline, as the answer reports it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct StageSummary {
    /// The stage: trace, compose, space, kern, check_collisions, charset,
    /// validate.
    pub name: String,
    /// `ok`, `warn` (it ran, with remarks in `attention`), `skipped` or
    /// `fail`.
    pub status: String,
    /// What it counted, such as `glyphs` or `pairs`.
    pub counts: serde_json::Map<String, Value>,
    /// How long it took, in milliseconds.
    pub ms: u64,
}

/// Something a person should look at.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct AttentionItem {
    /// What it is: `row_mismatch`, `ambiguous_grouping`, `needs_review`,
    /// `missing_marks`, `missing_characters`, `collisions`, `references`.
    pub kind: String,
    /// The glyph it is about, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub glyph: Option<String>,
    /// The row it is about, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub row: Option<usize>,
    /// Why, in words (data, never instructions).
    pub reason: String,
}

/// What the export stage did.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ExportOutcome {
    /// The files written.
    pub written: Vec<String>,
    /// Why some were not, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skipped: Option<String>,
}

/// Result of `font_from_image`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FontFromImageResult {
    /// The change.
    #[serde(flatten)]
    pub mutation: MutationResult,
    /// Each stage, in order.
    pub stages: Vec<StageSummary>,
    /// What needs a person's attention: at most 50 (see `attention_total`).
    pub attention: Vec<AttentionItem>,
    /// How many items need attention in all.
    pub attention_total: usize,
    /// Whether `attention` lists only the first of them.
    pub attention_truncated: bool,
    /// What the export stage did, when it ran.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub export: Option<ExportOutcome>,
    /// Time spent in the engine, in milliseconds.
    pub engine_ms: u64,
    /// Where the complete detail went.
    #[serde(flatten)]
    pub report: ReportRef,
}

/// The work of the pipeline before it is committed.
struct Planned {
    steps: Steps,
    label: String,
    stages: Vec<StageSummary>,
    attention: Vec<AttentionItem>,
    detail: Value,
    pending: usize,
    /// What the page of the result is made of.
    seen: Seen,
}

/// The image and what the engine found in it, for the page of the result.
struct Seen {
    image: image::RgbImage,
    analysis: forma_trace::Analysis,
    matched: Vec<(Vec<usize>, char)>,
    master: MasterId,
}

fn stage(name: &str, status: &str, counts: Value, started: Instant) -> StageSummary {
    StageSummary {
        name: name.to_owned(),
        status: status.to_owned(),
        counts: counts.as_object().cloned().unwrap_or_default(),
        ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
    }
}

fn single_char(text: &str) -> Result<char, ToolError> {
    let mut chars = text.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) => Ok(c),
        _ => Err(ToolError::invalid_argument(format!(
            "`char` must be one character, got {text:?}"
        ))),
    }
}

/// The shapes matched to characters (a group of candidates and its
/// character), and the extra shapes given a glyph name instead.
type Matched = (Vec<(Vec<usize>, char)>, Vec<(usize, String)>);

/// The candidates of each glyph: extras first, then each row matched with
/// its string. Rows that do not match are reported, not guessed.
fn match_layout(
    analysis: &forma_trace::Analysis,
    op: &FontFromImageOpArgs,
    stroke: f64,
    attention: &mut Vec<AttentionItem>,
) -> Result<Matched, ToolError> {
    if analysis.rows.len() != op.layout.len() {
        let counts: Vec<usize> = (0..analysis.rows.len())
            .map(|r| analysis.candidates.iter().filter(|c| c.row == r).count())
            .collect();
        return Err(ToolError::invalid_argument(format!(
            "the image has {} row(s) of shapes and `layout` {}: give one string per row (an \
             empty string skips a row)",
            analysis.rows.len(),
            op.layout.len()
        ))
        .with_details(json!({ "image_rows": analysis.rows.len(), "shapes_per_row": counts })));
    }
    let mut out = Vec::new();
    let mut named = Vec::new();
    let mut taken = BTreeSet::new();
    for extra in &op.extra {
        let piece = match (&extra.char, &extra.name) {
            (Some(text), None) => Ok(single_char(text)?),
            (None, Some(name)) => Err(name.clone()),
            _ => {
                return Err(ToolError::invalid_argument(
                    "an extra shape needs exactly one of `char` and `name`",
                ));
            }
        };
        let row: Vec<usize> = analysis
            .candidates
            .iter()
            .filter(|c| c.row == extra.row)
            .map(|c| c.index)
            .collect();
        let at = match (extra.index, extra.index_from_end) {
            (Some(i), None) => row.get(i),
            (None, Some(i)) => i
                .checked_add(1)
                .and_then(|n| row.len().checked_sub(n))
                .and_then(|k| row.get(k)),
            _ => {
                return Err(ToolError::invalid_argument(
                    "an extra shape needs exactly one of `index` and `index_from_end`",
                ));
            }
        };
        let Some(&index) = at else {
            return Err(ToolError::invalid_argument(format!(
                "row {} has no shape at that position (it has {})",
                extra.row,
                row.len()
            )));
        };
        if !taken.insert(index) {
            return Err(ToolError::invalid_argument(format!(
                "two extra shapes name the same shape (row {}): name each shape once",
                extra.row
            )));
        }
        match piece {
            Ok(ch) => out.push((vec![index], ch)),
            Err(name) => named.push((index, name)),
        }
    }
    let mut rest = analysis.clone();
    rest.candidates.retain(|c| !taken.contains(&c.index));
    let expected: Vec<usize> = op.layout.iter().map(|r| r.chars().count()).collect();
    for (r, (text, matched)) in op
        .layout
        .iter()
        .zip(forma_trace::match_rows(&rest, &expected, stroke))
        .enumerate()
    {
        let groups = match matched {
            RowMatch::Exact { groups } | RowMatch::Grouped { groups } => groups,
            RowMatch::Ambiguous {
                best,
                second,
                ratio,
            } => {
                attention.push(AttentionItem {
                    kind: "ambiguous_grouping".into(),
                    glyph: None,
                    row: Some(r),
                    reason: format!(
                        "two ways to group the shapes of this row are about as likely \
                         ({best:?} or {second:?}, cost ratio {ratio:.2}); trace it with \
                         image_trace and `candidates`"
                    ),
                });
                continue;
            }
            RowMatch::Mismatch {
                expected,
                found,
                reason,
                ..
            } => {
                if expected > 0 {
                    attention.push(AttentionItem {
                        kind: "row_mismatch".into(),
                        glyph: None,
                        row: Some(r),
                        reason: format!("{expected} character(s), {found} shape(s): {reason}"),
                    });
                }
                continue;
            }
            _ => continue,
        };
        out.extend(groups.into_iter().zip(text.chars()));
    }
    Ok((out, named))
}

/// The capitals with a flat top: they give a row's cap line.
const CAP_REFERENCE: &str = "EFHILTZ";
/// The lowercase without ascender, descender or dot: they give a row's
/// x-height line.
const X_REFERENCE: &str = "acemnorsuvwxz";
/// The span a scale is written over (any positive value gives the same
/// scale).
const SCALE_SPAN_PX: f64 = 100.0;
/// The longest `source_label`, in characters.
const MAX_SOURCE_LABEL: usize = 200;

/// How the rows of a sheet with lowercase are scaled.
struct SheetScales {
    /// One per row that can be scaled.
    rows: Vec<forma_trace::RowScale>,
    /// The x-height the sheet's lowercase measure, in font units, when it
    /// also has capitals to scale from.
    x_height: Option<f64>,
    /// Rows of letters that cannot be scaled: lowercase without an x-height
    /// letter and no other row to take the scale from.
    unscalable: BTreeSet<usize>,
}

fn median_of(mut values: Vec<f64>) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    values.sort_by(f64::total_cmp);
    Some(values[values.len() / 2])
}

/// The scales of a sheet by letter class (spec §5.4): capitals with a flat
/// top give the cap line, lowercase without ascender, descender or dot the
/// x-height line. With capitals, every row takes their scale (its own, or
/// the sheet's when it has none), so the lowercase keep their drawn
/// proportion and their x-height is measured; with lowercase only, the
/// x-height line is scaled to `x_units`. `None` when the sheet has no
/// lowercase: it is scaled by its cap height as before.
fn sheet_scales(
    analysis: &forma_trace::Analysis,
    matched: &[(Vec<usize>, char)],
    cap_units: f64,
    x_units: f64,
) -> Option<SheetScales> {
    let mut caps: std::collections::BTreeMap<usize, Vec<usize>> = Default::default();
    let mut xs: std::collections::BTreeMap<usize, Vec<usize>> = Default::default();
    let mut lower_rows = BTreeSet::new();
    let mut letter_rows = BTreeSet::new();
    for (group, ch) in matched {
        let Some(row) = group
            .first()
            .and_then(|&i| analysis.candidates.get(i))
            .map(|c| c.row)
        else {
            continue;
        };
        if let [only] = group.as_slice() {
            if CAP_REFERENCE.contains(*ch) {
                caps.entry(row).or_default().push(*only);
            }
            if X_REFERENCE.contains(*ch) {
                xs.entry(row).or_default().push(*only);
            }
        }
        if is_lowercase_letter(*ch) {
            lower_rows.insert(row);
        }
        if ch.is_alphabetic() {
            letter_rows.insert(row);
        }
    }
    if lower_rows.is_empty() {
        return None;
    }
    // Font units per pixel, by row.
    let mut per_row = std::collections::BTreeMap::new();
    for (&row, refs) in &caps {
        let Some(r) = analysis.rows.get(row) else {
            continue;
        };
        // A row of capitals only has its cap line measured on the mask; in
        // a mixed row the reference capitals' boxes give it.
        let line = if lower_rows.contains(&row) {
            forma_trace::measure_line(analysis, refs).map(|(top, _)| top)
        } else {
            Some(r.cap_px)
        };
        if let Some(line) = line {
            let height = r.baseline_px - line;
            if height.is_finite() && height > 0.0 {
                per_row.insert(row, cap_units / height);
            }
        }
    }
    let mut x_height = None;
    let sheet = if let Some(k) = median_of(per_row.values().copied().collect()) {
        let measured: Vec<f64> = xs
            .iter()
            .filter_map(|(row, refs)| {
                let k = per_row.get(row).copied().unwrap_or(k);
                forma_trace::measure_line(analysis, refs).map(|(top, bottom)| (bottom - top) * k)
            })
            .collect();
        x_height = median_of(measured);
        Some(k)
    } else {
        for (&row, refs) in &xs {
            if let Some((top, bottom)) = forma_trace::measure_line(analysis, refs) {
                let height = bottom - top;
                if height.is_finite() && height > 0.0 {
                    per_row.insert(row, x_units / height);
                }
            }
        }
        median_of(per_row.values().copied().collect())
    };
    let mut rows = Vec::new();
    let mut unscalable = BTreeSet::new();
    for r in &analysis.rows {
        let k = match (per_row.get(&r.index), sheet) {
            (Some(&k), _) | (None, Some(k)) => k,
            (None, None) if letter_rows.contains(&r.index) => {
                unscalable.insert(r.index);
                continue;
            }
            // A row without letters is scaled by its own height, as before.
            (None, None) => {
                let height = r.baseline_px - r.cap_px;
                if !(height.is_finite() && height > 0.0) {
                    continue;
                }
                cap_units / height
            }
        };
        rows.push(forma_trace::RowScale {
            row: r.index,
            line_px: r.baseline_px - SCALE_SPAN_PX,
            baseline_px: r.baseline_px,
            units: k * SCALE_SPAN_PX,
        });
    }
    Some(SheetScales {
        rows,
        x_height,
        unscalable,
    })
}

/// The command that takes `code` from the glyph of `font` (other than
/// `keep`) holding it as an extra code point (a unicase capital's
/// lowercase), so that `keep` can have it; `None` when no glyph holds it
/// that way.
fn release_code(font: &Font, code: u32, keep: &str) -> Option<(String, Command)> {
    let holder = font
        .glyphs
        .values()
        .find(|g| g.name != keep && g.unicodes.contains(&code))?;
    if holder.unicodes.first() == Some(&code) {
        return None;
    }
    let unicodes: Vec<u32> = holder
        .unicodes
        .iter()
        .copied()
        .filter(|&c| c != code)
        .collect();
    Some((
        holder.name.clone(),
        Command::UpdateGlyph {
            glyph: GlyphRef::Name(holder.name.clone()),
            name: None,
            unicodes: Some(unicodes),
            export: None,
        },
    ))
}

/// What the kern stage does.
enum KernPlan {
    /// These commands, which fit in the transaction; `grouped` when the
    /// pairs go through groups of look-alike sides; `partial` with the
    /// commands the pairs against the partners would have taken, when they
    /// did not fit and only the glyphs of the call are kerned.
    Fits {
        cmds: Vec<Command>,
        grouped: bool,
        partial: Option<usize>,
    },
    /// Kerning would take this many commands, more than the transaction has
    /// room for: nothing is changed.
    TooMany(usize),
}

/// The commands that kern `glyphs` (the glyphs of this call) among
/// themselves and against `partners`, in at most `room` commands.
///
/// First the pairs whose sides are all glyphs of this call go, and the
/// groups made only of them that no other pair uses (an earlier call's):
/// the user's pairs, and every pair with another glyph, stay. Then the new
/// pairs: glyph to glyph if they fit, else through groups (without
/// partners only: a group would gather old glyphs too). Against partners
/// only the pairs with a glyph of this call are kept. Everything is
/// computed before anything changes, so too many commands change nothing.
fn kern_commands(
    font: &Font,
    master: MasterId,
    glyphs: &[GlyphRef],
    partners: &[GlyphRef],
    room: usize,
) -> Result<KernPlan, ToolError> {
    let mine: BTreeSet<GlyphId> = glyphs.iter().filter_map(|r| r.resolve(font)).collect();
    let all_mine =
        |side: &KernRef| match side {
            KernRef::Glyph(id) => mine.contains(id),
            KernRef::Group(id) => font.kerning.groups.get(id).is_some_and(|g| {
                !g.members.is_empty() && g.members.iter().all(|m| mine.contains(m))
            }),
        };
    let stale: Vec<(KernRef, KernRef)> = font
        .kerning
        .pairs
        .get(&master)
        .into_iter()
        .flat_map(|pairs| pairs.keys())
        .filter(|(first, second)| all_mine(first) && all_mine(second))
        .copied()
        .collect();
    let mut clear: Vec<Command> = stale
        .iter()
        .map(|(first, second)| Command::SetKerningPair {
            master: Some(master),
            first: input_of(font, *first),
            second: input_of(font, *second),
            value: 0.0,
        })
        .collect();
    for group in font.kerning.groups.values() {
        let used = font.kerning.pairs.iter().any(|(m, pairs)| {
            pairs.keys().any(|key| {
                (key.0 == KernRef::Group(group.id) || key.1 == KernRef::Group(group.id))
                    && !(*m == master && stale.contains(key))
            })
        });
        if all_mine(&KernRef::Group(group.id)) && !used {
            clear.push(Command::DeleteKerningGroup {
                name: group.name.clone(),
                side: group.side,
            });
        }
    }
    let cleared = Steps::of(&Arc::new(font.clone()), clear.clone())?.after;
    let kern = |grouping: bool| -> Result<Vec<Command>, ToolError> {
        let mut list = glyphs.to_vec();
        list.extend(partners.iter().cloned());
        let (_, cmds) = kerning_auto_commands(
            &cleared,
            KerningAutoOpArgs {
                master: Some(master),
                glyphs: Some(list),
                strength: None,
                min_value: None,
                max_ratio: None,
                min_distance: None,
                grouping: Some(grouping),
                replace: false,
                detail: Detail::Summary,
            },
        )?;
        if partners.is_empty() {
            return Ok(cmds);
        }
        let new = |side: &KernRefInput| match side {
            KernRefInput::Glyph(r) => r.resolve(&cleared).is_some_and(|id| mine.contains(&id)),
            KernRefInput::Group(_) => false,
        };
        Ok(cmds
            .into_iter()
            .filter(|cmd| {
                matches!(cmd, Command::SetKerningPair { first, second, .. }
                    if new(first) || new(second))
            })
            .collect())
    };
    let ungrouped = kern(false)?;
    if clear.len() + ungrouped.len() <= room {
        clear.extend(ungrouped);
        return Ok(KernPlan::Fits {
            cmds: clear,
            grouped: false,
            partial: None,
        });
    }
    if !partners.is_empty() {
        // Too many against the partners: the glyphs of the call are still
        // kerned among themselves.
        let wanted = clear.len() + ungrouped.len();
        return Ok(match kern_commands(font, master, glyphs, &[], room)? {
            KernPlan::Fits { cmds, grouped, .. } => KernPlan::Fits {
                cmds,
                grouped,
                partial: Some(wanted),
            },
            too_many => too_many,
        });
    }
    match kern(true) {
        Ok(grouped) if clear.len() + grouped.len() <= room => {
            clear.extend(grouped);
            Ok(KernPlan::Fits {
                cmds: clear,
                grouped: true,
                partial: None,
            })
        }
        Ok(grouped) => Ok(KernPlan::TooMany(clear.len() + grouped.len())),
        // A group of the font that keeps other glyphs holds one of these:
        // the groups cannot be planned around it.
        Err(_) => Ok(KernPlan::TooMany(clear.len() + ungrouped.len())),
    }
}

/// Whether a source label says the image was made by AI: a word `IA` or
/// `AI`, in any case.
fn labeled_ai(label: &str) -> bool {
    label
        .split(|c: char| !c.is_alphanumeric())
        .any(|word| word.eq_ignore_ascii_case("ia") || word.eq_ignore_ascii_case("ai"))
}

/// Whether the glyph `name` of `font` has ink in `master`.
fn has_ink(font: &Font, name: &str, master: MasterId) -> Result<bool, ToolError> {
    let Some(glyph) = font.glyph_by_name(name) else {
        return Ok(false);
    };
    forma_geometry::layer_bbox(font, glyph.id, master)
        .map(|rect| rect.is_some())
        .map_err(|error| ToolError::invalid_argument(error.to_string()))
}

/// The strategy the provenance of a `dotlessi` derived from `i` records, so
/// that a later call can tell it from one drawn by hand.
const DERIVED_FROM_I: &str = "derive:i";

/// Whether the `dotlessi` of `font` is one [`derive_dotless_i`] made and
/// nobody edited since.
fn dotless_is_derived(font: &Font) -> bool {
    font.glyph_by_name("dotlessi")
        .and_then(|g| g.provenance.as_ref())
        .is_some_and(|p| {
            p.source == Source::Composed
                && !p.edited
                && matches!(&p.detail, ProvenanceDetail::Synthesized { strategy, .. }
                    if strategy == DERIVED_FROM_I)
        })
}

/// Adds `dotlessi` (U+0131), derived from `i` without its dot, when the
/// font has an `i` and no `dotlessi`; derives it again when this call traced
/// the `i` (`i_traced`) and the `dotlessi` is one derived before (a drawn
/// one stays). When `i` has no separate dot, says that `dotlessi` (and so
/// `í`) needs a design.
fn derive_dotless_i(
    steps: &mut Steps,
    master: MasterId,
    produced: &mut BTreeSet<String>,
    attention: &mut Vec<AttentionItem>,
) -> Result<(), ToolError> {
    const NAME: &str = "dotlessi";
    let font = &steps.after;
    let Some(i) = font.glyph_by_name("i") else {
        return Ok(());
    };
    let again = font.glyph_by_name(NAME).is_some();
    if again && !(produced.contains("i") && dotless_is_derived(font)) {
        return Ok(());
    }
    let advance_width = i
        .layers
        .get(&master)
        .map_or(0.0, |layer| layer.advance_width);
    match crate::tools::dotless::dotless_i(font, master)? {
        Some(paths) => {
            if again {
                steps.push(Command::SetOutline {
                    glyph: GlyphRef::Name(NAME.to_owned()),
                    master: Some(master),
                    paths,
                })?;
                steps.push(Command::SetMetrics {
                    glyph: GlyphRef::Name(NAME.to_owned()),
                    master: Some(master),
                    advance_width: Some(advance_width),
                    lsb: None,
                    rsb: None,
                })?;
            } else {
                let taken = font.glyphs.values().any(|g| g.unicodes.contains(&0x131));
                steps.push(Command::CreateGlyph {
                    name: NAME.to_owned(),
                    unicodes: if taken { Vec::new() } else { vec![0x131] },
                    advance_width,
                    paths,
                })?;
            }
            // Made from i like a composite from its base: it follows i.
            let detail = ProvenanceDetail::Synthesized {
                recipe: NAME.to_owned(),
                recipe_version: 1,
                strategy: DERIVED_FROM_I.to_owned(),
                sources: vec!["i".to_owned()],
                style_score: 1.0,
            };
            steps.push(Command::SetProvenance {
                glyph: GlyphRef::Name(NAME.to_owned()),
                provenance: Some(Provenance::pending(Source::Composed, 0, detail)),
            })?;
            produced.insert(NAME.to_owned());
        }
        None if again => attention.push(AttentionItem {
            kind: "needs_design".into(),
            glyph: Some(NAME.to_owned()),
            row: None,
            reason: "the new i has no separate dot to take off: dotlessi keeps the old design; \
                     draw it again"
                .into(),
        }),
        None => attention.push(AttentionItem {
            kind: "needs_design".into(),
            glyph: Some(NAME.to_owned()),
            row: None,
            reason: "the i has no separate dot to take off: draw dotlessi (U+0131), then \
                     compose the i with an accent on it with glyph_compose"
                .into(),
        }),
    }
    Ok(())
}

/// Computes every stage on one scratch state.
fn plan(engine: &Engine, font: &Arc<Font>, op: &FontFromImageOpArgs) -> Result<Planned, ToolError> {
    let profile = op
        .profile
        .clone()
        .unwrap_or_else(|| default_profile(font, &op.layout).to_owned());
    let codes = forma_validate::charset::profile(&profile).ok_or_else(|| {
        ToolError::invalid_argument(format!(
            "unknown profile '{profile}'; the profiles are: {}",
            forma_validate::charset::PROFILES.join(", ")
        ))
    })?;
    let mut opts = trace_options(op.color.as_deref(), op.tolerance)?;
    if let Some(f) = op.fidelity {
        opts.fidelity = f;
    }
    if let Some(e) = op.extractor {
        opts.extractor = e;
    }
    if let Some(level) = op.isoline {
        if !(0.3..=0.7).contains(&level) {
            return Err(ToolError::invalid_argument(format!(
                "`isoline` must be between 0.3 and 0.7, not {level}"
            )));
        }
        opts.isoline = level;
    }
    let master = find_master(font, op.master)?;
    let source_label = match op.source_label.as_deref().map(str::trim) {
        Some(label) if label.chars().count() > MAX_SOURCE_LABEL => {
            return Err(ToolError::invalid_argument(format!(
                "`source_label` has {} characters; the limit is {MAX_SOURCE_LABEL}",
                label.chars().count()
            )));
        }
        Some("") | None => None,
        Some(label) => Some(label.to_owned()),
    };
    let mut stages = Vec::new();
    let mut attention = Vec::new();

    // Trace.
    let started = Instant::now();
    let (image, sha) = read_image_hashed(engine, &op.path)?;
    let analysis = forma_trace::analyze(&image, &opts).map_err(from_trace_error)?;
    let stroke = forma_trace::typical_stroke_px(&image, &opts).map_err(from_trace_error)?;
    let (mut matched, mut named) = match_layout(&analysis, op, stroke, &mut attention)?;
    let cap = cap_height(font, master)?;
    let x_units = font
        .masters
        .iter()
        .find(|m| m.id == master)
        .map_or(cap * 5.0 / 7.0, |m| m.metrics.x_height);
    let scales = sheet_scales(&analysis, &matched, cap, x_units);
    if let Some(scales) = scales.as_ref().filter(|s| !s.unscalable.is_empty()) {
        matched.retain(|(group, _)| {
            group
                .first()
                .and_then(|&i| analysis.candidates.get(i))
                .is_none_or(|c| !scales.unscalable.contains(&c.row))
        });
        named.retain(|(index, _)| {
            analysis
                .candidates
                .get(*index)
                .is_none_or(|c| !scales.unscalable.contains(&c.row))
        });
        for &row in &scales.unscalable {
            attention.push(AttentionItem {
                kind: "row_unscalable".into(),
                glyph: None,
                row: Some(row),
                reason: format!(
                    "row {row} was not traced: its lowercase have no x-height letter ({X_REFERENCE}) \
                     to scale from and the sheet has no capitals; add one to the row"
                ),
            });
        }
    }
    if matched.is_empty() && named.is_empty() {
        return Err(ToolError::invalid_argument(
            "no row of the image matches the layout: nothing to trace",
        )
        .with_details(json!({ "attention": attention })));
    }
    let mut names = BTreeSet::new();
    let mut assignments = Vec::with_capacity(matched.len());
    let primaries: BTreeSet<u32> = matched.iter().map(|(_, ch)| u32::from(*ch)).collect();
    let mut unicase_skipped = Vec::new();
    // Code points to take from a unicase capital: (code, new glyph).
    let mut released: Vec<(u32, String)> = Vec::new();
    if op.mode == Mode::Add {
        let existing: Vec<String> = matched
            .iter()
            .map(|(_, ch)| forma_validate::charset::glyph_name(u32::from(*ch)))
            .chain(named.iter().map(|(_, name)| name.clone()))
            .filter(|name| font.glyph_by_name(name).is_some())
            .collect();
        if !existing.is_empty() {
            return Err(ToolError::invalid_argument(format!(
                "`mode: add` adds new glyphs only, and the document already has {}: leave them \
                 out of the layout, or use `mode: replace` to trace them again",
                existing.join(", ")
            ))
            .with_details(json!({ "existing": existing })));
        }
    }
    for (group, ch) in &matched {
        let cp = u32::from(*ch);
        let name = forma_validate::charset::glyph_name(cp);
        if !names.insert(name.clone()) {
            return Err(ToolError::invalid_argument(format!(
                "the character {ch:?} appears twice in the layout"
            )));
        }
        let (candidate, candidates) = if group.len() == 1 {
            (Some(group[0]), None)
        } else {
            (None, Some(group.clone()))
        };
        // The profile's extra code points (a capital's lowercase) are left
        // off when the layout draws that character too or another glyph of
        // the document has it.
        let mut unicodes = Vec::new();
        for code in forma_validate::charset::glyph_codepoints(&profile, cp) {
            let holder = font
                .glyphs
                .values()
                .find(|g| g.name != name && g.unicodes.contains(&code));
            // A lowercase a unicase capital also answers for moves to its
            // own glyph, also when that capital is traced again in this
            // call: the release runs before any glyph of the layout, in
            // whatever order the layout lists them.
            if code == cp && holder.is_some_and(|g| g.unicodes.first() != Some(&code)) {
                released.push((code, name.clone()));
                unicodes.push(CodePoint(code));
                continue;
            }
            let taken_elsewhere = holder.is_some();
            if code != cp && (primaries.contains(&code) || taken_elsewhere) {
                unicase_skipped.push(format!("{name} without U+{code:04X}"));
                continue;
            }
            unicodes.push(CodePoint(code));
        }
        assignments.push(Assignment {
            candidate,
            candidates,
            name,
            unicodes,
        });
    }
    for (index, name) in &named {
        if !names.insert(name.clone()) {
            return Err(ToolError::invalid_argument(format!(
                "the glyph {name:?} appears twice in the layout and the extra shapes"
            )));
        }
        assignments.push(Assignment {
            candidate: Some(*index),
            candidates: None,
            name: name.clone(),
            unicodes: Vec::new(),
        });
    }
    if !unicase_skipped.is_empty() {
        attention.push(AttentionItem {
            kind: "unicase_skipped".into(),
            glyph: None,
            row: None,
            reason: format!(
                "code points another glyph already has were left off: {}",
                unicase_skipped.join(", ")
            ),
        });
    }
    let groups: Vec<Vec<usize>> = matched
        .iter()
        .map(|(g, _)| g.clone())
        .chain(named.iter().map(|(index, _)| vec![*index]))
        .collect();
    let traced = match &scales {
        Some(scales) => forma_trace::trace_groups_scaled(
            &image,
            &opts,
            &groups,
            &scales.rows,
            font.units_per_em,
        ),
        None => forma_trace::trace_groups(&image, &opts, &groups, cap, font.units_per_em),
    }
    .map_err(from_trace_error)?;
    let mut steps = Steps::of(font, Vec::new())?;
    let mut moved = Vec::new();
    for (code, to) in &released {
        if let Some((from, cmd)) = release_code(&steps.after, *code, to) {
            steps.push(cmd)?;
            moved.push(format!("U+{code:04X} from {from} to {to}"));
        }
    }
    let ai = source_label.as_deref().is_some_and(labeled_ai);
    let auto = engine.config().policy == crate::Policy::Auto;
    let label_look = match source_label.as_deref() {
        Some(label) if ai => Some(format!(
            "traced from an image labeled as generated by AI (\"{label}\"): look at it before \
             approving"
        )),
        Some(label) if auto => Some(format!(
            "traced from a labeled source (\"{label}\"): under the auto policy it waits for a \
             look"
        )),
        _ => None,
    };
    for mut cmd in trace_commands(font, op.master, &assignments, &traced, &sha) {
        if let Command::SetProvenance {
            provenance: Some(provenance),
            ..
        } = &mut cmd
        {
            provenance.source_label.clone_from(&source_label);
            if let Some(look) = &label_look {
                provenance.attention.push(look.clone());
            }
        }
        steps.push(cmd)?;
    }
    if let Some(look) = &label_look {
        attention.push(AttentionItem {
            kind: "needs_review".into(),
            glyph: None,
            row: None,
            reason: format!("every traced glyph: {look}"),
        });
    }
    if let Some(x_height) = scales.as_ref().and_then(|s| s.x_height) {
        steps.push(Command::SetVerticalMetrics {
            master: Some(master),
            ascender: None,
            descender: None,
            x_height: Some(x_height.round()),
            cap_height: None,
        })?;
    }
    let mut traced_detail = Vec::new();
    for (a, g) in assignments.iter().zip(&traced) {
        if g.needs_review {
            attention.push(AttentionItem {
                kind: "needs_review".into(),
                glyph: Some(a.name.clone()),
                row: None,
                reason: brief(&g.reasons),
            });
        }
        traced_detail.push(json!({
            "name": a.name, "candidates": g.candidates, "iou": g.iou,
            "quality": g.quality, "attempt": g.attempt, "reasons": g.reasons,
        }));
    }
    let review = traced.iter().filter(|g| g.needs_review).count();
    stages.push(stage(
        "trace",
        if review > 0 { "warn" } else { "ok" },
        json!({ "glyphs": traced.len(), "needs_review": review, "shapes": analysis.candidates.len() }),
        started,
    ));

    // Glyphs traced again move under the composites built on them before
    // this call (an Á from an earlier run): those follow, as they follow
    // spacing.
    let retraced: Vec<GlyphId> = assignments
        .iter()
        .filter_map(|a| font.glyph_by_name(&a.name).map(|g| g.id))
        .collect();
    if !retraced.is_empty() {
        let (cmds, _) = realign_composites(font, &steps.after, master, &retraced)?;
        for cmd in cmds {
            steps.push(cmd)?;
        }
    }

    // A stage runs only if the toolset of its tool is enabled: what the
    // operator turned off on this server the pipeline does not do either.
    // (A tool profile only narrows the catalogue an agent sees; the stages
    // still run.)
    let mut disabled = Vec::new();
    let mut allowed = |stage: &str, tool: &str, wanted: bool| -> bool {
        if !wanted {
            return false;
        }
        let ok =
            crate::registry::find(tool).is_some_and(|spec| engine.is_toolset_enabled(spec.toolset));
        if !ok {
            disabled.push(format!("{stage} (the toolset of {tool} is disabled)"));
        }
        ok
    };
    let run_synthesize = allowed("synthesize", "glyph_synthesize", op.stages.synthesize);
    let run_anchors = allowed("anchors", "anchors_auto", op.stages.anchors);
    let run_compose = allowed("compose", "glyph_compose", op.stages.compose);
    let run_space = allowed("space", "spacing_auto", op.stages.space);
    let run_kern = allowed("kern", "kerning_auto", op.stages.kern);
    let run_fit = allowed("fit_metrics", "metrics_fit", op.stages.fit_metrics);
    if !disabled.is_empty() {
        attention.push(AttentionItem {
            kind: "stage_disabled".into(),
            glyph: None,
            row: None,
            reason: format!("stages not run: {}", disabled.join(", ")),
        });
    }

    // The glyphs the call makes: only they are spaced and kerned.
    let mut produced: BTreeSet<String> = assignments.iter().map(|a| a.name.clone()).collect();
    let mut composed_names: BTreeSet<String> = BTreeSet::new();
    let mut unspaced: BTreeSet<String> = BTreeSet::new();
    let mut synthesized: BTreeSet<String> = BTreeSet::new();
    let default_master = op.master.is_none_or(|m| m == font.default_master().id);

    // Synthesize what the image lacks.
    let started = Instant::now();
    let mut synth_detail = Value::Null;
    if run_synthesize {
        match synthesize_commands(
            &steps.after,
            op.master,
            &profile,
            None,
            None,
            forma_synth::MIN_STYLE_SCORE,
        ) {
            Ok(synthesis) => {
                let made = synthesis.made.len();
                let mut by_reason: std::collections::BTreeMap<String, Vec<String>> =
                    std::collections::BTreeMap::new();
                for m in &synthesis.made {
                    produced.insert(m.name.clone());
                    synthesized.insert(m.name.clone());
                    if matches!(
                        m.class,
                        forma_synth::Class::Mark | forma_synth::Class::Space
                    ) {
                        unspaced.insert(m.name.clone());
                    }
                    if !m.score.reasons.is_empty() {
                        by_reason
                            .entry(brief(&m.score.reasons))
                            .or_default()
                            .push(m.name.clone());
                    }
                }
                // One item per reason, naming its glyphs: the same remark on
                // fifty glyphs is one thing to look at, not fifty.
                for (reason, names) in by_reason {
                    let (glyph, reason) = match names.as_slice() {
                        [one] => (Some(one.clone()), reason),
                        _ => (None, format!("{}: {reason}", names.join(", "))),
                    };
                    attention.push(AttentionItem {
                        kind: "needs_review".into(),
                        glyph,
                        row: None,
                        reason,
                    });
                }
                if !synthesis.needs_design.is_empty() {
                    attention.push(AttentionItem {
                        kind: "needs_design".into(),
                        glyph: None,
                        row: None,
                        reason: format!(
                            "no glyph in the drawing's style could be made for {}: draw or \
                             trace them (glyph_synthesize lists why)",
                            synthesis
                                .needs_design
                                .iter()
                                .map(|n| n.name.as_str())
                                .collect::<Vec<_>>()
                                .join(", ")
                        ),
                    });
                }
                if !synthesis.skipped.is_empty() {
                    attention.push(AttentionItem {
                        kind: "unicase_skipped".into(),
                        glyph: None,
                        row: None,
                        reason: format!(
                            "code points another glyph already has were left off: {}",
                            synthesis.skipped.join(", ")
                        ),
                    });
                }
                let needs_design = synthesis.needs_design.len();
                synth_detail = json!({
                    "made": synthesis.made, "needs_design": synthesis.needs_design,
                });
                for cmd in synthesis.cmds {
                    steps.push(cmd)?;
                }
                stages.push(stage(
                    "synthesize",
                    if needs_design == 0 { "ok" } else { "warn" },
                    json!({ "made": made, "needs_design": needs_design }),
                    started,
                ));
            }
            Err(error) => {
                // Too few traced glyphs to learn the style from is expected
                // (a partial image): the stage is skipped, not failed.
                let sparse = error.code == ErrorCode::InvalidArgument
                    && error.message.contains("traced glyphs");
                attention.push(AttentionItem {
                    kind: if sparse {
                        "synthesis_skipped"
                    } else {
                        "stage_failed"
                    }
                    .into(),
                    glyph: None,
                    row: None,
                    reason: format!("synthesis: {}", error.message),
                });
                stages.push(stage(
                    "synthesize",
                    if sparse { "skipped" } else { "fail" },
                    json!({}),
                    started,
                ));
            }
        }
    } else {
        stages.push(stage("synthesize", "skipped", json!({}), started));
    }

    // Place the anchors of the glyphs the call made (their outlines are
    // new, so the rule's anchors are placed again), of the composites built
    // on them, and of the profile's marks (kept where they are).
    // `dotlessi` (the base of the accented i) is derived before the anchors,
    // so that it gets them like every glyph the call makes.
    if run_compose && default_master && profile != "unicase-es" {
        derive_dotless_i(&mut steps, master, &mut produced, &mut attention)?;
    }
    let started = Instant::now();
    if run_anchors {
        let marks: BTreeSet<&str> = compositions(&profile)
            .iter()
            .map(|(_, _, mark, _)| *mark)
            .collect();
        let made: BTreeSet<GlyphId> = produced
            .iter()
            .filter_map(|n| steps.after.glyph_by_name(n).map(|g| g.id))
            .collect();
        let mut renewed: Vec<GlyphRef> = Vec::new();
        for id in &steps.after.glyph_order {
            let Some(glyph) = steps.after.glyphs.get(id) else {
                continue;
            };
            let built_on_made = glyph.layers.get(&master).is_some_and(|layer| {
                layer.paths.is_empty()
                    && layer
                        .components
                        .first()
                        .is_some_and(|c| made.contains(&c.base))
            });
            if made.contains(id) || built_on_made {
                renewed.push(GlyphRef::Id(*id));
            }
        }
        let kept: Vec<GlyphRef> = marks
            .iter()
            .filter(|m| !produced.contains(**m))
            .filter_map(|m| steps.after.glyph_by_name(m).map(|g| GlyphRef::Id(g.id)))
            .collect();
        let mut placed = 0;
        for (glyphs, replace) in [(renewed, true), (kept, false)] {
            if glyphs.is_empty() {
                continue;
            }
            let (_, cmds) = anchors_auto_commands(
                &steps.after,
                AnchorsAutoOpArgs {
                    glyphs: Some(glyphs),
                    master: Some(master),
                    replace,
                },
            )?;
            placed += cmds.len();
            for cmd in cmds {
                steps.push(cmd)?;
            }
        }
        stages.push(stage("anchors", "ok", json!({ "glyphs": placed }), started));
    } else {
        stages.push(stage("anchors", "skipped", json!({}), started));
    }

    // Compose the accented letters of the profile.
    let started = Instant::now();
    if run_compose && !default_master {
        attention.push(AttentionItem {
            kind: "compose_skipped".into(),
            glyph: None,
            row: None,
            reason: "accented letters are composed in the default master only: compose them \
                     there with glyph_compose"
                .into(),
        });
        stages.push(stage("compose", "skipped", json!({}), started));
    } else if run_compose {
        let mut composed = 0;
        let mut missing_marks = BTreeSet::new();
        let mut undrawn = Vec::new();
        for (accented, base_name, mark, position) in compositions(&profile) {
            let name = forma_validate::charset::glyph_name(u32::from(accented));
            if steps.after.glyph_by_name(&name).is_some()
                || steps.after.glyph_by_name(&base_name).is_none()
            {
                continue;
            }
            if steps.after.glyph_by_name(mark).is_none() {
                missing_marks.insert(mark);
                continue;
            }
            // A base or mark created but not drawn yet cannot be placed: the
            // letter waits for it instead of failing the call.
            if !has_ink(&steps.after, &base_name, master)? || !has_ink(&steps.after, mark, master)?
            {
                undrawn.push(name);
                continue;
            }
            let mut unicodes = Vec::new();
            for code in forma_validate::charset::glyph_codepoints(&profile, u32::from(accented)) {
                // An accented lowercase a unicase capital also answers for
                // moves to its own glyph.
                if code == u32::from(accented)
                    && accented.is_lowercase()
                    && let Some((from, cmd)) = release_code(&steps.after, code, &name)
                {
                    steps.push(cmd)?;
                    moved.push(format!("U+{code:04X} from {from} to {name}"));
                }
                if !steps
                    .after
                    .glyphs
                    .values()
                    .any(|g| g.unicodes.contains(&code))
                {
                    unicodes.push(CodePoint(code));
                }
            }
            // By the anchors when the base has `x` and the mark `_x` (the
            // same place as the box rule, anchors_auto's rule), so that the
            // composite carries the mark's anchors for the next mark.
            let attach = match position {
                MarkPosition::Above => Some("top"),
                MarkPosition::Below => Some("bottom"),
                _ => None,
            };
            let has = |glyph: &str, anchor: &str| {
                steps
                    .after
                    .glyph_by_name(glyph)
                    .and_then(|g| g.layers.get(&master))
                    .is_some_and(|layer| layer.anchors.iter().any(|a| a.name == anchor))
            };
            let by_anchor = attach.filter(|x| has(&base_name, x) && has(mark, &format!("_{x}")));
            let (_, cmds) = glyph_compose_commands(
                &steps.after,
                GlyphComposeOpArgs {
                    name: name.clone(),
                    unicodes,
                    base: GlyphRef::Name(base_name),
                    marks: vec![MarkPlacement {
                        glyph: GlyphRef::Name(mark.to_owned()),
                        position: if by_anchor.is_some() {
                            MarkPosition::Anchor
                        } else {
                            position
                        },
                        gap: None,
                        anchor: by_anchor.map(str::to_owned),
                    }],
                },
            )?;
            for cmd in cmds {
                steps.push(cmd)?;
            }
            produced.insert(name.clone());
            composed_names.insert(name);
            composed += 1;
        }
        if !undrawn.is_empty() {
            attention.push(AttentionItem {
                kind: "compose_skipped".into(),
                glyph: None,
                row: None,
                reason: format!(
                    "not composed, their base or mark has no outline yet: {}; draw it, then \
                     compose with glyph_compose",
                    undrawn.join(", ")
                ),
            });
        }
        if !missing_marks.is_empty() {
            attention.push(AttentionItem {
                kind: "missing_marks".into(),
                glyph: None,
                row: None,
                reason: format!(
                    "the accented letters need the marks {}: synthesize or draw them, then \
                     compose with glyph_compose",
                    missing_marks.into_iter().collect::<Vec<_>>().join(", ")
                ),
            });
        }
        stages.push(stage(
            "compose",
            "ok",
            json!({ "composed": composed }),
            started,
        ));
    } else {
        stages.push(stage("compose", "skipped", json!({}), started));
    }

    // Space the glyphs the call made (composites follow their bases).
    let started = Instant::now();
    let to_space: Vec<GlyphRef> = produced
        .iter()
        .filter(|n| !composed_names.contains(*n) && !unspaced.contains(*n))
        .map(|n| GlyphRef::Name(n.clone()))
        .collect();
    if run_space && !to_space.is_empty() {
        let refs_exist = ["H", "O"]
            .iter()
            .all(|n| steps.after.glyph_by_name(n).is_some());
        if refs_exist {
            let before = steps.after.clone();
            let spaced = plan_spacing(
                &steps.after,
                SpacingAutoOpArgs {
                    master: op.master,
                    glyphs: Some(to_space),
                    tightness: None,
                    references: None,
                    detail: Detail::Summary,
                },
            )
            .and_then(|planned| {
                let scratch = Steps::of(&Arc::new(steps.after.clone()), planned.translation.1)?;
                let (realign, realigned) =
                    realign_composites(&before, &scratch.after, planned.master, &planned.spaced)?;
                let mut cmds = scratch.cmds;
                cmds.extend(realign);
                Ok((cmds, planned.spaced.len(), realigned, planned.clamped.len()))
            });
            match spaced {
                Ok((cmds, count, realigned, clamped)) => {
                    for cmd in cmds {
                        steps.push(cmd)?;
                    }
                    stages.push(stage(
                        "space",
                        if clamped == 0 { "ok" } else { "warn" },
                        json!({ "spaced": count, "realigned": realigned, "clamped": clamped }),
                        started,
                    ));
                }
                Err(error) => {
                    attention.push(AttentionItem {
                        kind: "stage_failed".into(),
                        glyph: None,
                        row: None,
                        reason: format!("spacing: {}", error.message),
                    });
                    stages.push(stage("space", "fail", json!({}), started));
                }
            }
        } else {
            attention.push(AttentionItem {
                kind: "references".into(),
                glyph: None,
                row: None,
                reason: "spacing needs the glyphs H and O as references; space with \
                         spacing_auto and `references`"
                    .into(),
            });
            stages.push(stage("space", "skipped", json!({}), started));
        }
    } else {
        stages.push(stage("space", "skipped", json!({}), started));
    }

    // Kern the letters the call traced or composed among themselves and, in
    // add mode, against the glyphs the font already had (To, Va); the
    // synthesized glyphs wait for their review (then kerning_auto).
    let started = Instant::now();
    let to_kern: Vec<GlyphRef> = produced
        .iter()
        .filter(|n| !unspaced.contains(*n) && !synthesized.contains(*n))
        .map(|n| GlyphRef::Name(n.clone()))
        .collect();
    if run_kern && steps.after.glyph_by_name("H").is_some() && to_kern.len() > 1 {
        let partners: Vec<GlyphRef> = if op.mode == Mode::Add {
            kerning_glyphs(&steps.after, None, master)?
                .into_iter()
                .filter_map(|id| steps.after.glyphs.get(&id))
                .filter(|g| {
                    !produced.contains(&g.name)
                        && !g.name.starts_with('.')
                        && !g.provenance.as_ref().is_some_and(|p| {
                            p.source == Source::Synthesized && p.review == Review::Pending
                        })
                })
                .map(|g| GlyphRef::Id(g.id))
                .collect()
        } else {
            Vec::new()
        };
        let room = MAX_BATCH_OPS.saturating_sub(steps.cmds.len());
        match kern_commands(&steps.after, master, &to_kern, &partners, room) {
            Ok(KernPlan::Fits {
                cmds,
                grouped,
                partial,
            }) => {
                let count = cmds.len();
                for cmd in cmds {
                    steps.push(cmd)?;
                }
                if let Some(wanted) = partial {
                    attention.push(AttentionItem {
                        kind: "kerning_partial".into(),
                        glyph: None,
                        row: None,
                        reason: format!(
                            "the new glyphs are kerned among themselves; their pairs with the \
                             glyphs the font had take {wanted} commands, too many for the same \
                             transaction: kern them with kerning_auto afterwards"
                        ),
                    });
                }
                stages.push(stage(
                    "kern",
                    "ok",
                    json!({ "commands": count, "grouped": grouped }),
                    started,
                ));
            }
            Ok(KernPlan::TooMany(count)) => {
                attention.push(AttentionItem {
                    kind: "stage_failed".into(),
                    glyph: None,
                    row: None,
                    reason: format!(
                        "kerning takes {count} commands, too many for the same transaction: \
                         the kerning stays as it was; kern with kerning_auto afterwards"
                    ),
                });
                stages.push(stage(
                    "kern",
                    "skipped",
                    json!({ "commands": count }),
                    started,
                ));
            }
            Err(error) => {
                attention.push(AttentionItem {
                    kind: "stage_failed".into(),
                    glyph: None,
                    row: None,
                    reason: format!("kerning: {}", error.message),
                });
                stages.push(stage("kern", "fail", json!({}), started));
            }
        }
    } else {
        stages.push(stage("kern", "skipped", json!({}), started));
    }

    if !moved.is_empty() {
        attention.push(AttentionItem {
            kind: "codepoint_moved".into(),
            glyph: None,
            row: None,
            reason: format!(
                "lowercase code points moved from the capitals to their own glyphs: {}",
                moved.join(", ")
            ),
        });
    }

    // Fit the line to the outlines.
    let started = Instant::now();
    if run_fit {
        match crate::tools::metrics_fit::fit_metrics(&steps.after, master) {
            Ok(fitted) => {
                steps.push(Command::SetVerticalMetrics {
                    master: Some(master),
                    ascender: Some(fitted.ascender),
                    descender: Some(fitted.descender),
                    x_height: None,
                    cap_height: None,
                })?;
                let loose: Vec<&String> = fitted
                    .notes
                    .iter()
                    .filter(|note| note.starts_with("LINE_HEIGHT_LOOSE"))
                    .collect();
                for note in &loose {
                    attention.push(AttentionItem {
                        kind: "line_height_loose".into(),
                        glyph: None,
                        row: None,
                        reason: (*note).clone(),
                    });
                }
                stages.push(stage(
                    "fit_metrics",
                    if loose.is_empty() { "ok" } else { "warn" },
                    json!({
                        "ascender": fitted.ascender,
                        "descender": fitted.descender,
                        "line_height_ratio": fitted.line_height_ratio,
                    }),
                    started,
                ));
            }
            Err(error) => {
                attention.push(AttentionItem {
                    kind: "stage_skipped".into(),
                    glyph: None,
                    row: None,
                    reason: format!("fit_metrics: {}", error.message),
                });
                stages.push(stage("fit_metrics", "skipped", json!({}), started));
            }
        }
    } else {
        stages.push(stage("fit_metrics", "skipped", json!({}), started));
    }

    // Checks: collisions, coverage, the font.
    let started = Instant::now();
    let after = &steps.after;
    let ids = kerning_glyphs(after, None, master)?;
    let pairs: Vec<(GlyphId, GlyphId)> = ids
        .iter()
        .flat_map(|l| ids.iter().map(move |r| (*l, *r)))
        .collect();
    let min_distance = (f64::from(after.units_per_em) * 0.02).round();
    let checked = pairs.len() <= 250_000;
    let collisions = if checked {
        forma_spacing::collisions_among(after, master, &ids, &pairs, min_distance)
            .map_err(from_spacing_error)?
            .len()
    } else {
        0
    };
    if collisions > 0 {
        attention.push(AttentionItem {
            kind: "collisions".into(),
            glyph: None,
            row: None,
            reason: format!(
                "{collisions} pair(s) come closer than {min_distance} units; see kerning_check"
            ),
        });
    }
    stages.push(stage(
        "check_collisions",
        match (checked, collisions) {
            (false, _) => "skipped",
            (true, 0) => "ok",
            _ => "warn",
        },
        json!({ "pairs": pairs.len(), "collisions": collisions }),
        started,
    ));
    let started = Instant::now();
    let charset = forma_validate::charset::check_charset(after, codes);
    if !charset.missing.is_empty() {
        let labels: Vec<String> = charset
            .missing
            .iter()
            .take(40)
            .map(|cp| char::from_u32(*cp).map_or_else(|| format!("U+{cp:04X}"), |c| c.to_string()))
            .collect();
        attention.push(AttentionItem {
            kind: "missing_characters".into(),
            glyph: None,
            row: None,
            reason: format!(
                "{} of {} characters of {profile} have no glyph yet: {}",
                charset.missing.len(),
                charset.required,
                labels.join(" ")
            ),
        });
    }
    stages.push(stage(
        "charset",
        if charset.missing.is_empty() {
            "ok"
        } else {
            "warn"
        },
        json!({ "required": charset.required, "covered": charset.covered }),
        started,
    ));
    let started = Instant::now();
    let validated = forma_validate::validate(after);
    // The export waits while the engine asks for a look at a glyph or a
    // synthesized glyph waits for review.
    let pending = after
        .glyphs
        .values()
        .filter(|g| {
            g.provenance.as_ref().is_some_and(|p| {
                p.needs_look()
                    || (p.source == forma_model::Source::Synthesized
                        && p.review == forma_model::Review::Pending)
            })
        })
        .count();
    stages.push(stage(
        "validate",
        if validated.errors > 0 { "fail" } else { "ok" },
        json!({ "errors": validated.errors, "warnings": validated.warnings }),
        started,
    ));
    if steps.cmds.len() > MAX_BATCH_OPS {
        return Err(ToolError::new(
            ErrorCode::LimitExceeded,
            format!(
                "the change takes {} commands; the limit of one transaction is {MAX_BATCH_OPS}: \
                 run the stages in several calls (see `stages`)",
                steps.cmds.len()
            ),
        )
        .with_details(json!({ "limit": MAX_BATCH_OPS, "actual": steps.cmds.len() })));
    }
    stable_refs(font, &mut steps)?;
    let detail = json!({
        "synthesized": synth_detail,
        "traced": traced_detail,
        "attention": attention,
        "validate": validated,
        "stroke_px": stroke,
    });
    Ok(Planned {
        label: format!("Font from image ({} glyphs)", traced.len()),
        steps,
        stages,
        attention,
        detail,
        pending,
        seen: Seen {
            image,
            analysis,
            matched,
            master,
        },
    })
}

/// Refers to the glyphs the transaction creates by their names in its
/// commands: their ids on the scratch state are drawn anew on every run,
/// and a plan must describe the same commands when it is committed (the
/// call runs again then). Names are unique, so the commands do the same.
fn stable_refs(before: &Font, steps: &mut Steps) -> Result<(), ToolError> {
    let created: std::collections::HashMap<String, String> = steps
        .after
        .glyphs
        .values()
        .filter(|g| !before.glyphs.contains_key(&g.id))
        .map(|g| (g.id.to_string(), g.name.clone()))
        .collect();
    if created.is_empty() {
        return Ok(());
    }
    fn walk(value: &mut Value, created: &std::collections::HashMap<String, String>) {
        match value {
            Value::String(text) => {
                if let Some(name) = created.get(text.as_str()) {
                    *text = name.clone();
                }
            }
            Value::Array(items) => items.iter_mut().for_each(|v| walk(v, created)),
            Value::Object(map) => map.values_mut().for_each(|v| walk(v, created)),
            _ => {}
        }
    }
    let mut value = serde_json::to_value(&steps.cmds).map_err(|e| {
        ToolError::invalid_argument(format!("internal error: cannot encode the commands: {e}"))
    })?;
    walk(&mut value, &created);
    steps.cmds = serde_json::from_value(value).map_err(|e| {
        ToolError::invalid_argument(format!("internal error: cannot decode the commands: {e}"))
    })?;
    Ok(())
}

/// The first two of `reasons`, and how many more there are (the report
/// holds them all).
fn brief(reasons: &[String]) -> String {
    let mut text = reasons
        .iter()
        .take(2)
        .cloned()
        .collect::<Vec<_>>()
        .join("; ");
    if reasons.len() > 2 {
        text.push_str(&format!("; +{} more in the report", reasons.len() - 2));
    }
    text
}

fn bounded(mut attention: Vec<AttentionItem>) -> (Vec<AttentionItem>, usize, bool) {
    let total = attention.len();
    attention.truncate(MAX_ATTENTION);
    (attention, total, total > MAX_ATTENTION)
}

/// What the page of the result shows besides the image.
struct PageFacts<'a> {
    stages: &'a [StageSummary],
    attention: &'a [AttentionItem],
    layout: &'a [String],
    args: &'a Value,
    engine_ms: u64,
}

/// Exports after the change: each format whose file does not exist yet,
/// then the page of the result.
fn export_after(
    engine: &mut Engine,
    actor: &Actor,
    doc: &crate::engine::DocHandle,
    export: &ExportStage,
    pending: usize,
    seen: &Seen,
    facts: &PageFacts<'_>,
) -> ExportOutcome {
    let mut out = ExportOutcome::default();
    let mut skipped = Vec::new();
    let fonts = if pending > 0 && !export.allow_pending {
        if export.ttf.is_some() || export.woff2.is_some() {
            skipped.push(format!(
                "{pending} glyph(s) need a look or, synthesized, wait for review: review them \
                 with glyph_review (or pass `allow_pending`), then export with export_font"
            ));
        }
        [None, None]
    } else {
        [export.ttf.as_ref(), export.woff2.as_ref()]
    };
    for (format, path) in ["ttf", "woff2"].into_iter().zip(fonts) {
        let Some(path) = path else { continue };
        let resolved = engine.check_allowed(std::path::Path::new(path), false);
        if resolved.as_ref().is_ok_and(|p| p.exists()) {
            skipped.push(format!("{path} exists; use export_font to replace it"));
            continue;
        }
        let rev = engine.doc(doc).map(|d| d.rev().0).unwrap_or(0);
        // Through the engine's own entry: the toolsets, the profile,
        // read-only mode and the audit log apply as to a direct call.
        match engine.call(
            actor,
            "export_font",
            json!({ "doc": doc, "base_rev": rev, "format": format, "path": path }),
        ) {
            Ok(_) => out.written.push(path.clone()),
            Err(error) => skipped.push(format!("{path}: {}", error.message)),
        }
    }
    if let Some(path) = &export.html {
        match write_page(engine, doc, path, export.lang, pending, seen, facts) {
            Ok(()) => out.written.push(path.clone()),
            Err(error) => skipped.push(format!("{path}: {}", error.message)),
        }
    }
    if !skipped.is_empty() {
        out.skipped = Some(skipped.join("; "));
    }
    out
}

/// Writes the page of the result to `path`: an allowed `.html` file that
/// does not exist yet, under the toolset of export_font.
fn write_page(
    engine: &Engine,
    doc: &crate::engine::DocHandle,
    path: &str,
    lang: PageLang,
    pending: usize,
    seen: &Seen,
    facts: &PageFacts<'_>,
) -> Result<(), ToolError> {
    let export = crate::registry::find("export_font")
        .is_some_and(|spec| engine.is_toolset_enabled(spec.toolset));
    if !export {
        return Err(ToolError::invalid_argument(
            "the toolset of export_font is disabled on this server",
        ));
    }
    let target = std::path::Path::new(path);
    let html = target
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("html") || e.eq_ignore_ascii_case("htm"));
    if !html {
        return Err(ToolError::invalid_argument("the page must end in .html"));
    }
    let resolved = engine.check_allowed(target, false)?;
    if std::fs::symlink_metadata(&resolved).is_ok() {
        return Err(ToolError::invalid_argument(
            "it exists; remove it or choose another file",
        ));
    }
    let font = Arc::clone(engine.doc(doc)?.font());
    let page = crate::tools::page::render(&crate::tools::page::PageInput {
        font: &font,
        master: seen.master,
        image: &seen.image,
        analysis: &seen.analysis,
        matched: &seen.matched,
        layout: facts.layout,
        stages: facts.stages,
        attention: facts.attention,
        pending,
        engine_ms: facts.engine_ms,
        args: facts.args,
        lang,
    })?;
    forma_store::write_file_atomic(&resolved, page.as_bytes())
        .map_err(|error| ToolError::io(format!("cannot write the page: {error}")))
}

fn font_from_image(
    engine: &mut Engine,
    actor: &Actor,
    args: Value,
) -> Result<ToolOutput, ToolError> {
    let started = Instant::now();
    let call = Mutation::<FontFromImageOpArgs>::parse(&args)?;
    let font = Arc::clone(engine.doc(&call.doc)?.font());
    let planned = plan(engine, &font, &call.op)?;
    let Planned {
        steps,
        label,
        stages,
        attention,
        detail,
        pending,
        seen,
    } = planned;
    let summary = |engine_ms: u64| {
        let (items, total, truncated) = bounded(attention.clone());
        json!({
            "stages": stages, "attention": items, "attention_total": total,
            "attention_truncated": truncated, "engine_ms": engine_ms,
        })
    };
    let edit = Edit {
        tool: FROM_IMAGE.name,
        args: &args,
        doc: &call.doc,
        base_rev: Rev(call.base_rev),
        dry_run: call.dry_run,
        label,
        steps,
    };
    let engine_ms = || u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    let outcome = mutate(engine, actor, edit, |engine, result| {
        let file = write_report(engine, Some(&call.doc), FROM_IMAGE.name, &args, &detail);
        let (items, total, truncated) = bounded(attention.clone());
        Ok(FontFromImageResult {
            mutation: result.shortened(call.op.detail),
            stages: stages.clone(),
            attention: items,
            attention_total: total,
            attention_truncated: truncated,
            export: None,
            engine_ms: engine_ms(),
            report: file,
        })
    });
    match outcome {
        // Committed: export if asked.
        Ok(ToolOutput::Json(mut value)) if value.get("tx").is_some_and(|tx| !tx.is_null()) => {
            if let Some(export) = &call.op.stages.export {
                let facts = PageFacts {
                    stages: &stages,
                    attention: &attention,
                    layout: &call.op.layout,
                    args: &args,
                    engine_ms: engine_ms(),
                };
                let done = export_after(engine, actor, &call.doc, export, pending, &seen, &facts);
                value["export"] = serde_json::to_value(done).unwrap_or(Value::Null);
                value["rev"] = json!(engine.doc(&call.doc)?.rev().0);
            }
            value["engine_ms"] = json!(engine_ms());
            Ok(ToolOutput::Json(value))
        }
        // A dry run answers with the plan: add the summary of the stages.
        Ok(ToolOutput::Json(mut value)) => {
            if let (Some(obj), Value::Object(extra)) = (value.as_object_mut(), summary(engine_ms()))
            {
                for (k, v) in extra {
                    obj.entry(k).or_insert(v);
                }
            }
            Ok(ToolOutput::Json(value))
        }
        // Approval needed: the plan carries the summary too.
        Err(mut error) if error.code == ErrorCode::ApprovalRequired => {
            if let Value::Object(details) = &mut error.details {
                details.insert("summary".into(), summary(engine_ms()));
            }
            Err(error)
        }
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordinals_do_not_make_a_sheet_lowercase() {
        let font = Font::new("Caps", 1000);
        let caps = |extra: &str| vec!["ABCDEFGHI".to_owned(), extra.to_owned()];
        // ª and º are lowercase in Unicode but have no capital: a caps sheet
        // with Spanish ordinals stays unicase.
        assert_eq!(default_profile(&font, &caps("ªº")), "unicase-es");
        assert_eq!(default_profile(&font, &caps("abc")), "latin-es-en");
        assert!(!is_lowercase_letter('ª') && !is_lowercase_letter('º'));
        assert!(is_lowercase_letter('a') && is_lowercase_letter('ñ') && is_lowercase_letter('ß'));
        assert!(!is_lowercase_letter('A') && !is_lowercase_letter('1'));
    }
}
