//! Character-set profiles: which code points a font must cover, and how a
//! font covers them.

use forma_model::{Font, Glyph};

/// The code points of the `unicase-es` profile: space and no-break space, the
/// 52 basic Latin letters, the 14 accented Spanish letters, the 10 digits and
/// 41 punctuation marks and symbols.
const UNICASE_ES: [u32; 119] = [
    0x0020, 0x00A0, 0x0041, 0x0042, 0x0043, 0x0044, 0x0045, 0x0046, 0x0047, 0x0048, 0x0049, 0x004A,
    0x004B, 0x004C, 0x004D, 0x004E, 0x004F, 0x0050, 0x0051, 0x0052, 0x0053, 0x0054, 0x0055, 0x0056,
    0x0057, 0x0058, 0x0059, 0x005A, 0x0061, 0x0062, 0x0063, 0x0064, 0x0065, 0x0066, 0x0067, 0x0068,
    0x0069, 0x006A, 0x006B, 0x006C, 0x006D, 0x006E, 0x006F, 0x0070, 0x0071, 0x0072, 0x0073, 0x0074,
    0x0075, 0x0076, 0x0077, 0x0078, 0x0079, 0x007A, 0x00C1, 0x00C9, 0x00CD, 0x00D1, 0x00D3, 0x00DA,
    0x00DC, 0x00E1, 0x00E9, 0x00ED, 0x00F1, 0x00F3, 0x00FA, 0x00FC, 0x0030, 0x0031, 0x0032, 0x0033,
    0x0034, 0x0035, 0x0036, 0x0037, 0x0038, 0x0039, 0x002E, 0x002C, 0x003A, 0x003B, 0x0021, 0x00A1,
    0x003F, 0x00BF, 0x0027, 0x0022, 0x2018, 0x2019, 0x201C, 0x201D, 0x002D, 0x2013, 0x2014, 0x0028,
    0x0029, 0x005B, 0x005D, 0x007B, 0x007D, 0x002F, 0x005C, 0x0026, 0x0040, 0x0023, 0x0024, 0x0025,
    0x002A, 0x002B, 0x003D, 0x005F, 0x003C, 0x003E, 0x2026, 0x00B7, 0x00AB, 0x00BB, 0x20AC,
];

/// The code points `latin-es-en` adds to [`UNICASE_ES`]: `^`, `` ` ``, `|`,
/// `~`, `ª`, `º` and `°`. Its lowercase letters are glyphs of their own.
const LATIN_ES_EN_EXTRA: [u32; 7] = [0x005E, 0x0060, 0x007C, 0x007E, 0x00AA, 0x00BA, 0x00B0];

/// The code points of the `latin-es-en` profile: [`UNICASE_ES`] and
/// [`LATIN_ES_EN_EXTRA`], in that order.
static LATIN_ES_EN: [u32; 126] = latin_es_en();

const fn latin_es_en() -> [u32; 126] {
    let mut codes = [0; 126];
    let mut i = 0;
    while i < UNICASE_ES.len() {
        codes[i] = UNICASE_ES[i];
        i += 1;
    }
    let mut j = 0;
    while j < LATIN_ES_EN_EXTRA.len() {
        codes[i + j] = LATIN_ES_EN_EXTRA[j];
        j += 1;
    }
    codes
}

