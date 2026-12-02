//! Shaping a compiled font with harfrust (ADR 0013).

use std::str::FromStr;

use harfrust::{Buffer, Feature, Language, Script, ShapeOptions, ShaperFont};
use read_fonts::types::GlyphId16;
use read_fonts::{FontRef, TableProvider};

use crate::RenderError;

/// The most characters `shape_binary` shapes.
pub const MAX_SHAPE_CHARS: usize = 1024;

/// The most feature settings `shape_binary` takes.
pub const MAX_SHAPE_FEATURES: usize = 32;

/// A glyph placed by the shaper, in font units.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShapedGlyph {
    /// The glyph name, from the font's `post` table (`gidN` without one).
    pub glyph: String,
    /// The index of the first byte of the text the glyph comes from.
    pub cluster: u32,
    /// How far the pen moves after the glyph.
    pub x_advance: i32,
    /// The horizontal shift of the glyph from the pen.
    pub x_offset: i32,
    /// The vertical shift of the glyph from the baseline.
    pub y_offset: i32,
}

/// Shapes `text` with the compiled font `binary` (TrueType or OpenType
/// bytes): the font's default features plus `features` in HarfBuzz syntax
/// (`ss01`, `-liga`, `aalt=2`), with an optional ISO 15924 `script` (such
/// as `Latn`) and BCP 47 `language`; both are guessed from the text when
/// omitted.
///
/// # Errors
///
/// [`RenderError::InvalidText`] for empty text; [`RenderError::Shaping`] for
/// a feature, script or language that does not parse, more than
/// [`MAX_SHAPE_CHARS`] characters or [`MAX_SHAPE_FEATURES`] features, or a
/// binary that cannot be read.
pub fn shape_binary(
    binary: &[u8],
    text: &str,
    features: &[String],
    script: Option<&str>,
    language: Option<&str>,
) -> Result<Vec<ShapedGlyph>, RenderError> {
    if text.is_empty() {
        return Err(RenderError::InvalidText);
    }
    let chars = text.chars().count();
    if chars > MAX_SHAPE_CHARS {
        return Err(RenderError::Shaping(format!(
            "the text has {chars} characters; at most {MAX_SHAPE_CHARS} are shaped"
        )));
    }
    if features.len() > MAX_SHAPE_FEATURES {
        return Err(RenderError::Shaping(format!(
            "{} features given; at most {MAX_SHAPE_FEATURES}",
            features.len()
        )));
    }
    let settings = features
        .iter()
        .map(|text| {
            let parsed = if well_formed(text) {
                Feature::from_str(text).ok()
            } else {
                None
            };
            parsed.ok_or_else(|| {
                RenderError::Shaping(format!(
                    "feature {text:?} is not a setting such as \"ss01\", \"-liga\" or \"aalt=2\""
                ))
            })
        })
        .collect::<Result<Vec<Feature>, RenderError>>()?;
    let script = script
        .map(|tag| {
            Script::from_str(tag).map_err(|_| {
                RenderError::Shaping(format!(
                    "script {tag:?} is not an ISO 15924 code such as \"Latn\""
                ))
            })
        })
        .transpose()?;
    let language = language
        .map(|tag| {
            Language::from_str(tag).map_err(|_| {
                RenderError::Shaping(format!(
                    "language {tag:?} is not a BCP 47 tag such as \"es\""
                ))
            })
        })
        .transpose()?;

    let font = harfrust::Font::new(binary.to_vec(), 0)
        .ok_or_else(|| RenderError::Shaping("the compiled font cannot be read".to_owned()))?;
    let shaper = ShaperFont::new(&font);
    let mut buffer = Buffer::new();
    buffer.push_str(text);
    buffer.guess_segment_properties();
    if script.is_some() {
        buffer.set_script(script);
    }
    if language.is_some() {
        buffer.set_language(language);
    }
    harfrust::shape(
        &shaper,
        &mut buffer,
        ShapeOptions::new().features(&settings),
    )
    .map_err(|error| RenderError::Shaping(format!("{error:?}")))?;

    let names = FontRef::new(binary).map_err(|error| {
        RenderError::Shaping(format!("the compiled font cannot be read: {error}"))
    })?;
    let post = names.post().ok();
    let name_of = |gid: u32| -> String {
        u16::try_from(gid)
            .ok()
            .and_then(|gid| post.as_ref()?.glyph_name(GlyphId16::new(gid)))
            .map_or_else(|| format!("gid{gid}"), str::to_owned)
    };
    Ok(buffer
        .glyph_infos()
        .iter()
        .zip(buffer.glyph_positions())
        .map(|(info, position)| ShapedGlyph {
            glyph: name_of(info.glyph_id),
            cluster: info.cluster,
            x_advance: position.x_advance,
            x_offset: position.x_offset,
            y_offset: position.y_offset,
        })
        .collect())
}

/// Whether `setting` is `[+-]tag[range][=value]`: a sign, a tag of 1 to 4
/// letters or digits, an optional `[start:end]` range and an optional
/// `=number`, with nothing else (harfrust alone accepts trailing text).
fn well_formed(setting: &str) -> bool {
    let rest = setting.strip_prefix(['+', '-']).unwrap_or(setting);
    let tag_len = rest
        .find(|c: char| !c.is_ascii_alphanumeric())
        .unwrap_or(rest.len());
    if !(1..=4).contains(&tag_len) {
        return false;
    }
    let mut rest = &rest[tag_len..];
    if let Some(range) = rest.strip_prefix('[') {
        let Some(end) = range.find(']') else {
            return false;
        };
        if !range[..end].chars().all(|c| c.is_ascii_digit() || c == ':') {
            return false;
        }
        rest = &range[end + 1..];
    }
    match rest.strip_prefix('=') {
        Some(value) => !value.is_empty() && value.chars().all(|c| c.is_ascii_digit()),
        None => rest.is_empty(),
    }
}
