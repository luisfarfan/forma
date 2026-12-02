//! The font document.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use thiserror::Error;

use crate::component::check_components;
use crate::glyph::{
    Anchor, Glyph, MAX_ANCHOR_COORDINATE, MAX_ANCHORS_PER_LAYER, is_valid_anchor_name,
    is_valid_glyph_name,
};
use crate::ids::{FontId, GlyphId, KerningGroupId, MasterId};
use crate::kerning::{KernSide, Kerning};

/// The smallest `units_per_em` allowed by OpenType.
pub const MIN_UNITS_PER_EM: u16 = 16;
/// The largest `units_per_em` allowed by OpenType.
pub const MAX_UNITS_PER_EM: u16 = 16384;

/// A violation of a data model rule, or text that is not a valid model value.
///
/// Not `Eq`: [`ModelError::InvalidKerningValue`] carries the offending
/// number, which may be NaN.
#[derive(Debug, Clone, PartialEq, Error)]
#[non_exhaustive]
pub enum ModelError {
    /// `units_per_em` is outside the OpenType range.
    #[error(
        "units per em {0} is outside the OpenType range {MIN_UNITS_PER_EM}..={MAX_UNITS_PER_EM}"
    )]
    UnitsPerEmOutOfRange(u16),
    /// The font has no masters.
    #[error("the font has no masters")]
    NoMasters,
    /// Two masters share an identifier.
    #[error("master id {0} is used by more than one master")]
    DuplicateMasterId(MasterId),
    /// A glyph is stored under a key that is not its own identifier.
    #[error("the glyph with id {id} is stored under key {key}")]
    GlyphKeyMismatch {
        /// The key in the glyph map.
        key: GlyphId,
        /// The identifier inside the glyph.
        id: GlyphId,
    },
    /// A glyph name breaks the naming rules.
    #[error("glyph {glyph} has the invalid name {name:?}")]
    InvalidGlyphName {
        /// The offending glyph.
        glyph: GlyphId,
        /// Its name.
        name: String,
    },
    /// Two glyphs share a name.
    #[error("glyphs {first} and {second} have the same name {name:?}")]
    DuplicateGlyphName {
        /// The shared name.
        name: String,
        /// The glyph encountered first.
        first: GlyphId,
        /// The glyph encountered second.
        second: GlyphId,
    },
    /// The glyph order lists the same glyph more than once.
    #[error("glyph {0} appears more than once in the glyph order")]
    DuplicateInGlyphOrder(GlyphId),
    /// The glyph order lists a glyph that does not exist.
    #[error("the glyph order lists glyph {0}, which does not exist")]
    GlyphOrderUnknownGlyph(GlyphId),
    /// A glyph is missing from the glyph order.
    #[error("glyph {0} is missing from the glyph order")]
    GlyphMissingFromOrder(GlyphId),
    /// A code point is assigned more than once.
    #[error("code point U+{codepoint:04X} is assigned to both glyph {first} and glyph {second}")]
    DuplicateUnicode {
        /// The code point.
        codepoint: u32,
        /// The glyph that was assigned it first (may equal `second`).
        first: GlyphId,
        /// The glyph that was assigned it again.
        second: GlyphId,
    },
    /// A glyph has a layer for a master the font does not have.
    #[error("glyph {glyph} has a layer for the unknown master {master}")]
    UnknownMaster {
        /// The glyph with the stray layer.
        glyph: GlyphId,
        /// The missing master.
        master: MasterId,
    },
    /// An anchor has an invalid name or a coordinate that is not finite or
    /// is farther than [`MAX_ANCHOR_COORDINATE`] from the origin.
    #[error("glyph {glyph} has the invalid anchor {name:?} in master {master}")]
    InvalidAnchor {
        /// The glyph.
        glyph: GlyphId,
        /// The master of the layer.
        master: MasterId,
        /// The anchor name.
        name: String,
    },
    /// Two anchors of one layer share a name.
    #[error("glyph {glyph} has more than one anchor {name:?} in master {master}")]
    DuplicateAnchor {
        /// The glyph.
        glyph: GlyphId,
        /// The master of the layer.
        master: MasterId,
        /// The shared name.
        name: String,
    },
    /// A layer has more than [`MAX_ANCHORS_PER_LAYER`] anchors.
    #[error("glyph {glyph} has more than {MAX_ANCHORS_PER_LAYER} anchors in master {master}")]
    TooManyAnchors {
        /// The glyph.
        glyph: GlyphId,
        /// The master of the layer.
        master: MasterId,
    },
    /// The feature code is longer than [`MAX_FEATURE_CODE_BYTES`] bytes.
    #[error("the feature code is {0} bytes long, more than the {MAX_FEATURE_CODE_BYTES} allowed")]
    FeatureCodeTooLong(usize),
    /// Text is not a valid actor.
    #[error("invalid actor {0:?}: expected \"user\", \"cli\" or \"agent:<name>\"")]
    InvalidActor(String),
    /// Text is not a valid entity key.
    #[error("invalid entity key {0:?}")]
    InvalidEntityKey(String),
    /// Text is not a valid kerning reference.
    #[error("invalid kerning reference {0:?}: expected \"g.<glyph uuid>\" or \"k.<group uuid>\"")]
    InvalidKernRef(String),
    /// A component refers to a glyph that does not exist.
    #[error("glyph {glyph:?} has a component of the unknown glyph {base}")]
    UnknownComponentBase {
        /// The name of the glyph with the component.
        glyph: String,
        /// The missing base glyph.
        base: GlyphId,
    },
    /// A component refers to a glyph that has no layer in the component's
    /// master.
    #[error(
        "glyph {glyph:?} has a component of {base:?} in master {master}, where {base:?} has no layer"
    )]
    ComponentMissingLayer {
        /// The name of the glyph with the component.
        glyph: String,
        /// The name of the base glyph.
        base: String,
        /// The master of the component.
        master: MasterId,
    },
    /// Following components from a glyph leads back to it.
    #[error("the components of glyph {glyph:?} lead back to it (a component cycle)")]
    ComponentCycle {
        /// The name of a glyph on the cycle.
        glyph: String,
    },
    /// A component transform is not finite or is singular.
    #[error(
        "glyph {glyph:?} has a component transform that is not finite or is singular \
         (|determinant| < 1e-6)"
    )]
    InvalidTransform {
        /// The name of the glyph with the component.
        glyph: String,
    },
    /// Kerning pairs are stored for a master the font does not have.
    #[error("kerning pairs are stored for the unknown master {0}")]
    KerningUnknownMaster(MasterId),
    /// A master is stored with an empty map of kerning pairs: a master
    /// without pairs has no entry, so that kerning has a single form.
    #[error(
        "master {0} is stored with an empty list of kerning pairs; a master without pairs has \
         no entry"
    )]
    EmptyKerningMaster(MasterId),
    /// A kerning group lists a glyph that does not exist.
    #[error("the {side}-side kerning group {group:?} lists the unknown glyph {glyph}")]
    KerningGroupUnknownGlyph {
        /// The group name.
        group: String,
        /// The side of the group.
        side: KernSide,
        /// The missing glyph.
        glyph: GlyphId,
    },
    /// A kerning pair refers to a glyph that does not exist.
    #[error("kerning pair {pair} of master {master} refers to the unknown glyph {glyph}")]
    KerningUnknownGlyph {
        /// The master of the pair.
        master: MasterId,
        /// The pair, as `<first>/<second>`: each side the name of its glyph,
        /// `@` and the name of its group, or its reference text when it does
        /// not resolve.
        pair: String,
        /// The missing glyph.
        glyph: GlyphId,
    },
    /// A kerning pair refers to a group that does not exist.
    #[error("kerning pair {pair} of master {master} refers to the unknown kerning group {group}")]
    KerningUnknownGroup {
        /// The master of the pair.
        master: MasterId,
        /// The pair, named as in [`ModelError::KerningUnknownGlyph`].
        pair: String,
        /// The missing group.
        group: KerningGroupId,
    },
    /// A kerning group is used on the other side of a pair than its own.
    #[error(
        "kerning pair {pair} of master {master} uses kerning group {group:?} on the wrong side"
    )]
    KerningGroupWrongSide {
        /// The master of the pair.
        master: MasterId,
        /// The pair, named as in [`ModelError::KerningUnknownGlyph`].
        pair: String,
        /// The group name.
        group: String,
    },
    /// A glyph is listed more than once in the groups of one side.
    #[error(
        "glyph {glyph:?} is listed in the {side}-side kerning group {group:?} and again in \
         {again_in:?}; a glyph belongs to at most one group per side"
    )]
    GlyphInTwoGroups {
        /// The glyph name.
        glyph: String,
        /// The side of the groups.
        side: KernSide,
        /// The group that lists the glyph first (in group id order).
        group: String,
        /// The group that lists it again (the same group if it lists the
        /// glyph twice).
        again_in: String,
    },
    /// A kerning group name breaks the naming rules (those of glyph names).
    #[error("invalid kerning group name {0:?}: group names follow the glyph name rules")]
    InvalidGroupName(String),
    /// Two kerning groups of one side share a name.
    #[error("two {side}-side kerning groups are named {name:?}")]
    DuplicateGroupName {
        /// The side of the groups.
        side: KernSide,
        /// The shared name.
        name: String,
    },
    /// A kerning value is not finite, is 0 or exceeds twice the units per
    /// em in absolute value.
    #[error(
        "invalid value {value} of kerning pair {pair} in master {master}: it must be finite, \
         not 0, and at most twice the units per em in absolute value"
    )]
    InvalidKerningValue {
        /// The master of the pair.
        master: MasterId,
        /// The pair, named as in [`ModelError::KerningUnknownGlyph`].
        pair: String,
        /// The offending value.
        value: f64,
    },
    /// A kerning group is stored under a key that is not its own identifier.
    #[error("the kerning group with id {id} is stored under key {key}")]
    GroupKeyMismatch {
        /// The key in the group map.
        key: KerningGroupId,
        /// The identifier inside the group.
        id: KerningGroupId,
    },
}