/// The code points of the `latin-west` profile: the printable repertoire of
/// Windows-1252 (ASCII U+0020–U+007E, Latin-1 U+00A0–U+00FF and the 27
/// characters Windows-1252 puts in 0x80–0x9F), for English, Spanish,
/// French, German, Italian, Portuguese, Catalan, Dutch and the Nordic
/// languages. A coverage report, not an acceptance criterion.
const LATIN_WEST: [u32; 218] = [
    0x0020, 0x0021, 0x0022, 0x0023, 0x0024, 0x0025, 0x0026, 0x0027, 0x0028, 0x0029, 0x002A, 0x002B,
    0x002C, 0x002D, 0x002E, 0x002F, 0x0030, 0x0031, 0x0032, 0x0033, 0x0034, 0x0035, 0x0036, 0x0037,
    0x0038, 0x0039, 0x003A, 0x003B, 0x003C, 0x003D, 0x003E, 0x003F, 0x0040, 0x0041, 0x0042, 0x0043,
    0x0044, 0x0045, 0x0046, 0x0047, 0x0048, 0x0049, 0x004A, 0x004B, 0x004C, 0x004D, 0x004E, 0x004F,
    0x0050, 0x0051, 0x0052, 0x0053, 0x0054, 0x0055, 0x0056, 0x0057, 0x0058, 0x0059, 0x005A, 0x005B,
    0x005C, 0x005D, 0x005E, 0x005F, 0x0060, 0x0061, 0x0062, 0x0063, 0x0064, 0x0065, 0x0066, 0x0067,
    0x0068, 0x0069, 0x006A, 0x006B, 0x006C, 0x006D, 0x006E, 0x006F, 0x0070, 0x0071, 0x0072, 0x0073,
    0x0074, 0x0075, 0x0076, 0x0077, 0x0078, 0x0079, 0x007A, 0x007B, 0x007C, 0x007D, 0x007E, 0x00A0,
    0x00A1, 0x00A2, 0x00A3, 0x00A4, 0x00A5, 0x00A6, 0x00A7, 0x00A8, 0x00A9, 0x00AA, 0x00AB, 0x00AC,
    0x00AD, 0x00AE, 0x00AF, 0x00B0, 0x00B1, 0x00B2, 0x00B3, 0x00B4, 0x00B5, 0x00B6, 0x00B7, 0x00B8,
    0x00B9, 0x00BA, 0x00BB, 0x00BC, 0x00BD, 0x00BE, 0x00BF, 0x00C0, 0x00C1, 0x00C2, 0x00C3, 0x00C4,
    0x00C5, 0x00C6, 0x00C7, 0x00C8, 0x00C9, 0x00CA, 0x00CB, 0x00CC, 0x00CD, 0x00CE, 0x00CF, 0x00D0,
    0x00D1, 0x00D2, 0x00D3, 0x00D4, 0x00D5, 0x00D6, 0x00D7, 0x00D8, 0x00D9, 0x00DA, 0x00DB, 0x00DC,
    0x00DD, 0x00DE, 0x00DF, 0x00E0, 0x00E1, 0x00E2, 0x00E3, 0x00E4, 0x00E5, 0x00E6, 0x00E7, 0x00E8,
    0x00E9, 0x00EA, 0x00EB, 0x00EC, 0x00ED, 0x00EE, 0x00EF, 0x00F0, 0x00F1, 0x00F2, 0x00F3, 0x00F4,
    0x00F5, 0x00F6, 0x00F7, 0x00F8, 0x00F9, 0x00FA, 0x00FB, 0x00FC, 0x00FD, 0x00FE, 0x00FF, 0x0152,
    0x0153, 0x0160, 0x0161, 0x0178, 0x017D, 0x017E, 0x0192, 0x02C6, 0x02DC, 0x2013, 0x2014, 0x2018,
    0x2019, 0x201A, 0x201C, 0x201D, 0x201E, 0x2020, 0x2021, 0x2022, 0x2026, 0x2030, 0x2039, 0x203A,
    0x20AC, 0x2122,
];

