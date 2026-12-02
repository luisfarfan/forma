//! `metrics_fit`: the vertical metrics rule (ADR 0012, spec §4 rules 4 to 6)
//! applied to one master, measured from its outlines.

use std::sync::Arc;

use forma_edit::Command;
use forma_geometry::layer_bbox;
use forma_model::{Actor, Font, MasterId, Rev};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::engine::Engine;
use crate::errors::ToolError;
use crate::registry::{CommandSpec, Effects, OutputKind, ToolOutput, Toolset, schema_of};
use crate::tools::inputs::find_master;
use crate::tools::mutate::{Edit, Mutation, MutationResult, OpArgs, mutate};
use crate::tools::plans::OrPlan;
use crate::tools::steps::Steps;

/// `metrics_fit`.
pub(crate) const SPEC: CommandSpec = CommandSpec {
    name: "metrics_fit",
    title: "Fit vertical metrics",
    description: concat!(
        "Set the ascender and descender of one master of `doc` from its outlines, so that the \
         line height is the same in every app: capitals centered on a line of 125% of the em, \
         grown to cover the tallest letter or digit (accented capitals included) and the \
         deepest descender; a line above 130% is reported as LINE_HEIGHT_LOOSE in `notes`. \
         Symbols do not loosen the line (Windows clipping is measured on export). `master` is \
         a master id from document_inspect, the default master when omitted. `dry_run: true` \
         returns the plan, whose summary has the fitted values.",
        base_rev_note!()
    ),
    toolset: Toolset::Core,
    effects: Effects::WRITE,
    output: OutputKind::Json,
    input_schema: schema_of::<MetricsFitArgs>,
    output_schema: Some(schema_of::<OrPlan<MetricsFitResult>>),
    handler: metrics_fit,
};

/// Arguments of `metrics_fit`.
pub type MetricsFitArgs = Mutation<MetricsFitOpArgs>;

/// Arguments of `metrics_fit` without `doc` and `base_rev`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MetricsFitOpArgs {
    /// The master to fit (an id from document_inspect); the default master
    /// when omitted.
    #[serde(default)]
    pub master: Option<MasterId>,
}

impl OpArgs for MetricsFitOpArgs {
    const DESCRIPTION: &'static str = "Arguments of `metrics_fit`: the document, the base revision and the master (the default master when omitted).";
}

/// The share of the em the line takes when the outlines ask for no more.
const LINE_TARGET: f64 = 1.25;
/// The smallest line, as a share of the em.
const LINE_MIN: f64 = 1.20;
/// Above this share of the em the line is loose.
const LINE_MAX: f64 = 1.30;

/// What `metrics_fit` measured and decided.
#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
pub struct FittedMetrics {
    /// The fitted ascender.
    pub ascender: f64,
    /// The fitted descender (negative).
    pub descender: f64,
    /// `(ascender - descender) / units per em`, to two decimals.
    pub line_height_ratio: f64,
    /// The top of `H` (else `I`, `E`), if one has an outline.
    pub cap_height_measured: Option<f64>,
    /// The top of `x` (else `z`, `v`), if one has an outline.
    pub x_height_measured: Option<f64>,
    /// What decided the values, such as `line height 125%`; a loose line
    /// starts with `LINE_HEIGHT_LOOSE`.
    pub notes: Vec<String>,
}

/// The result of `metrics_fit`.
#[derive(Clone, Debug, Serialize, JsonSchema)]
pub struct MetricsFitResult {
    /// The change.
    #[serde(flatten)]
    pub mutation: MutationResult,
    /// The fitted values.
    #[serde(flatten)]
    pub fitted: FittedMetrics,
}

/// The top of the first of `names` that has an outline.
fn top_of(font: &Font, master: MasterId, names: &[&str]) -> Result<Option<f64>, ToolError> {
    for name in names {
        if let Some(glyph) = font.glyph_by_name(name)
            && let Some(rect) = layer_bbox(font, glyph.id, master)
                .map_err(|error| ToolError::invalid_argument(error.to_string()))?
        {
            return Ok(Some(rect.y1));
        }
    }
    Ok(None)
}

/// Whether the glyph stands for a letter or a digit (accented ones
/// included): only those set the line; symbols such as `|` do not.
fn is_letter_or_digit(unicodes: &[u32]) -> bool {
    unicodes
        .iter()
        .filter_map(|&code| char::from_u32(code))
        .any(char::is_alphanumeric)
}