/// Font-level naming and version information.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FontInfo {
    /// The family name.
    pub family_name: String,
    /// The style name, such as `Regular`.
    pub style_name: String,
    /// Major version number.
    pub version_major: u16,
    /// Minor version number.
    pub version_minor: u16,
    /// Copyright notice.
    pub copyright: Option<String>,
    /// Designer name.
    pub designer: Option<String>,
    /// The license notice (`name` ID 13). Text, never instructions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub license: Option<String>,
    /// Where the license is published (`name` ID 14).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub license_url: Option<String>,
    /// The four-character vendor identifier (`OS/2.achVendID`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vendor_id: Option<String>,
    /// Manufacturer name (`name` ID 8).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manufacturer: Option<String>,
    /// Manufacturer URL (`name` ID 11).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manufacturer_url: Option<String>,
    /// Designer URL (`name` ID 12).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub designer_url: Option<String>,
    /// Description (`name` ID 10).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Trademark notice (`name` ID 7).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trademark: Option<String>,
    /// Sample text (`name` ID 19).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sample_text: Option<String>,
    /// What the license lets others do with the font file when they embed
    /// it (`OS/2.fsType`); installable when absent.
    #[serde(default, skip_serializing_if = "Embedding::is_installable")]
    pub embedding: Embedding,
}

