//! UFO export.
//!
//! A UFO is a folder of property lists and `.glif` files. The one written here
//! is the source of a single master: the font compiler accepts it directly,
//! and other font editors can open it.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use forma_geometry::{flatten_layer, layer_bbox, transform_paths};
use forma_model::{
    Font, Glyph, GlyphId, KernRef, KernSide, Layer, Master, MasterId, Node, NodeKind,
    Path as Contour, Transform,
};
use norad::fontinfo::{GaspBehavior, GaspRangeRecord, NonNegativeIntegerOrFloat};
use norad::{AffineTransform, Codepoints, Component, ContourPoint, Name, PointType};
use thiserror::Error;
use uuid::Uuid;

/// The file that marks a folder as a UFO.
const METAINFO_FILE: &str = "metainfo.plist";

/// The key of `lib.plist` that holds the `GDEF` class of each glyph, so the
/// compiler never guesses it from glyph names (ADR 0013).
const CATEGORIES_KEY: &str = "public.openTypeCategories";

/// The key of `lib.plist` that holds the glyph order.
const GLYPH_ORDER_KEY: &str = "public.glyphOrder";

/// Why an export failed.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum InteropError {
    /// A glyph to export has no layer for the requested master.
    #[error("glyph {glyph:?} has no layer for master {master}")]
    MissingLayer {
        /// The name of the glyph.
        glyph: String,
        /// The requested master.
        master: MasterId,
    },
    /// The requested master is not in the font.
    #[error("the font has no master {0}")]
    UnknownMaster(MasterId),
    /// The destination exists and is not a UFO, so it was left untouched.
    #[error("{} already exists and is not a UFO; it was left untouched", .0.display())]
    DestinationExists(PathBuf),
    /// The font holds data that cannot be written as a UFO, or the UFO library
    /// failed to write it for a reason other than the file system.
    #[error("UFO error: {0}")]
    Norad(String),
    /// Reading or writing files failed. A write failure of the UFO library
    /// whose cause is a file system error is reported here too, with the
    /// library's description and the kind of that error.
    #[error("I/O error: {0}")]
    Io(#[from] io::Error),
    /// The font's feature code does not compile against its exported
    /// glyphs; the diagnostics say where.
    #[error("the feature code does not compile: {}", describe_diagnostics(.0))]
    Features(Vec<forma_features::Diagnostic>),
}

/// The first diagnostics, as `line L, column C: message`.
fn describe_diagnostics(diagnostics: &[forma_features::Diagnostic]) -> String {
    let shown: Vec<String> = diagnostics
        .iter()
        .take(3)
        .map(|d| format!("line {}, column {}: {}", d.line, d.column, d.message))
        .collect();
    let mut text = shown.join("; ");
    if diagnostics.len() > shown.len() {
        text.push_str(&format!(" (and {} more)", diagnostics.len() - shown.len()));
    }
    text
}

/// Writes one master of `font` as a UFO 3 folder at `dir`.
///
/// Only glyphs with `export` set are written, each with its advance width,
/// code points and contours from the layer of `master`; `public.glyphOrder`
/// in `lib.plist` lists them in the glyph order of the font. Font info comes
/// from the font and from the vertical metrics of `master`.
///
/// Nothing is written into `dir` directly: the UFO is built in a sibling
/// folder (`<dir>.tmp-<uuid>`) and moved into place only once complete. Other
/// data is never overwritten:
///
/// - if `dir` does not exist (its parent folders are created), the UFO is
///   written there;
/// - if `dir` is a UFO (a folder holding `metainfo.plist`), it is replaced by
///   the new one, and kept as it was if that fails;
/// - anything else at `dir` (a file, a symbolic link, any other folder) is
///   refused with [`InteropError::DestinationExists`].
///
/// # Errors
///
/// [`InteropError::UnknownMaster`] if the font has no such master,
/// [`InteropError::MissingLayer`] if an exported glyph has no layer for it,
/// [`InteropError::DestinationExists`] as described above,
/// [`InteropError::Norad`] if a name, code point or node cannot be expressed
/// in a UFO or the UFO cannot be written, and [`InteropError::Io`] if the
/// file system fails. On any error the previous contents of `dir` are intact.
pub fn write_ufo(font: &Font, master: MasterId, dir: &Path) -> Result<(), InteropError> {
    // Everything that can fail on account of the font happens before the file
    // system is touched.
    let ufo = build_ufo(font, master)?;
    install(&ufo, dir)
}

