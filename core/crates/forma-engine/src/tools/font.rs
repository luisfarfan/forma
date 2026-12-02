//! Font-level edits: `font_set_info` and `font_set_vertical_metrics`.

use forma_edit::Command;
use forma_model::{Actor, Embedding, Font, MasterId};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::engine::Engine;
use crate::errors::ToolError;
use crate::registry::{CommandSpec, Effects, OutputKind, ToolOutput, Toolset, schema_of};
use crate::tools::mutate::{Mutation, MutationResult, OpArgs, Translation, run_edit};
use crate::tools::plans::OrPlan;

/// `font_set_info`.
pub(crate) const SET_INFO: CommandSpec = CommandSpec {
    name: "font_set_info",
    title: "Set font info",
    description: concat!(
        "Change the naming, version, license and embedding information of the font in `doc`. \
         Text fields (`copyright`, `designer`, `license`, `license_url`, `vendor_id`, \
         `manufacturer`, `manufacturer_url`, `designer_url`, `description`, `trademark`, \
         `sample_text`): an empty string removes one; at most 16 KiB each. `embedding` is the \
         OS/2 fsType permission, `installable` by default (right for fonts of one's own or \
         OFL). `license_preset` fills the license: `ofl-1.1` (SIL Open Font License text and \
         URL) or `all-rights-reserved` (no license, preview_print); explicit fields win. \
         `units_per_em` changes only the number (outlines are not scaled). Give at least one \
         field.",
        base_rev_note!()
    ),
    toolset: Toolset::Core,
    effects: Effects::WRITE,
    output: OutputKind::Json,
    input_schema: schema_of::<FontSetInfoArgs>,
    output_schema: Some(schema_of::<OrPlan<MutationResult>>),
    handler: font_set_info,
};

/// `font_set_vertical_metrics`.
pub(crate) const SET_VERTICAL_METRICS: CommandSpec = CommandSpec {
    name: "font_set_vertical_metrics",
    title: "Set vertical metrics",
    description: concat!(
        "Change the vertical metrics (`ascender`, `descender`, `x_height`, `cap_height`, in \
         font units) of one master of `doc`: `master` is a master id from document_inspect, \
         the default master when omitted. Give at least one value.",
        base_rev_note!()
    ),
    toolset: Toolset::Core,
    effects: Effects::WRITE,
    output: OutputKind::Json,
    input_schema: schema_of::<FontSetVerticalMetricsArgs>,
    output_schema: Some(schema_of::<OrPlan<MutationResult>>),
    handler: font_set_vertical_metrics,
};

/// Arguments of `font_set_info`.
pub type FontSetInfoArgs = Mutation<FontSetInfoOpArgs>;

/// Arguments of `font_set_info` (inside `edit_batch`, without `doc` and
/// `base_rev`). Give at least one field.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FontSetInfoOpArgs {
    /// The family name; not empty.
    #[serde(default)]
    pub family_name: Option<String>,
    /// The style name, such as `Regular`; not empty.
    #[serde(default)]
    pub style_name: Option<String>,
    /// The major version number.
    #[serde(default)]
    pub version_major: Option<u16>,
    /// The minor version number.
    #[serde(default)]
    pub version_minor: Option<u16>,
    /// The copyright notice; an empty string removes it.
    #[serde(default)]
    pub copyright: Option<String>,
    /// The designer; an empty string removes it.
    #[serde(default)]
    pub designer: Option<String>,
    /// Units per em, from 16 to 16384. Outlines are not scaled.
    #[serde(default)]
    #[schemars(range(min = 16, max = 16384))]
    pub units_per_em: Option<u16>,
    /// The license notice (OpenType name ID 13); an empty string removes it.
    #[serde(default)]
    pub license: Option<String>,
    /// The license URL (name ID 14); an empty string removes it.
    #[serde(default)]
    pub license_url: Option<String>,
    /// The vendor identifier (OS/2 achVendID): 1 to 4 printable ASCII
    /// characters; an empty string removes it.
    #[serde(default)]
    pub vendor_id: Option<String>,
    /// The manufacturer (name ID 8); an empty string removes it.
    #[serde(default)]
    pub manufacturer: Option<String>,
    /// The manufacturer URL (name ID 11); an empty string removes it.
    #[serde(default)]
    pub manufacturer_url: Option<String>,
    /// The designer URL (name ID 12); an empty string removes it.
    #[serde(default)]
    pub designer_url: Option<String>,
    /// A description of the font (name ID 10); an empty string removes it.
    #[serde(default)]
    pub description: Option<String>,
    /// The trademark notice (name ID 7); an empty string removes it.
    #[serde(default)]
    pub trademark: Option<String>,
    /// Sample text (name ID 19); an empty string removes it.
    #[serde(default)]
    pub sample_text: Option<String>,
    /// The embedding permission (OS/2 fsType).
    #[serde(default)]
    pub embedding: Option<Embedding>,
    /// Fills the license fields from a known license; explicit fields win.
    #[serde(default)]
    pub license_preset: Option<LicensePreset>,
}