/// Embedding permissions of the font file (`OS/2.fsType`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Embedding {
    /// Installable embedding (`fsType` 0): no restriction, the right value
    /// for fonts of one's own or under the SIL Open Font License.
    #[default]
    Installable,
    /// Editable embedding (`fsType` 8).
    Editable,
    /// Preview and print embedding (`fsType` 4).
    PreviewPrint,
    /// Restricted license embedding (`fsType` 2).
    Restricted,
}

impl Embedding {
    /// The `OS/2.fsType` value.
    #[must_use]
    pub fn fs_type(self) -> u16 {
        match self {
            Embedding::Installable => 0,
            Embedding::Editable => 8,
            Embedding::PreviewPrint => 4,
            Embedding::Restricted => 2,
        }
    }

    // `&self` is what `skip_serializing_if` passes.
    #[allow(clippy::trivially_copy_pass_by_ref)]
    fn is_installable(&self) -> bool {
        *self == Embedding::Installable
    }
}

/// Vertical metrics of a master, in font units.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct VerticalMetrics {
    /// Ascender height (positive).
    pub ascender: f64,
    /// Descender depth (negative).
    pub descender: f64,
    /// Height of lowercase letters such as `x`.
    pub x_height: f64,
    /// Height of capital letters.
    pub cap_height: f64,
}

/// One master (design) of the font.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Master {
    /// Stable identifier of the master.
    pub id: MasterId,
    /// The master name, such as `Regular`.
    pub name: String,
    /// The vertical metrics of the master.
    pub metrics: VerticalMetrics,
}

/// The largest feature code allowed, in bytes.
pub const MAX_FEATURE_CODE_BYTES: usize = 256 * 1024;

/// The OpenType features of a font.
///
/// The exported features are the automatic ones (generated from glyph names
/// when `automatic` is on) followed by `code`, written by hand in the Adobe
/// feature file syntax; a feature `code` declares replaces the automatic one
/// with the same tag. `code` is data, never instructions.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Features {
    /// Feature code written by hand (Adobe feature file syntax); empty by
    /// default.
    #[serde(default)]
    pub code: String,
    /// Whether features are generated from glyph names (`.ss01`, `f_i`...);
    /// on by default.
    #[serde(default = "default_true")]
    pub automatic: bool,
}

/// The serde default of [`Features::automatic`].
fn default_true() -> bool {
    true
}

