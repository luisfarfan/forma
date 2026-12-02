//! The command registry: every editor operation declared once, as a
//! [`CommandSpec`], in the order the facades expose them.
//!
//! The MCP server, the CLI, the UI and the in-app agent are all generated
//! from [`registry`]; none of them holds business logic of its own.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use forma_model::Actor;

use crate::engine::Engine;
use crate::errors::ToolError;
use crate::tools::{
    anchors, capabilities, charset, components, document, edit_batch, export, features, font,
    geometry, glyphs, history, kerning, metrics, metrics_fit, outlines, pipeline, plans, preview,
    quality, shape, sheet, stroke, synth, trace,
};

/// A group of related tools that a facade can enable or disable together.
/// Serialized in `snake_case` (for example `"core"`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Toolset {
    /// Capabilities, document lifecycle, font-level edits, batches and plans.
    Core,
    /// Glyph listing, reading and editing.
    Glyphs,
    /// Geometry checks and fixes.
    Geometry,
    /// Advance widths and side bearings.
    Spacing,
    /// Validation.
    Quality,
    /// Export to binary and interchange formats.
    Export,
    /// Rendered previews.
    Preview,
    /// History, undo/redo, revert, restore and diff.
    History,
    /// Components: setting, composing and decomposing.
    Components,
    /// Kerning: reading, setting, computing and checking groups and pairs.
    Kerning,
    /// Image tracing: inspecting images, tracing glyphs, comparing and
    /// measuring style.
    Trace,
    /// Style synthesis: measuring a font's style and making the glyphs it
    /// lacks in that style.
    Synthesis,
    /// OpenType feature code: reading, setting and generating it.
    Features,
}

impl Toolset {
    /// Every toolset, in the order the registry introduces them.
    pub const ALL: [Toolset; 13] = [
        Self::Core,
        Self::Glyphs,
        Self::Geometry,
        Self::Spacing,
        Self::Quality,
        Self::Export,
        Self::Preview,
        Self::History,
        Self::Components,
        Self::Kerning,
        Self::Trace,
        Self::Synthesis,
        Self::Features,
    ];

    /// The serialized name, such as `"core"`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Core => "core",
            Self::Glyphs => "glyphs",
            Self::Geometry => "geometry",
            Self::Spacing => "spacing",
            Self::Quality => "quality",
            Self::Export => "export",
            Self::Preview => "preview",
            Self::History => "history",
            Self::Components => "components",
            Self::Kerning => "kerning",
            Self::Trace => "trace",
            Self::Synthesis => "synthesis",
            Self::Features => "features",
        }
    }
}

/// What calling a tool may do; the facades derive their annotations (MCP
/// `readOnlyHint`, `destructiveHint`, `idempotentHint`) from it. These are
/// hints for clients: the engine enforces read-only mode itself, and
/// approvals by measuring each call (see `tools::plans`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Effects {
    /// The tool never changes a document or a file.
    pub read_only: bool,
    /// The tool can remove or overwrite data; it needs an approved plan.
    pub destructive: bool,
    /// Repeating the same call has no further effect.
    pub idempotent: bool,
}

impl Effects {
    /// A read-only (and therefore idempotent) tool.
    pub const READ: Effects = Effects {
        read_only: true,
        destructive: false,
        idempotent: true,
    };
    /// A tool that makes local, undoable changes.
    pub const WRITE: Effects = Effects {
        read_only: false,
        destructive: false,
        idempotent: false,
    };
    /// A tool that removes or overwrites data.
    pub const DESTRUCTIVE: Effects = Effects {
        read_only: false,
        destructive: true,
        idempotent: false,
    };
}

/// The kind of result a tool produces.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OutputKind {
    /// Structured JSON ([`ToolOutput::Json`]).
    Json,
    /// An image plus a JSON summary ([`ToolOutput::Image`]); a tool of this
    /// kind may still answer with JSON for a non-image format such as SVG.
    Image,
}

/// The result of a successful tool call.
#[derive(Clone, Debug, PartialEq)]
pub enum ToolOutput {
    /// Structured JSON.
    Json(Value),
    /// A PNG image with a short JSON summary of what it shows.
    Image {
        /// The PNG bytes.
        png: Vec<u8>,
        /// A summary such as `{ "rev": 3, "glyph": "a", "size": 512 }`.
        summary: Value,
    },
}

/// The handler of a tool: runs the call against the engine on behalf of an
/// actor, with the raw JSON arguments (never `null`; an absent argument
/// object arrives as `{}`).
pub type Handler = fn(&mut Engine, &Actor, Value) -> Result<ToolOutput, ToolError>;