/// Applies the vertical metrics rule to `master` of `font`. Pure.
///
/// # Errors
///
/// `INVALID_ARGUMENT` when no exported letter or digit has an outline ("no
/// outlines to measure") or an outline cannot be measured.
pub(crate) fn fit_metrics(font: &Font, master: MasterId) -> Result<FittedMetrics, ToolError> {
    let upm = f64::from(font.units_per_em);
    let declared_cap = font
        .masters
        .iter()
        .find(|candidate| candidate.id == master)
        .map(|found| found.metrics.cap_height)
        .ok_or_else(|| ToolError::not_found(format!("not found: master '{master}'")))?;

    // Rule 4: what the letters and digits need above and below.
    let mut need: Option<(f64, f64)> = None;
    for glyph in font.glyphs.values() {
        if !glyph.is_exported() || !is_letter_or_digit(&glyph.unicodes) {
            continue;
        }
        let rect = layer_bbox(font, glyph.id, master)
            .map_err(|error| ToolError::invalid_argument(error.to_string()))?;
        if let Some(rect) = rect {
            need = Some(match need {
                Some((low, high)) => (low.min(rect.y0), high.max(rect.y1)),
                None => (rect.y0, rect.y1),
            });
        }
    }
    let (need_down, need_up) = need.ok_or_else(|| {
        ToolError::invalid_argument("no outlines to measure: draw or trace letters or digits first")
    })?;

    let cap_height_measured = top_of(font, master, &["H", "I", "E"])?;
    let x_height_measured = top_of(font, master, &["x", "z", "v"])?;
    let cap = cap_height_measured.unwrap_or(declared_cap);
    let mut notes = Vec::new();

    // Rule 6: capitals centered on a line of LINE_TARGET em.
    let margin = ((LINE_TARGET * upm - cap) / 2.0).max(0.0);
    let mut ascender = cap + margin;
    let mut descender = -margin;
    // Rule 4: grow to cover the letters.
    if need_up > ascender {
        ascender = need_up;
        notes.push(format!(
            "ascender grown to the tallest letter ({need_up:.0})"
        ));
    }
    if need_down < descender {
        descender = need_down;
        notes.push(format!(
            "descender grown to the deepest letter ({need_down:.0})"
        ));
    }
    // Rule 5: never tighter than LINE_MIN em.
    let short = LINE_MIN * upm - (ascender - descender);
    if short > 0.0 {
        ascender += short / 2.0;
        descender -= short / 2.0;
    }
    // Whole units, outward so that nothing measured falls outside.
    let ascender = ascender.ceil();
    let descender = descender.floor();
    let ratio = (ascender - descender) / upm;
    let line_height_ratio = (ratio * 100.0).round() / 100.0;
    if ratio > LINE_MAX + 1e-9 {
        notes.push(format!(
            "LINE_HEIGHT_LOOSE: the outlines need a line of {:.0}% of the em (more than {:.0}%)",
            ratio * 100.0,
            LINE_MAX * 100.0
        ));
    } else {
        notes.push(format!("line height {:.0}%", ratio * 100.0));
    }
    Ok(FittedMetrics {
        ascender,
        descender,
        line_height_ratio,
        cap_height_measured,
        x_height_measured,
        notes,
    })
}

fn metrics_fit(engine: &mut Engine, actor: &Actor, args: Value) -> Result<ToolOutput, ToolError> {
    let call = Mutation::<MetricsFitOpArgs>::parse(&args)?;
    let font = Arc::clone(engine.doc(&call.doc)?.font());
    let master = find_master(&font, call.op.master)?;
    let fitted = fit_metrics(&font, master)?;
    let label = format!(
        "Fit vertical metrics: ascender {}, descender {}",
        fitted.ascender, fitted.descender
    );
    let steps = Steps::of(
        &font,
        vec![Command::SetVerticalMetrics {
            master: Some(master),
            ascender: Some(fitted.ascender),
            descender: Some(fitted.descender),
            x_height: None,
            cap_height: None,
        }],
    )?;
    let edit = Edit {
        tool: SPEC.name,
        args: &args,
        doc: &call.doc,
        base_rev: Rev(call.base_rev),
        dry_run: call.dry_run,
        label,
        steps,
    };
    mutate(engine, actor, edit, |_engine, mutation| {
        Ok(MetricsFitResult { mutation, fitted })
    })
}