impl Default for Features {
    fn default() -> Self {
        Features {
            code: String::new(),
            automatic: true,
        }
    }
}

impl Features {
    /// Whether these are the default features: no code, automatic on.
    #[must_use]
    pub fn is_default(&self) -> bool {
        *self == Features::default()
    }
}

/// A font document.
///
/// Glyphs live behind [`Arc`]s so that cloning a font is cheap and revisions of
/// a document share every glyph that did not change; use [`Arc::make_mut`] to
/// edit them copy-on-write.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Font {
    /// Stable identifier of the document.
    pub id: FontId,
    /// Naming and version information.
    pub info: FontInfo,
    /// Units per em, within `16..=16384`.
    pub units_per_em: u16,
    /// The masters; the first one is the default master.
    pub masters: Vec<Master>,
    /// All glyphs, keyed by their identifier.
    pub glyphs: Arc<BTreeMap<GlyphId, Arc<Glyph>>>,
    /// The glyph order: every glyph exactly once.
    pub glyph_order: Vec<GlyphId>,
    /// The kerning groups and pairs; omitted when there are none.
    #[serde(default, skip_serializing_if = "Kerning::is_empty")]
    pub kerning: Kerning,
    /// The OpenType feature code and whether features are generated from
    /// glyph names; omitted when it is the default (no code, automatic).
    #[serde(default, skip_serializing_if = "Features::is_default")]
    pub features: Features,
    /// Free-form data that the model does not interpret but must preserve.
    pub lib: Map<String, Value>,
}

impl Font {
    /// Creates a font with one `Regular` master, no glyphs and no kerning.
    ///
    /// The vertical metrics are proportional to `units_per_em`: ascender 80%,
    /// descender -20%, x-height 50% and cap height 70% of it (800, -200, 500
    /// and 700 for 1000 units per em), without rounding. The style name is
    /// `Regular` and the version is 1.0.
    #[must_use]
    pub fn new(family: &str, units_per_em: u16) -> Font {
        // Multiply first, then divide once, so each value is the correctly
        // rounded result of the exact proportion (2048 -> 1638.4, not 1638.4000000000001).
        let upm = f64::from(units_per_em);
        let metrics = VerticalMetrics {
            ascender: upm * 4.0 / 5.0,
            descender: -upm / 5.0,
            x_height: upm / 2.0,
            cap_height: upm * 7.0 / 10.0,
        };
        Font {
            features: crate::Features::default(),
            id: FontId::new(),
            info: FontInfo {
                family_name: family.to_owned(),
                style_name: "Regular".to_owned(),
                version_major: 1,
                version_minor: 0,
                copyright: None,
                designer: None,
                license: None,
                license_url: None,
                vendor_id: None,
                manufacturer: None,
                manufacturer_url: None,
                designer_url: None,
                description: None,
                trademark: None,
                sample_text: None,
                embedding: Embedding::Installable,
            },
            units_per_em,
            masters: vec![Master {
                id: MasterId::new(),
                name: "Regular".to_owned(),
                metrics,
            }],
            glyphs: Arc::new(BTreeMap::new()),
            glyph_order: Vec::new(),
            kerning: Kerning::default(),
            lib: Map::new(),
        }
    }

    /// Finds a glyph by name.
    #[must_use]
    pub fn glyph_by_name(&self, name: &str) -> Option<&Arc<Glyph>> {
        self.glyphs.values().find(|glyph| glyph.name == name)
    }

    /// The glyphs that use `base` as a component in some master, each once,
    /// in glyph order (then, in an invalid font, any glyph the order does
    /// not list, by id).
    #[must_use]
    pub fn components_using(&self, base: GlyphId) -> Vec<GlyphId> {
        let mut seen = HashSet::new();
        self.glyph_order
            .iter()
            .chain(self.glyphs.keys())
            .filter(|id| seen.insert(**id))
            .filter(|id| {
                self.glyphs
                    .get(id)
                    .is_some_and(|glyph| glyph.uses_component(base))
            })
            .copied()
            .collect()
    }

    /// The default master, which is the first one.
    ///
    /// # Panics
    ///
    /// Panics if the font has no masters, which [`Font::validate_invariants`]
    /// rejects.
    #[must_use]
    pub fn default_master(&self) -> &Master {
        &self.masters[0]
    }