/// A known license `font_set_info` can fill in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[non_exhaustive]
pub enum LicensePreset {
    /// The SIL Open Font License 1.1: its text (as SIL publishes it at
    /// <https://openfontlicense.org/documents/OFL.txt>, without the copyright
    /// template lines, which belong in `copyright`) as the license, and
    /// <https://openfontlicense.org> as the license URL, as SIL asks in "How
    /// do I apply the OFL to my font?"; embedding installable.
    #[serde(rename = "ofl-1.1")]
    Ofl11,
    /// No license granted: no license text or URL, embedding
    /// `preview_print`.
    #[serde(rename = "all-rights-reserved")]
    AllRightsReserved,
}

/// The text of the SIL Open Font License 1.1 (see `licenses/README.md`).
const OFL_1_1: &str = include_str!("licenses/ofl-1.1.txt");
/// Where SIL publishes the OFL.
const OFL_URL: &str = "https://openfontlicense.org";

impl OpArgs for FontSetInfoOpArgs {
    const DESCRIPTION: &'static str = "Arguments of `font_set_info`: the document, the base revision and at least one font info field to change.";
}

/// Arguments of `font_set_vertical_metrics`.
pub type FontSetVerticalMetricsArgs = Mutation<FontSetVerticalMetricsOpArgs>;

/// Arguments of `font_set_vertical_metrics` (inside `edit_batch`, without
/// `doc` and `base_rev`). Give at least one value.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FontSetVerticalMetricsOpArgs {
    /// The master to change (an id from document_inspect); the default
    /// master when omitted.
    #[serde(default)]
    pub master: Option<MasterId>,
    /// The ascender height.
    #[serde(default)]
    pub ascender: Option<f64>,
    /// The descender depth (negative).
    #[serde(default)]
    pub descender: Option<f64>,
    /// The height of lowercase letters such as `x`.
    #[serde(default)]
    pub x_height: Option<f64>,
    /// The height of capital letters.
    #[serde(default)]
    pub cap_height: Option<f64>,
}

impl OpArgs for FontSetVerticalMetricsOpArgs {
    const DESCRIPTION: &'static str = "Arguments of `font_set_vertical_metrics`: the document, the base revision, the master (the default master when omitted) and at least one vertical metric to change.";
}

/// The commands of `font_set_info`.
///
/// # Errors
///
/// None: the values are checked when the command applies.
pub(crate) fn font_set_info_commands(
    _font: &Font,
    op: FontSetInfoOpArgs,
) -> Result<Translation, ToolError> {
    // What the preset fills: (license, license_url, embedding).
    let (preset_license, preset_url, preset_embedding) = match op.license_preset {
        Some(LicensePreset::Ofl11) => (
            Some(OFL_1_1.to_owned()),
            Some(OFL_URL.to_owned()),
            Some(Embedding::Installable),
        ),
        Some(LicensePreset::AllRightsReserved) => (
            Some(String::new()),
            Some(String::new()),
            Some(Embedding::PreviewPrint),
        ),
        None => (None, None, None),
    };
    let info_given = op.family_name.is_some()
        || op.style_name.is_some()
        || op.version_major.is_some()
        || op.version_minor.is_some()
        || op.copyright.is_some()
        || op.designer.is_some()
        || op.units_per_em.is_some();
    let metadata = Command::SetFontMetadata {
        license: op.license.or(preset_license),
        license_url: op.license_url.or(preset_url),
        vendor_id: op.vendor_id,
        manufacturer: op.manufacturer,
        manufacturer_url: op.manufacturer_url,
        designer_url: op.designer_url,
        description: op.description,
        trademark: op.trademark,
        sample_text: op.sample_text,
        embedding: op.embedding.or(preset_embedding),
    };
    let metadata_given = !matches!(
        &metadata,
        Command::SetFontMetadata {
            license: None,
            license_url: None,
            vendor_id: None,
            manufacturer: None,
            manufacturer_url: None,
            designer_url: None,
            description: None,
            trademark: None,
            sample_text: None,
            embedding: None,
        }
    );
    let mut cmds = Vec::new();
    // With no field at all, the info command reports "nothing to set".
    if info_given || !metadata_given {
        cmds.push(Command::SetFontInfo {
            family_name: op.family_name,
            style_name: op.style_name,
            version_major: op.version_major,
            version_minor: op.version_minor,
            copyright: op.copyright,
            designer: op.designer,
            units_per_em: op.units_per_em,
        });
    }
    if metadata_given {
        cmds.push(metadata);
    }
    Ok(("Set font info".to_owned(), cmds))
}

/// The commands of `font_set_vertical_metrics`.
///
/// # Errors
///
/// None: the values are checked when the command applies.
pub(crate) fn font_set_vertical_metrics_commands(
    _font: &Font,
    op: FontSetVerticalMetricsOpArgs,
) -> Result<Translation, ToolError> {
    let cmd = Command::SetVerticalMetrics {
        master: op.master,
        ascender: op.ascender,
        descender: op.descender,
        x_height: op.x_height,
        cap_height: op.cap_height,
    };
    Ok(("Set vertical metrics".to_owned(), vec![cmd]))
}

fn font_set_info(engine: &mut Engine, actor: &Actor, args: Value) -> Result<ToolOutput, ToolError> {
    run_edit(engine, actor, SET_INFO.name, &args, font_set_info_commands)
}

fn font_set_vertical_metrics(
    engine: &mut Engine,
    actor: &Actor,
    args: Value,
) -> Result<ToolOutput, ToolError> {
    run_edit(
        engine,
        actor,
        SET_VERTICAL_METRICS.name,
        &args,
        font_set_vertical_metrics_commands,
    )
}