/// The declaration of one editor operation.
#[derive(Clone, Copy, Debug)]
pub struct CommandSpec {
    /// The tool name: `snake_case`, at most 40 characters, stable.
    pub name: &'static str,
    /// A short human title, such as `"Create document"`.
    pub title: &'static str,
    /// What the tool does, for humans and agents (at most 1000 characters).
    pub description: &'static str,
    /// The toolset the tool belongs to.
    pub toolset: Toolset,
    /// What calling the tool may do.
    pub effects: Effects,
    /// The kind of result.
    pub output: OutputKind,
    /// The JSON Schema (2020-12) of the arguments; its root is an object.
    pub input_schema: fn() -> Value,
    /// The JSON Schema of the JSON result; `None` for image tools.
    pub output_schema: Option<fn() -> Value>,
    /// Runs the tool.
    pub handler: Handler,
}

/// Every command, in the exact registration order of the public API.
static REGISTRY: [CommandSpec; 62] = [
    // core
    capabilities::SPEC,
    document::CREATE,
    document::OPEN,
    document::SAVE,
    document::CLOSE,
    document::LIST,
    document::INSPECT,
    font::SET_INFO,
    font::SET_VERTICAL_METRICS,
    edit_batch::SPEC,
    plans::COMMIT,
    plans::DISCARD,
    // glyphs
    glyphs::LIST,
    glyphs::GET,
    glyphs::CREATE,
    glyphs::UPDATE,
    glyphs::DELETE,
    outlines::SET_OUTLINE,
    outlines::CONTOUR_EDIT,
    outlines::NODES_EDIT,
    // geometry
    geometry::CHECK,
    geometry::FIX,
    // spacing
    metrics::GET,
    metrics::SET,
    // quality
    quality::VALIDATE,
    // export
    export::EXPORT_FONT,
    // preview
    preview::GLYPH,
    preview::TEXT,
    preview::COMPARE,
    // history
    history::LIST,
    history::UNDO,
    history::REDO,
    history::REVERT,
    history::RESTORE,
    history::DIFF,
    // components and geometry (Hito 2)
    components::SET,
    components::COMPOSE,
    components::DECOMPOSE,
    stroke::SPEC,
    geometry::REMOVE_OVERLAP,
    // spacing, kerning and character set (Hito 2)
    metrics::AUTO,
    kerning::GET,
    kerning::SET,
    kerning::AUTO,
    kerning::CHECK,
    charset::CHECK,
    // image tracing and style measurement (Hito 2)
    trace::INSPECT,
    trace::TRACE,
    trace::COMPARE,
    trace::MEASURE,
    // contact sheets and review (Hito 2.5)
    sheet::SHEET,
    glyphs::REVIEW,
    pipeline::FROM_IMAGE,
    // style synthesis (Hito 2.5)
    synth::STYLE_EXTRACT,
    synth::SYNTHESIZE,
    // production fonts (Hito 2.6)
    metrics_fit::SPEC,
    // anchors, features and shaping (Hito 3)
    anchors::SET,
    anchors::AUTO,
    features::GET,
    features::SET,
    features::GENERATE,
    shape::SPEC,
];

/// The tools of the `image-font` profile, in registry order: what turning
/// an image of an alphabet into a font needs, with the granular editing
/// tools for corrections. Names not registered (yet) are ignored.
const IMAGE_FONT: &[&str] = &[
    "forma_capabilities",
    "document_create",
    "document_open",
    "document_save",
    "document_close",
    "document_list",
    "plan_commit",
    "plan_discard",
    "glyph_list",
    "glyph_get",
    "glyph_set_outline",
    "contour_edit",
    "nodes_edit",
    "validate",
    "export_font",
    "preview_glyph",
    "preview_text",
    "history_list",
    "history_undo",
    "history_redo",
    "image_inspect",
    "image_trace",
    "preview_sheet",
    "glyph_review",
    "font_from_image",
    "glyph_synthesize",
];

/// The tool profiles: a name and the tools it serves.
pub const PROFILES: [(&str, &[&str]); 1] = [("image-font", IMAGE_FONT)];

/// The tools of the profile `name`, or `None` for an unknown profile.
#[must_use]
pub fn profile(name: &str) -> Option<&'static [&'static str]> {
    PROFILES
        .iter()
        .find(|(profile, _)| *profile == name)
        .map(|(_, tools)| *tools)
}

/// Every command, in the exact registration order of the public API.
#[must_use]
pub fn registry() -> &'static [CommandSpec] {
    &REGISTRY
}

/// The command named `name`, if there is one.
#[must_use]
pub fn find(name: &str) -> Option<&'static CommandSpec> {
    REGISTRY.iter().find(|spec| spec.name == name)
}

/// The JSON Schema (2020-12) of `T`, without the `$schema` key.
#[must_use]
pub fn schema_of<T: JsonSchema>() -> Value {
    let mut schema = schemars::schema_for!(T).to_value();
    if let Some(object) = schema.as_object_mut() {
        object.remove("$schema");
    }
    schema
}

/// `{"type": "object"}`: a schema that accepts any object (no registered
/// tool uses it; every one declares its arguments).
#[must_use]
pub fn any_object_schema() -> Value {
    serde_json::json!({ "type": "object" })
}