    /// Checks the rules every well-formed font obeys, reporting the first
    /// violation found:
    ///
    /// - `units_per_em` is within the OpenType range `16..=16384`;
    /// - there is at least one master, and master ids are unique;
    /// - each glyph is stored under its own id, has a valid, unique name and
    ///   only layers for existing masters;
    /// - no code point is assigned more than once;
    /// - the glyph order lists exactly the glyphs of the font, each once;
    /// - every component refers to an existing glyph that has a layer in the
    ///   component's master, through a finite transform with
    ///   `|determinant| ≥ 1e-6`, and following components never leads back to
    ///   the same glyph (in any master);
    /// - every kerning group is stored under its own id, has a name that
    ///   follows the glyph name rules and is unique on its side, and lists
    ///   existing glyphs; no glyph is listed twice in the groups of one side;
    /// - kerning pairs are stored for existing masters (a master without
    ///   pairs has no entry, not an empty one), refer to existing
    ///   glyphs and to groups of the right side (first-side groups as
    ///   `first`, second-side groups as `second`), and have a finite, non-zero
    ///   value of at most twice the units per em in absolute value (a value of
    ///   0 is no pair: it is not stored).
    ///
    /// # Errors
    ///
    /// Returns the [`ModelError`] describing the first violated rule.
    pub fn validate_invariants(&self) -> Result<(), ModelError> {
        if !(MIN_UNITS_PER_EM..=MAX_UNITS_PER_EM).contains(&self.units_per_em) {
            return Err(ModelError::UnitsPerEmOutOfRange(self.units_per_em));
        }

        if self.masters.is_empty() {
            return Err(ModelError::NoMasters);
        }
        let mut master_ids = HashSet::new();
        for master in &self.masters {
            if !master_ids.insert(master.id) {
                return Err(ModelError::DuplicateMasterId(master.id));
            }
        }

        let mut names: HashMap<&str, GlyphId> = HashMap::new();
        let mut codepoints: HashMap<u32, GlyphId> = HashMap::new();
        for (&key, glyph) in self.glyphs.iter() {
            if key != glyph.id {
                return Err(ModelError::GlyphKeyMismatch { key, id: glyph.id });
            }
            if !is_valid_glyph_name(&glyph.name) {
                return Err(ModelError::InvalidGlyphName {
                    glyph: glyph.id,
                    name: glyph.name.clone(),
                });
            }
            if let Some(first) = names.insert(&glyph.name, glyph.id) {
                return Err(ModelError::DuplicateGlyphName {
                    name: glyph.name.clone(),
                    first,
                    second: glyph.id,
                });
            }
            for &codepoint in &glyph.unicodes {
                if let Some(first) = codepoints.insert(codepoint, glyph.id) {
                    return Err(ModelError::DuplicateUnicode {
                        codepoint,
                        first,
                        second: glyph.id,
                    });
                }
            }
            for (&master, layer) in &glyph.layers {
                if !master_ids.contains(&master) {
                    return Err(ModelError::UnknownMaster {
                        glyph: glyph.id,
                        master,
                    });
                }
                check_anchors(glyph.id, master, &layer.anchors)?;
            }
        }

        let mut listed = HashSet::new();
        for &id in &self.glyph_order {
            if !self.glyphs.contains_key(&id) {
                return Err(ModelError::GlyphOrderUnknownGlyph(id));
            }
            if !listed.insert(id) {
                return Err(ModelError::DuplicateInGlyphOrder(id));
            }
        }
        for &id in self.glyphs.keys() {
            if !listed.contains(&id) {
                return Err(ModelError::GlyphMissingFromOrder(id));
            }
        }

        if self.features.code.len() > MAX_FEATURE_CODE_BYTES {
            return Err(ModelError::FeatureCodeTooLong(self.features.code.len()));
        }

        check_components(self)?;
        self.kerning.check(self)
    }
}

/// Checks the anchors of one layer: at most [`MAX_ANCHORS_PER_LAYER`], valid
/// unique names, finite coordinates within [`MAX_ANCHOR_COORDINATE`].
fn check_anchors(glyph: GlyphId, master: MasterId, anchors: &[Anchor]) -> Result<(), ModelError> {
    if anchors.len() > MAX_ANCHORS_PER_LAYER {
        return Err(ModelError::TooManyAnchors { glyph, master });
    }
    let mut seen = HashSet::new();
    for anchor in anchors {
        let near = |v: f64| v.is_finite() && v.abs() <= MAX_ANCHOR_COORDINATE;
        if !is_valid_anchor_name(&anchor.name) || !near(anchor.x) || !near(anchor.y) {
            return Err(ModelError::InvalidAnchor {
                glyph,
                master,
                name: anchor.name.clone(),
            });
        }
        if !seen.insert(anchor.name.as_str()) {
            return Err(ModelError::DuplicateAnchor {
                glyph,
                master,
                name: anchor.name.clone(),
            });
        }
    }
    Ok(())
}