/// Production names of the glyphs FORMA makes for the profile's code
/// points (Adobe Glyph List names), and of the combining marks it composes
/// accented letters with.
const NAMES: &[(u32, &str)] = &[
    (0x0020, "space"),
    (0x0021, "exclam"),
    (0x0022, "quotedbl"),
    (0x0023, "numbersign"),
    (0x0024, "dollar"),
    (0x0025, "percent"),
    (0x0026, "ampersand"),
    (0x0027, "quotesingle"),
    (0x0028, "parenleft"),
    (0x0029, "parenright"),
    (0x002A, "asterisk"),
    (0x002B, "plus"),
    (0x002C, "comma"),
    (0x002D, "hyphen"),
    (0x002E, "period"),
    (0x002F, "slash"),
    (0x0030, "zero"),
    (0x0031, "one"),
    (0x0032, "two"),
    (0x0033, "three"),
    (0x0034, "four"),
    (0x0035, "five"),
    (0x0036, "six"),
    (0x0037, "seven"),
    (0x0038, "eight"),
    (0x0039, "nine"),
    (0x003A, "colon"),
    (0x003B, "semicolon"),
    (0x003C, "less"),
    (0x003D, "equal"),
    (0x003E, "greater"),
    (0x003F, "question"),
    (0x0040, "at"),
    (0x005B, "bracketleft"),
    (0x005C, "backslash"),
    (0x005D, "bracketright"),
    (0x005E, "asciicircum"),
    (0x005F, "underscore"),
    (0x0060, "grave"),
    (0x007B, "braceleft"),
    (0x007C, "bar"),
    (0x007D, "braceright"),
    (0x007E, "asciitilde"),
    (0x00A0, "uni00A0"),
    (0x00A1, "exclamdown"),
    (0x00A2, "cent"),
    (0x00A3, "sterling"),
    (0x00A4, "currency"),
    (0x00A5, "yen"),
    (0x00A6, "brokenbar"),
    (0x00A7, "section"),
    (0x00A8, "dieresis"),
    (0x00A9, "copyright"),
    (0x00AA, "ordfeminine"),
    (0x00AB, "guillemotleft"),
    (0x00AC, "logicalnot"),
    (0x00AE, "registered"),
    (0x00AF, "macron"),
    (0x00B0, "degree"),
    (0x00B1, "plusminus"),
    (0x00B2, "twosuperior"),
    (0x00B3, "threesuperior"),
    (0x00B4, "acute"),
    (0x00B6, "paragraph"),
    (0x00B7, "periodcentered"),
    (0x00B8, "cedilla"),
    (0x00B9, "onesuperior"),
    (0x00BA, "ordmasculine"),
    (0x00BB, "guillemotright"),
    (0x00BC, "onequarter"),
    (0x00BD, "onehalf"),
    (0x00BE, "threequarters"),
    (0x00BF, "questiondown"),
    (0x00C0, "Agrave"),
    (0x00C1, "Aacute"),
    (0x00C2, "Acircumflex"),
    (0x00C3, "Atilde"),
    (0x00C4, "Adieresis"),
    (0x00C5, "Aring"),
    (0x00C6, "AE"),
    (0x00C7, "Ccedilla"),
    (0x00C8, "Egrave"),
    (0x00C9, "Eacute"),
    (0x00CA, "Ecircumflex"),
    (0x00CB, "Edieresis"),
    (0x00CC, "Igrave"),
    (0x00CD, "Iacute"),
    (0x00CE, "Icircumflex"),
    (0x00CF, "Idieresis"),
    (0x00D0, "Eth"),
    (0x00D1, "Ntilde"),
    (0x00D2, "Ograve"),
    (0x00D3, "Oacute"),
    (0x00D4, "Ocircumflex"),
    (0x00D5, "Otilde"),
    (0x00D6, "Odieresis"),
    (0x00D7, "multiply"),
    (0x00D8, "Oslash"),
    (0x00D9, "Ugrave"),
    (0x00DA, "Uacute"),
    (0x00DB, "Ucircumflex"),
    (0x00DC, "Udieresis"),
    (0x00DD, "Yacute"),
    (0x00DE, "Thorn"),
    (0x00DF, "germandbls"),
    (0x00E0, "agrave"),
    (0x00E1, "aacute"),
    (0x00E2, "acircumflex"),
    (0x00E3, "atilde"),
    (0x00E4, "adieresis"),
    (0x00E5, "aring"),
    (0x00E6, "ae"),
    (0x00E7, "ccedilla"),
    (0x00E8, "egrave"),
    (0x00E9, "eacute"),
    (0x00EA, "ecircumflex"),
    (0x00EB, "edieresis"),
    (0x00EC, "igrave"),
    (0x00ED, "iacute"),
    (0x00EE, "icircumflex"),
    (0x00EF, "idieresis"),
    (0x00F0, "eth"),
    (0x00F1, "ntilde"),
    (0x00F2, "ograve"),
    (0x00F3, "oacute"),
    (0x00F4, "ocircumflex"),
    (0x00F5, "otilde"),
    (0x00F6, "odieresis"),
    (0x00F7, "divide"),
    (0x00F8, "oslash"),
    (0x00F9, "ugrave"),
    (0x00FA, "uacute"),
    (0x00FB, "ucircumflex"),
    (0x00FC, "udieresis"),
    (0x00FD, "yacute"),
    (0x00FE, "thorn"),
    (0x00FF, "ydieresis"),
    (0x0131, "dotlessi"),
    (0x0152, "OE"),
    (0x0153, "oe"),
    (0x0160, "Scaron"),
    (0x0161, "scaron"),
    (0x0178, "Ydieresis"),
    (0x017D, "Zcaron"),
    (0x017E, "zcaron"),
    (0x0192, "florin"),
    (0x02C6, "circumflex"),
    (0x02DC, "tilde"),
    (0x0300, "gravecomb"),
    (0x0301, "acutecomb"),
    (0x0302, "circumflexcomb"),
    (0x0303, "tildecomb"),
    (0x0308, "dieresiscomb"),
    (0x030A, "ringcomb"),
    (0x030C, "caroncomb"),
    (0x0327, "cedillacomb"),
    (0x2013, "endash"),
    (0x2014, "emdash"),
    (0x2018, "quoteleft"),
    (0x2019, "quoteright"),
    (0x201A, "quotesinglbase"),
    (0x201C, "quotedblleft"),
    (0x201D, "quotedblright"),
    (0x201E, "quotedblbase"),
    (0x2020, "dagger"),
    (0x2021, "daggerdbl"),
    (0x2022, "bullet"),
    (0x2026, "ellipsis"),
    (0x2030, "perthousand"),
    (0x2039, "guilsinglleft"),
    (0x203A, "guilsinglright"),
    (0x20AC, "Euro"),
    (0x2122, "trademark"),
];

