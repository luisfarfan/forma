//! Font-level information and vertical metrics.

use std::collections::BTreeSet;

use forma_model::{Embedding, EntityKey, Font, MAX_UNITS_PER_EM, MIN_UNITS_PER_EM, MasterId};

use super::{Touched, resolve_master};
use crate::{EditError, MAX_INFO_TEXT_BYTES};

/// The fields of a `SetFontInfo` command.
pub(super) struct InfoUpdate<'a> {
    pub family_name: Option<&'a str>,
    pub style_name: Option<&'a str>,
    pub version_major: Option<u16>,
    pub version_minor: Option<u16>,
    pub copyright: Option<&'a str>,
    pub designer: Option<&'a str>,
    pub units_per_em: Option<u16>,
}

fn non_empty(what: &str, value: &str) -> Result<(), EditError> {
    if value.trim().is_empty() {
        Err(EditError::InvalidArgument(format!(
            "{what} must not be empty"
        )))
    } else {
        Ok(())
    }
}

/// An optional text field: the empty string removes it.
fn optional_text(value: &str) -> Option<String> {
    (!value.is_empty()).then(|| value.to_owned())
}

pub(super) fn set_font_info(
    font: &mut Font,
    update: &InfoUpdate<'_>,
) -> Result<Touched, EditError> {
    let nothing = update.family_name.is_none()
        && update.style_name.is_none()
        && update.version_major.is_none()
        && update.version_minor.is_none()
        && update.copyright.is_none()
        && update.designer.is_none()
        && update.units_per_em.is_none();
    if nothing {
        return Err(EditError::InvalidArgument(
            "nothing to set: give at least one font info field".into(),
        ));
    }
    if let Some(name) = update.family_name {
        non_empty("family_name", name)?;
    }
    if let Some(name) = update.style_name {
        non_empty("style_name", name)?;
    }
    if let Some(units) = update.units_per_em
        && !(MIN_UNITS_PER_EM..=MAX_UNITS_PER_EM).contains(&units)
    {
        return Err(EditError::InvalidArgument(format!(
            "units_per_em {units} is outside {MIN_UNITS_PER_EM}..={MAX_UNITS_PER_EM}"
        )));
    }

    if let Some(name) = update.family_name {
        name.clone_into(&mut font.info.family_name);
    }
    if let Some(name) = update.style_name {
        name.clone_into(&mut font.info.style_name);
    }
    if let Some(major) = update.version_major {
        font.info.version_major = major;
    }
    if let Some(minor) = update.version_minor {
        font.info.version_minor = minor;
    }
    if let Some(text) = update.copyright {
        font.info.copyright = optional_text(text);
    }
    if let Some(text) = update.designer {
        font.info.designer = optional_text(text);
    }
    if let Some(units) = update.units_per_em {
        font.units_per_em = units;
    }
    Ok(BTreeSet::from([EntityKey::FontInfo]))
}

/// The fields of a `SetFontMetadata` command.
pub(super) struct MetadataUpdate<'a> {
    pub license: Option<&'a str>,
    pub license_url: Option<&'a str>,
    pub vendor_id: Option<&'a str>,
    pub manufacturer: Option<&'a str>,
    pub manufacturer_url: Option<&'a str>,
    pub designer_url: Option<&'a str>,
    pub description: Option<&'a str>,
    pub trademark: Option<&'a str>,
    pub sample_text: Option<&'a str>,
    pub embedding: Option<Embedding>,
}

impl MetadataUpdate<'_> {
    fn texts(&self) -> [(&'static str, Option<&str>); 9] {
        [
            ("license", self.license),
            ("license_url", self.license_url),
            ("vendor_id", self.vendor_id),
            ("manufacturer", self.manufacturer),
            ("manufacturer_url", self.manufacturer_url),
            ("designer_url", self.designer_url),
            ("description", self.description),
            ("trademark", self.trademark),
            ("sample_text", self.sample_text),
        ]
    }
}

/// A vendor identifier: 1 to 4 printable ASCII characters (`OS/2.achVendID`
/// pads it with spaces on export).
fn check_vendor_id(value: &str) -> Result<(), EditError> {
    let printable = value.bytes().all(|b| (0x20..=0x7E).contains(&b));
    if printable && value.len() <= 4 {
        Ok(())
    } else {
        Err(EditError::InvalidArgument(format!(
            "vendor_id {value:?} must be 1 to 4 printable ASCII characters"
        )))
    }
}

pub(super) fn set_font_metadata(
    font: &mut Font,
    update: &MetadataUpdate<'_>,
) -> Result<Touched, EditError> {
    let texts = update.texts();
    if texts.iter().all(|(_, v)| v.is_none()) && update.embedding.is_none() {
        return Err(EditError::InvalidArgument(
            "nothing to set: give at least one font metadata field".into(),
        ));
    }
    for (what, value) in texts {
        let Some(value) = value else { continue };
        if value.len() > MAX_INFO_TEXT_BYTES {
            return Err(EditError::LimitExceeded {
                message: format!(
                    "{what} is {} bytes long; the limit is {MAX_INFO_TEXT_BYTES} bytes",
                    value.len()
                ),
                limit: MAX_INFO_TEXT_BYTES as u64,
                actual: value.len() as u64,
            });
        }
    }
    if let Some(vendor) = update.vendor_id
        && !vendor.is_empty()
    {
        check_vendor_id(vendor)?;
    }

    let info = &mut font.info;
    let slots: [(&mut Option<String>, Option<&str>); 9] = [
        (&mut info.license, update.license),
        (&mut info.license_url, update.license_url),
        (&mut info.vendor_id, update.vendor_id),
        (&mut info.manufacturer, update.manufacturer),
        (&mut info.manufacturer_url, update.manufacturer_url),
        (&mut info.designer_url, update.designer_url),
        (&mut info.description, update.description),
        (&mut info.trademark, update.trademark),
        (&mut info.sample_text, update.sample_text),
    ];
    for (slot, value) in slots {
        if let Some(text) = value {
            *slot = optional_text(text);
        }
    }
    if let Some(embedding) = update.embedding {
        info.embedding = embedding;
    }
    Ok(BTreeSet::from([EntityKey::FontInfo]))
}

/// Sets vertical metrics given as `[ascender, descender, x_height, cap_height]`.
pub(super) fn set_vertical_metrics(
    font: &mut Font,
    master: Option<MasterId>,
    values: [Option<f64>; 4],
) -> Result<Touched, EditError> {
    let master = resolve_master(font, master)?;
    if values.iter().all(Option::is_none) {
        return Err(EditError::InvalidArgument(
            "nothing to set: give at least one vertical metric".into(),
        ));
    }
    let names = ["ascender", "descender", "x_height", "cap_height"];
    for (name, value) in names.iter().zip(values) {
        if value.is_some_and(|v| !v.is_finite()) {
            return Err(EditError::InvalidArgument(format!("{name} must be finite")));
        }
    }
    let target = font
        .masters
        .iter_mut()
        .find(|candidate| candidate.id == master)
        .ok_or_else(|| EditError::NotFound(format!("master '{master}'")))?;
    let [ascender, descender, x_height, cap_height] = values;
    let metrics = &mut target.metrics;
    metrics.ascender = ascender.unwrap_or(metrics.ascender);
    metrics.descender = descender.unwrap_or(metrics.descender);
    metrics.x_height = x_height.unwrap_or(metrics.x_height);
    metrics.cap_height = cap_height.unwrap_or(metrics.cap_height);
    Ok(BTreeSet::from([EntityKey::VerticalMetrics(master)]))
}
