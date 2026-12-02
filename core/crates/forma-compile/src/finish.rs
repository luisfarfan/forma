//! What the compiled binary is checked and corrected for after fontc.
//!
//! - It must have a `name` table: fontc drops one whose strings pass the
//!   64 KiB its offsets can address, and a font without names installs
//!   nowhere.
//! - `OS/2.usWinAscent` and `usWinDescent` become `head.yMax` and
//!   `-head.yMin` (ADR 0012, rule 3). The UFO carries them measured on the
//!   exact cubic outlines, but the TrueType outlines are quadratic and their
//!   off-curve points, which `head` counts, can pass the curve's extremes;
//!   Windows clips what lies outside win.

use read_fonts::types::Tag;
use read_fonts::{FontRef, TableProvider};

use crate::CompileError;

/// `usWinAscent` within the `OS/2` table (every version has it).
const WIN_ASCENT_OFFSET: usize = 74;
/// `usWinDescent` within the `OS/2` table.
const WIN_DESCENT_OFFSET: usize = 76;
/// `checkSumAdjustment` within the `head` table.
const CHECKSUM_ADJUSTMENT_OFFSET: usize = 8;
/// The whole font sums to this (OpenType `head` table).
const CHECKSUM_MAGIC: u32 = 0xB1B0_AFBA;
/// The size of the sfnt header before the table records.
const SFNT_HEADER: usize = 12;
/// The size of one table record.
const TABLE_RECORD: usize = 16;

fn malformed(what: &str) -> CompileError {
    CompileError::Fontc(format!("the compiled font is malformed: {what}"))
}

/// The OpenType checksum of `data`: its big-endian 32-bit words, zero
/// padded, summed with wrapping.
fn checksum(data: &[u8]) -> u32 {
    data.chunks(4)
        .map(|word| {
            let mut bytes = [0u8; 4];
            bytes[..word.len()].copy_from_slice(word);
            u32::from_be_bytes(bytes)
        })
        .fold(0, u32::wrapping_add)
}

/// Where a table is: its record's index, and its data's offset and length.
struct Located {
    index: usize,
    offset: usize,
    length: usize,
}

fn locate(font: &FontRef, tag: &[u8; 4]) -> Option<Located> {
    let wanted = Tag::new(tag);
    font.table_directory
        .table_records()
        .iter()
        .enumerate()
        .find(|(_, record)| record.tag() == wanted)
        .map(|(index, record)| Located {
            index,
            offset: record.offset() as usize,
            length: record.length() as usize,
        })
}

fn put_u16(bytes: &mut [u8], at: usize, value: u16) -> Result<(), CompileError> {
    bytes
        .get_mut(at..at + 2)
        .ok_or_else(|| malformed("a table is shorter than its fields"))?
        .copy_from_slice(&value.to_be_bytes());
    Ok(())
}

fn put_u32(bytes: &mut [u8], at: usize, value: u32) -> Result<(), CompileError> {
    bytes
        .get_mut(at..at + 4)
        .ok_or_else(|| malformed("a table is shorter than its fields"))?
        .copy_from_slice(&value.to_be_bytes());
    Ok(())
}

/// Checks and corrects the TrueType bytes fontc produced (see the module
/// documentation).
///
/// # Errors
///
/// [`CompileError::Fontc`] when the font has no `name` table, or its `head`
/// or `OS/2` table cannot be read.
pub(crate) fn finish(mut bytes: Vec<u8>) -> Result<Vec<u8>, CompileError> {
    let font = FontRef::new(&bytes).map_err(|error| malformed(&error.to_string()))?;
    if font.name().is_err() {
        return Err(CompileError::Fontc(
            "the font has no name table: its names are too long together (the name table \
             holds at most 64 KiB); shorten the license, description or other texts"
                .to_owned(),
        ));
    }
    let head = font.head().map_err(|error| malformed(&error.to_string()))?;
    let win_ascent = u16::try_from(head.y_max().max(0)).unwrap_or(0);
    let win_descent = u16::try_from(-i32::from(head.y_min().min(0))).unwrap_or(u16::MAX);
    let os2 = locate(&font, b"OS/2").ok_or_else(|| malformed("no OS/2 table"))?;
    let head_table = locate(&font, b"head").ok_or_else(|| malformed("no head table"))?;

    put_u16(&mut bytes, os2.offset + WIN_ASCENT_OFFSET, win_ascent)?;
    put_u16(&mut bytes, os2.offset + WIN_DESCENT_OFFSET, win_descent)?;
    let os2_data = bytes
        .get(os2.offset..os2.offset + os2.length)
        .ok_or_else(|| malformed("the OS/2 table is outside the file"))?;
    let os2_sum = checksum(os2_data);
    // The record's checksum field follows its tag.
    put_u32(
        &mut bytes,
        SFNT_HEADER + os2.index * TABLE_RECORD + 4,
        os2_sum,
    )?;
    // The adjustment is computed with itself at zero.
    let adjustment_at = head_table.offset + CHECKSUM_ADJUSTMENT_OFFSET;
    put_u32(&mut bytes, adjustment_at, 0)?;
    let adjustment = CHECKSUM_MAGIC.wrapping_sub(checksum(&bytes));
    put_u32(&mut bytes, adjustment_at, adjustment)?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::checksum;

    #[test]
    fn checksum_pads_the_last_word_with_zeros() {
        assert_eq!(checksum(&[0, 0, 0, 1, 0, 0, 0, 2]), 3);
        assert_eq!(checksum(&[0, 0, 1]), 256);
        assert_eq!(checksum(&[0xFF, 0xFF, 0xFF, 0xFF, 0, 0, 0, 2]), 1);
    }
}