/// The name FORMA gives the glyph of code point `cp`: the letter itself for
/// ASCII letters (`A`, `a`), the Adobe Glyph List name for the code points
/// it knows (`zero`, `comma`, `Aacute`, `acutecomb`), `uniXXXX` otherwise
/// (`uXXXXX` beyond U+FFFF).
#[must_use]
pub fn glyph_name(cp: u32) -> String {
    if let Some(c) = char::from_u32(cp)
        && c.is_ascii_alphabetic()
    {
        return c.to_string();
    }
    NAMES.iter().find(|(code, _)| *code == cp).map_or_else(
        // `uni` takes exactly four hex digits; beyond the BMP the AGL
        // convention is `u` and five or six.
        || {
            if cp > 0xFFFF {
                format!("u{cp:05X}")
            } else {
                format!("uni{cp:04X}")
            }
        },
        |(_, name)| (*name).to_owned(),
    )
}

/// The code points the glyph made for `cp` encodes in the profile called
/// `profile`: in every profile the space also encodes the no-break space;
/// in `unicase-es` a capital (plain or accented) also encodes its
/// lowercase; otherwise `cp` alone (in `latin-es-en` and `latin-west`
/// lowercase letters are glyphs of their own).
#[must_use]
pub fn glyph_codepoints(profile: &str, cp: u32) -> Vec<u32> {
    let Some(c) = char::from_u32(cp) else {
        return vec![cp];
    };
    if cp == 0x20 && matches!(profile, "unicase-es" | "latin-es-en" | "latin-west") {
        return vec![0x20, 0xA0];
    }
    if profile == "unicase-es" && c.is_uppercase() {
        let lower: Vec<char> = c.to_lowercase().collect();
        if let [l] = lower.as_slice()
            && UNICASE_ES.contains(&u32::from(*l))
        {
            return vec![cp, u32::from(*l)];
        }
    }
    vec![cp]
}

/// The names of the built-in profiles.
pub const PROFILES: [&str; 3] = ["unicase-es", "latin-es-en", "latin-west"];

/// The code points of the profile called `name`, in the order of its table, or
/// `None` if there is no such profile.
///
/// The profiles are `"unicase-es"` (119 code points), `"latin-es-en"` (126)
/// and `"latin-west"` (218); see [`PROFILES`].
#[must_use]
pub fn profile(name: &str) -> Option<&'static [u32]> {
    match name {
        "unicase-es" => Some(&UNICASE_ES),
        "latin-es-en" => Some(&LATIN_ES_EN),
        "latin-west" => Some(&LATIN_WEST),
        _ => None,
    }
}

/// How well a font covers a set of code points.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CharsetReport {
    /// How many distinct code points were required.
    pub required: usize,
    /// How many of them an exported glyph encodes.
    pub covered: usize,
    /// The required code points no exported glyph encodes, ascending.
    pub missing: Vec<u32>,
    /// The names of the exported glyphs that encode a required code point and
    /// are made of components only (in the default master), in glyph order.
    pub composite: Vec<String>,
    /// The names of the exported glyphs that encode a required code point and
    /// have contours of their own (in the default master), in glyph order.
    pub outlined: Vec<String>,
}

/// Checks which of `codepoints` the exported glyphs of `font` encode.
///
/// Glyphs that are not exported are not in the binary, so they do not count.
/// A glyph with neither contours nor components (a space) is in neither
/// `composite` nor `outlined`; one with both is `outlined`.
#[must_use]
pub fn check_charset(font: &Font, codepoints: &[u32]) -> CharsetReport {
    let mut required: Vec<u32> = codepoints.to_vec();
    required.sort_unstable();
    required.dedup();

    let master = font.default_master().id;
    let mut found = std::collections::BTreeSet::new();
    let mut composite = Vec::new();
    let mut outlined = Vec::new();
    let glyphs = font
        .glyph_order
        .iter()
        .filter_map(|id| font.glyphs.get(id))
        .map(|glyph| &**glyph)
        .filter(|glyph: &&Glyph| glyph.is_exported());
    for glyph in glyphs {
        let covers: Vec<u32> = glyph
            .unicodes
            .iter()
            .copied()
            .filter(|codepoint| required.binary_search(codepoint).is_ok())
            .collect();
        if covers.is_empty() {
            continue;
        }
        found.extend(covers);
        if let Some(layer) = glyph.layers.get(&master) {
            if !layer.paths.is_empty() {
                outlined.push(glyph.name.clone());
            } else if !layer.components.is_empty() {
                composite.push(glyph.name.clone());
            }
        }
    }

    let missing: Vec<u32> = required
        .iter()
        .copied()
        .filter(|codepoint| !found.contains(codepoint))
        .collect();
    CharsetReport {
        required: required.len(),
        covered: required.len() - missing.len(),
        missing,
        composite,
        outlined,
    }
}