/// Writes the same UFO as [`write_ufo`] straight into `dir`, which must not
/// exist yet, with no staging folder and no folder rename.
///
/// For private scratch folders, such as the compiler's, where a half-written
/// UFO left behind by a failure does not matter. Skipping the rename matters on
/// Windows: renaming a folder fails while any file inside it is open, and virus
/// scanners open freshly written files.
///
/// # Errors
///
/// As [`write_ufo`], and [`InteropError::DestinationExists`] if anything is
/// already at `dir`. On failure `dir` may hold part of the UFO.
pub fn write_ufo_unstaged(font: &Font, master: MasterId, dir: &Path) -> Result<(), InteropError> {
    let ufo = build_ufo(font, master)?;
    match fs::symlink_metadata(dir) {
        Ok(_) => return Err(InteropError::DestinationExists(dir.to_path_buf())),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    ufo.save(dir).map_err(|error| write_failure(&error))
}

// ---------------------------------------------------------------------------
// Building the UFO in memory
// ---------------------------------------------------------------------------

fn build_ufo(font: &Font, master_id: MasterId) -> Result<norad::Font, InteropError> {
    let master = font
        .masters
        .iter()
        .find(|master| master.id == master_id)
        .ok_or(InteropError::UnknownMaster(master_id))?;

    let mut ufo = norad::Font::new();

    let features = forma_features::combine(font).map_err(InteropError::Features)?;
    let categories = forma_features::categories(font);

    let mut glyph_order = Vec::new();
    for glyph in exported_glyphs(font) {
        let layer = glyph
            .layers
            .get(&master_id)
            .ok_or_else(|| InteropError::MissingLayer {
                glyph: glyph.name.clone(),
                master: master_id,
            })?;
        let mut out = ufo_glyph(font, glyph, layer, master_id)?;
        // A combining mark takes no room: the mark feature places it.
        if categories.get(&glyph.name) == Some(&forma_features::Category::Mark) {
            out.width = 0.0;
        }
        ufo.default_layer_mut().insert_glyph(out);
        glyph_order.push(glyph.name.clone());
    }
    ufo.features = features;
    let mut classes = norad::Plist::new();
    for (name, category) in &categories {
        let class = match category {
            forma_features::Category::Mark => "mark",
            forma_features::Category::Ligature => "ligature",
            _ => "base",
        };
        classes.insert(name.clone(), class.to_owned().into());
    }
    ufo.lib.insert(CATEGORIES_KEY.to_owned(), classes.into());

    // The property list value types come from a crate that norad does not
    // re-export: the element type is inferred from the only conversion a list
    // of values has.
    let glyph_order: Vec<_> = glyph_order.into_iter().map(Into::into).collect();
    ufo.lib
        .insert(GLYPH_ORDER_KEY.to_owned(), glyph_order.into());
    write_kerning(font, master_id, &mut ufo)?;
    // Measured after the glyphs, whose loop reports a missing layer first.
    ufo.font_info = font_info(font, master, exported_bounds(font, master_id)?);
    Ok(ufo)
}

/// The glyphs to export, in glyph order.
///
/// A well-formed font lists every glyph in its glyph order; an exportable
/// glyph that is missing from it is still written, after the listed ones,
/// rather than silently lost.
fn exported_glyphs(font: &Font) -> Vec<&Glyph> {
    let mut seen = HashSet::new();
    let mut glyphs = Vec::new();
    for id in &font.glyph_order {
        if let Some(glyph) = font.glyphs.get(id)
            && glyph.is_exported()
            && seen.insert(*id)
        {
            glyphs.push(&**glyph);
        }
    }
    for (id, glyph) in font.glyphs.iter() {
        if glyph.is_exported() && !seen.contains(id) {
            glyphs.push(&**glyph);
        }
    }
    glyphs
}

/// The lowest and highest points (`yMin`, `yMax`) of the exported glyphs of
/// `master`, with components expanded, or `None` if none has an outline.
///
/// # Errors
///
/// [`InteropError::Norad`] if a glyph's outline or components cannot be
/// expanded.
fn exported_bounds(font: &Font, master: MasterId) -> Result<Option<(f64, f64)>, InteropError> {
    let mut bounds: Option<(f64, f64)> = None;
    for glyph in exported_glyphs(font) {
        let rect = layer_bbox(font, glyph.id, master)
            .map_err(|error| InteropError::Norad(format!("glyph {:?}: {error}", glyph.name)))?;
        if let Some(rect) = rect {
            bounds = Some(match bounds {
                Some((low, high)) => (low.min(rect.y0), high.max(rect.y1)),
                None => (rect.y0, rect.y1),
            });
        }
    }
    Ok(bounds)
}

/// A UFO non-negative integer from a font unit value, rounded up so that
/// nothing measured falls outside it.
fn ceil_units(value: f64) -> u32 {
    // Coordinates are bounded by the model (far below u32::MAX); the cast
    // saturates anyway.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let units = value.max(0.0).ceil() as u32;
    units
}

/// A UFO integer from a font unit value, rounded to the nearest.
fn round_units(value: f64) -> i32 {
    #[allow(clippy::cast_possible_truncation)]
    let units = value.round() as i32;
    units
}

/// The bits set in a 16-bit field, as the bit list the UFO uses.
fn bit_list(value: u16) -> Vec<u8> {
    (0..16).filter(|bit| value & (1 << bit) != 0).collect()
}

/// A text for the name table, without trailing whitespace (fontspector
/// fails a name record that ends with it), or `None` when nothing is left.
fn name_text(text: &Option<String>) -> Option<String> {
    let trimmed = text.as_deref()?.trim_end();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

/// `OS/2.fsSelection` bit 7: line spacing uses the typographic metrics.
const USE_TYPO_METRICS: u8 = 7;

fn font_info(font: &Font, master: &Master, bounds: Option<(f64, f64)>) -> norad::FontInfo {
    let info = &font.info;
    let metrics = &master.metrics;
    // The vertical metrics rule (ADR 0012): hhea = typo = the master's line,
    // no line gap, USE_TYPO_METRICS on, and win measured from the real
    // outlines so that Windows clips nothing.
    let (win_low, win_high) = bounds.unwrap_or((metrics.descender, metrics.ascender));
    let ascender = round_units(metrics.ascender);
    let descender = round_units(metrics.descender);
    // norad writes a whole number as a plist integer and anything else as a
    // real, which is what the UFO number types call for.
    norad::FontInfo {
        family_name: Some(info.family_name.clone()),
        style_name: Some(info.style_name.clone()),
        units_per_em: Some(NonNegativeIntegerOrFloat::from(u32::from(
            font.units_per_em,
        ))),
        ascender: Some(metrics.ascender),
        descender: Some(metrics.descender),
        x_height: Some(metrics.x_height),
        cap_height: Some(metrics.cap_height),
        version_major: Some(i32::from(info.version_major)),
        version_minor: Some(u32::from(info.version_minor)),
        copyright: name_text(&info.copyright),
        trademark: name_text(&info.trademark),
        open_type_name_designer: name_text(&info.designer),
        open_type_name_designer_url: name_text(&info.designer_url),
        open_type_name_manufacturer: name_text(&info.manufacturer),
        open_type_name_manufacturer_url: name_text(&info.manufacturer_url),
        open_type_name_license: name_text(&info.license),
        open_type_name_license_url: name_text(&info.license_url),
        open_type_name_description: name_text(&info.description),
        open_type_name_sample_text: name_text(&info.sample_text),
        open_type_name_version: Some(format!(
            "Version {}.{:03}",
            info.version_major, info.version_minor
        )),
        open_type_hhea_ascender: Some(ascender),
        open_type_hhea_descender: Some(descender),
        open_type_hhea_line_gap: Some(0),
        open_type_os2_typo_ascender: Some(ascender),
        open_type_os2_typo_descender: Some(descender),
        open_type_os2_typo_line_gap: Some(0),
        open_type_os2_selection: Some(vec![USE_TYPO_METRICS]),
        open_type_os2_win_ascent: Some(ceil_units(win_high)),
        open_type_os2_win_descent: Some(ceil_units(-win_low)),
        open_type_os2_type: Some(bit_list(info.embedding.fs_type())),
        open_type_os2_vendor_id: info.vendor_id.as_ref().map(|id| format!("{id:<4}")),
        // An unhinted font: smooth at every size, as `gftools
        // fix-nonhinting` writes it (rangeMaxPPEM 0xFFFF, all four flags).
        open_type_gasp_range_records: Some(vec![GaspRangeRecord {
            range_max_ppem: 0xFFFF,
            range_gasp_behavior: vec![
                GaspBehavior::Gridfit,
                GaspBehavior::DoGray,
                GaspBehavior::SymmetricGridfit,
                GaspBehavior::SymmetricSmoothing,
            ],
        }]),
        ..norad::FontInfo::default()
    }
}

fn ufo_glyph(
    font: &Font,
    glyph: &Glyph,
    layer: &Layer,
    master: MasterId,
) -> Result<norad::Glyph, InteropError> {
    // `norad::Glyph::new` panics on a name that is empty or has control
    // characters, so check it with the fallible constructor first.
    Name::new(&glyph.name).map_err(|error| InteropError::Norad(error.to_string()))?;

    let codepoints = glyph
        .unicodes
        .iter()
        .map(|&codepoint| {
            char::from_u32(codepoint).ok_or_else(|| {
                InteropError::Norad(format!(
                    "glyph {:?}: U+{codepoint:04X} is not a Unicode scalar value",
                    glyph.name
                ))
            })
        })
        .collect::<Result<Vec<char>, _>>()?;

    let mut out = norad::Glyph::new(&glyph.name);
    out.width = layer.advance_width;
    out.codepoints = Codepoints::new(codepoints);
    out.contours = layer
        .paths
        .iter()
        .map(|path| ufo_contour(&glyph.name, path))
        .collect::<Result<_, _>>()?;
    for anchor in &layer.anchors {
        let name =
            Name::new(&anchor.name).map_err(|error| InteropError::Norad(error.to_string()))?;
        out.anchors.push(norad::Anchor::new(
            anchor.x,
            anchor.y,
            Some(name),
            None,
            None,
        ));
    }

    // A component of an exported base is written as a component. A base that
    // is not exported is not in the UFO, so it is drawn into the glyph.
    for component in &layer.components {
        let base = font
            .glyphs
            .get(&component.base)
            .ok_or_else(|| InteropError::Norad(unknown_base(glyph, component.base)))?;
        if base.is_exported() {
            let name =
                Name::new(&base.name).map_err(|error| InteropError::Norad(error.to_string()))?;
            out.components
                .push(Component::new(name, affine(&component.transform), None));
        } else {
            let flat = flatten_layer(font, component.base, master)
                .map_err(|error| InteropError::Norad(format!("glyph {:?}: {error}", glyph.name)))?;
            for path in transform_paths(&flat, &component.transform) {
                out.contours.push(ufo_contour(&glyph.name, &path)?);
            }
        }
    }
    Ok(out)
}

fn unknown_base(glyph: &Glyph, base: GlyphId) -> String {
    format!(
        "glyph {:?} has a component of the unknown glyph {base}",
        glyph.name
    )
}

/// The UFO form of a component transform: the six numbers keep their names
/// (`x_scale` is `xx`, `xy_scale` is `xy`, `yx_scale` is `yx`, `y_scale` is
/// `yy`, and the offsets are `dx` and `dy`).
fn affine(t: &Transform) -> AffineTransform {
    AffineTransform {
        x_scale: t.xx,
        xy_scale: t.xy,
        yx_scale: t.yx,
        y_scale: t.yy,
        x_offset: t.dx,
        y_offset: t.dy,
    }
}

/// Writes the kerning groups and the pairs of `master`.
///
/// Groups become `public.kern1.<name>` / `public.kern2.<name>` and list only
/// exported glyphs; a group left without members is not written. A pair that
/// refers to a glyph that is not exported, or to a group that is not written,
/// is omitted.
fn write_kerning(font: &Font, master: MasterId, ufo: &mut norad::Font) -> Result<(), InteropError> {
    let exported_name = |id: GlyphId| {
        font.glyphs
            .get(&id)
            .filter(|glyph| glyph.is_exported())
            .map(|glyph| glyph.name.as_str())
    };
    let to_name =
        |text: &str| Name::new(text).map_err(|error| InteropError::Norad(error.to_string()));

    let mut group_names = BTreeMap::new();
    for group in font.kerning.groups.values() {
        let prefix = match group.side {
            KernSide::First => norad::groups::FIRST_KERNING_GROUP_PREFIX,
            _ => norad::groups::SECOND_KERNING_GROUP_PREFIX,
        };
        let members = group
            .members
            .iter()
            .filter_map(|&id| exported_name(id))
            .map(&to_name)
            .collect::<Result<Vec<_>, _>>()?;
        if members.is_empty() {
            continue;
        }
        let name = to_name(&format!("{prefix}{}", group.name))?;
        group_names.insert(group.id, name.clone());
        ufo.groups.insert(name, members);
    }

    let Some(pairs) = font.kerning.pairs.get(&master) else {
        return Ok(());
    };
    let side = |reference: KernRef| -> Result<Option<Name>, InteropError> {
        match reference {
            KernRef::Glyph(id) => exported_name(id).map(to_name).transpose(),
            KernRef::Group(id) => Ok(group_names.get(&id).cloned()),
        }
    };
    for (&(first, second), &value) in pairs.iter() {
        if let (Some(first), Some(second)) = (side(first)?, side(second)?) {
            ufo.kerning.entry(first).or_default().insert(second, value);
        }
    }
    Ok(())
}

/// Converts a contour. The model already uses the UFO convention (off-curve
/// points precede the on-curve point they lead into), so the nodes keep their
/// order; the only change is that an open contour starts with a `move`.
fn ufo_contour(glyph: &str, path: &Contour) -> Result<norad::Contour, InteropError> {
    let points = path
        .nodes
        .iter()
        .enumerate()
        .map(|(index, node)| ufo_point(glyph, node, !path.closed && index == 0))
        .collect::<Result<_, _>>()?;
    Ok(norad::Contour::new(points, None))
}

fn ufo_point(
    glyph: &str,
    node: &Node,
    starts_open_contour: bool,
) -> Result<ContourPoint, InteropError> {
    let typ = if starts_open_contour {
        PointType::Move
    } else {
        match node.kind {
            NodeKind::Line => PointType::Line,
            NodeKind::Curve => PointType::Curve,
            NodeKind::QCurve => PointType::QCurve,
            NodeKind::OffCurve => PointType::OffCurve,
            other => {
                return Err(InteropError::Norad(format!(
                    "glyph {glyph:?}: node kind {other:?} cannot be written as a UFO point"
                )));
            }
        }
    };
    // UFO does not allow a smooth off-curve point.
    let smooth = node.smooth && typ != PointType::OffCurve;
    Ok(ContourPoint::new(node.x, node.y, typ, smooth, None, None))
}

// ---------------------------------------------------------------------------
// Putting it on disk
// ---------------------------------------------------------------------------

/// Writes `ufo` to `dir` through a sibling staging folder, without ever
/// deleting anything that is not a UFO.
fn install(ufo: &norad::Font, dir: &Path) -> Result<(), InteropError> {
    // `symlink_metadata`: a symbolic link is not followed, so it is never
    // mistaken for the folder it points to.
    let replacing = match fs::symlink_metadata(dir) {
        Ok(metadata) if metadata.is_dir() && dir.join(METAINFO_FILE).is_file() => true,
        Ok(_) => return Err(InteropError::DestinationExists(dir.to_path_buf())),
        Err(error) if error.kind() == io::ErrorKind::NotFound => false,
        Err(error) => return Err(error.into()),
    };

    let staging = sibling(dir, "tmp")?;
    if let Some(parent) = dir.parent().filter(|parent| !parent.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }

    // `norad::Font::save` deletes whatever is at its target, so it only ever
    // gets the staging folder, which did not exist a moment ago.
    if let Err(error) = ufo.save(&staging) {
        discard(&staging);
        return Err(write_failure(&error));
    }
    if let Err(error) = move_into_place(&staging, dir, replacing) {
        discard(&staging);
        return Err(error.into());
    }
    Ok(())
}

/// Moves the finished UFO at `staging` to `dir`.
///
/// When `replacing`, the old UFO is first renamed out of the way and only
/// deleted once the new one is in place; if that cannot be done, the old one
/// is put back, so a failure never leaves `dir` without a UFO.
fn move_into_place(staging: &Path, dir: &Path, replacing: bool) -> io::Result<()> {
    if !replacing {
        return rename_folder(staging, dir);
    }
    let backup = sibling(dir, "old")?;
    rename_folder(dir, &backup)?;
    if let Err(error) = rename_folder(staging, dir) {
        // Best effort: if even this fails the old UFO is still intact in `backup`.
        let _ = rename_folder(&backup, dir);
        return Err(error);
    }
    // The export succeeded; a leftover backup is not worth failing it for.
    discard(&backup);
    Ok(())
}

/// The pauses between attempts of [`rename_folder`] on Windows: about two
/// seconds in all.
const RENAME_PAUSES_MS: [u64; 8] = [10, 20, 40, 80, 160, 320, 500, 800];

/// Renames the folder `from` to `to`.
///
/// On Windows a folder cannot be renamed while any file inside it is open,
/// and the rename fails with "Access is denied": virus scanners and the search
/// indexer routinely open files right after they are written. So there a
/// `PermissionDenied` failure is retried after a growing pause (see
/// [`RENAME_PAUSES_MS`]) before it is returned. Elsewhere this is `fs::rename`.
fn rename_folder(from: &Path, to: &Path) -> io::Result<()> {
    let mut pauses = RENAME_PAUSES_MS.iter();
    loop {
        match fs::rename(from, to) {
            Err(error) if cfg!(windows) && error.kind() == io::ErrorKind::PermissionDenied => {
                match pauses.next() {
                    Some(&ms) => thread::sleep(Duration::from_millis(ms)),
                    None => return Err(error),
                }
            }
            result => return result,
        }
    }
}

/// A path next to `dir`, named `<dir name>.<tag>-<uuid>`.
fn sibling(dir: &Path, tag: &str) -> io::Result<PathBuf> {
    let mut name = dir
        .file_name()
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "the destination has no file name",
            )
        })?
        .to_os_string();
    name.push(format!(".{tag}-{}", Uuid::new_v4()));
    Ok(dir.with_file_name(name))
}

/// Classifies a failure of norad to write the UFO: one caused by the file
/// system (an [`io::Error`] somewhere in its chain of causes) is
/// [`InteropError::Io`], with the kind of that error and the whole
/// description; anything else is [`InteropError::Norad`].
fn write_failure(error: &(dyn std::error::Error + 'static)) -> InteropError {
    let mut cause = Some(error);
    while let Some(current) = cause {
        if let Some(io_error) = current.downcast_ref::<io::Error>() {
            return InteropError::Io(io::Error::new(io_error.kind(), describe(error)));
        }
        cause = current.source();
    }
    InteropError::Norad(describe(error))
}

/// An error with the chain of its causes: norad's messages say what failed
/// ("failed to create target font directory") and keep the reason in the source.
fn describe(error: &dyn std::error::Error) -> String {
    let mut text = error.to_string();
    let mut source = error.source();
    while let Some(cause) = source {
        text.push_str(": ");
        text.push_str(&cause.to_string());
        source = cause.source();
    }
    text
}

/// Removes a folder this module created, ignoring failure: it is clean-up
/// after the real outcome is already decided.
fn discard(path: &Path) {
    let _ = fs::remove_dir_all(path);
}