#[cfg(test)]
mod naming_tests {
    use super::*;

    #[test]
    fn names_and_unicase_codepoints() {
        assert_eq!(glyph_name('A' as u32), "A");
        assert_eq!(glyph_name('0' as u32), "zero");
        assert_eq!(glyph_name(0xC1), "Aacute");
        assert_eq!(glyph_name(0x2603), "uni2603");
        assert_eq!(glyph_codepoints("unicase-es", 'A' as u32), vec![0x41, 0x61]);
        assert_eq!(glyph_codepoints("unicase-es", 0xD1), vec![0xD1, 0xF1]);
        assert_eq!(glyph_codepoints("unicase-es", 0x20), vec![0x20, 0xA0]);
        assert_eq!(glyph_codepoints("unicase-es", '7' as u32), vec![0x37]);
        assert_eq!(glyph_codepoints("other", 'A' as u32), vec![0x41]);
    }

    #[test]
    fn latin_es_en_has_126_code_points() {
        let codes = profile("latin-es-en").expect("profile");
        assert_eq!(codes.len(), 126);
        for cp in UNICASE_ES
            .iter()
            .chain(&[0x5E, 0x60, 0x7C, 0x7E, 0xAA, 0xBA, 0xB0])
        {
            assert!(codes.contains(cp), "U+{cp:04X}");
        }
        let mut sorted = codes.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), 126, "no duplicates");
    }

    #[test]
    fn latin_es_en_lowercase_is_its_own_glyph() {
        for name in ["latin-es-en", "latin-west"] {
            assert_eq!(glyph_codepoints(name, 'a' as u32), vec![0x61], "{name}");
            assert_eq!(glyph_codepoints(name, 'A' as u32), vec![0x41], "{name}");
            assert_eq!(glyph_codepoints(name, 0xD1), vec![0xD1], "{name}");
            assert_eq!(glyph_codepoints(name, 0x20), vec![0x20, 0xA0], "{name}");
        }
    }

    #[test]
    fn latin_west_covers_windows_1252() {
        let codes = profile("latin-west").expect("profile");
        // 95 ASCII, 96 Latin-1 and 27 more from Windows-1252.
        assert_eq!(codes.len(), 218);
        for cp in [
            0x20, 0x7E, 0xA0, 0xFF, 0x0152, 0x0178, 0x2030, 0x20AC, 0x2122,
        ] {
            assert!(codes.contains(&cp), "U+{cp:04X}");
        }
        assert!(
            !codes.contains(&0x0131),
            "dotlessi is a helper, not a character to cover"
        );
        assert!(!codes.contains(&0x7F));
    }

    #[test]
    fn new_names_follow_agl() {
        for (cp, name) in [
            (0x5E, "asciicircum"),
            (0x60, "grave"),
            (0x7C, "bar"),
            (0x7E, "asciitilde"),
            (0xAA, "ordfeminine"),
            (0xBA, "ordmasculine"),
            (0xB0, "degree"),
            (0xC0, "Agrave"),
            (0xC7, "Ccedilla"),
            (0xDF, "germandbls"),
            (0xE7, "ccedilla"),
            (0xFF, "ydieresis"),
            (0x131, "dotlessi"),
            (0x152, "OE"),
            (0x153, "oe"),
            (0x2030, "perthousand"),
            (0x300, "gravecomb"),
            (0x302, "circumflexcomb"),
            (0x30A, "ringcomb"),
            (0x327, "cedillacomb"),
            (0x30C, "caroncomb"),
        ] {
            assert_eq!(glyph_name(cp), name, "U+{cp:04X}");
        }
        // Every code point of every profile has a name, and names are unique.
        for profile_name in ["unicase-es", "latin-es-en", "latin-west"] {
            let mut names: Vec<String> = profile(profile_name)
                .expect("profile")
                .iter()
                .map(|&cp| glyph_name(cp))
                .collect();
            let total = names.len();
            names.sort();
            names.dedup();
            assert_eq!(names.len(), total, "{profile_name}");
        }
    }
}
