//! Features generated from glyph names, and the feature file of a font.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt::Write as _;

use forma_model::{Font, Glyph};

use crate::categories::{exported_names, ligature_parts, split_suffix};
use crate::check::{Diagnostic, check, manual_tags, split_language_systems};

/// The language systems every generated feature file declares first.
const DEFAULT_SYSTEMS: [&str; 2] = ["languagesystem DFLT dflt;", "languagesystem latn dflt;"];

/// The figure-style suffixes that name their own feature.
const FIGURE_SUFFIXES: [&str; 4] = ["onum", "lnum", "tnum", "pnum"];

/// The features generated for a font.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Generated {
    /// The feature file: the default language systems and one block per
    /// feature, `aalt` first, then by tag.
    pub fea: String,
    /// Each generated feature with its rules, in the order of `fea`.
    pub features: Vec<GeneratedFeature>,
    /// Glyphs whose name asks for a feature that was not generated, and why.
    pub skipped: Vec<Skipped>,
}

/// One generated feature.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GeneratedFeature {
    /// The feature tag, such as `ss01`.
    pub tag: String,
    /// Its substitution rules, one statement each.
    pub rules: Vec<String>,
}

/// A glyph whose name asks for a feature that was not generated.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Skipped {
    /// The glyph name.
    pub glyph: String,
    /// Why nothing was generated for it.
    pub reason: String,
}

/// The name of a glyph as feature code spells it (escaped with `\`, so a
/// glyph called like a keyword stays a glyph), or `None` when feature code
/// cannot spell it: names are letters, digits, `.`, `_` and `-`, not
/// starting with `-`.
fn spelled(name: &str) -> Option<String> {
    let ok = !name.starts_with('-')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'));
    ok.then(|| format!("\\{name}"))
}

/// What a suffix asks for.
enum Wish {
    /// `ssNN`, `salt` and `aalt` (alternates), `smcp`/`c2sc`, `case` or a
    /// figure style: one-to-one substitutions of the base.
    Single(&'static str),
    /// A stylistic set, with its tag.
    Set(String),
    /// A stylistic alternate (`salt`, `alt`, `alt1`...).
    Alternate,
    /// A small capital (`sc`).
    SmallCap,
}

fn wish(suffix: &str) -> Option<Wish> {
    if let Some(number) = suffix.strip_prefix("ss")
        && number.len() == 2
        && number.bytes().all(|b| b.is_ascii_digit())
        && (1..=20).contains(&number.parse::<u8>().unwrap_or(0))
    {
        return Some(Wish::Set(suffix.to_owned()));
    }
    if suffix == "salt"
        || suffix
            .strip_prefix("alt")
            .is_some_and(|rest| rest.bytes().all(|b| b.is_ascii_digit()))
    {
        return Some(Wish::Alternate);
    }
    match suffix {
        "sc" => Some(Wish::SmallCap),
        "case" => Some(Wish::Single("case")),
        _ => FIGURE_SUFFIXES
            .iter()
            .find(|tag| **tag == suffix)
            .map(|tag| Wish::Single(tag)),
    }
}

/// The features `font` gets from the names of its exported glyphs; see the
/// crate documentation. Deterministic: the same font gives the same text.
#[must_use]
pub fn generate(font: &Font) -> Generated {
    let exported = exported_names(font);
    let glyphs: Vec<&Glyph> = font
        .glyph_order
        .iter()
        .filter_map(|id| font.glyphs.get(id))
        .filter(|glyph| glyph.is_exported())
        .map(AsRef::as_ref)
        .collect();
    let by_name: HashMap<&str, &Glyph> = glyphs.iter().map(|g| (g.name.as_str(), *g)).collect();

    // tag -> (sort key, rule)
    let mut rules: BTreeMap<String, BTreeSet<(String, String)>> = BTreeMap::new();
    let mut alternates: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut skipped = Vec::new();
    let mut salt_bases: HashSet<String> = HashSet::new();
    let mut push = |tag: &str, key: String, rule: String| {
        rules.entry(tag.to_owned()).or_default().insert((key, rule));
    };

    let mut names: Vec<&str> = glyphs.iter().map(|g| g.name.as_str()).collect();
    names.sort_unstable();
    for &name in &names {
        let (stem, suffix) = split_suffix(name);
        let ligature = ligature_parts(name, &exported);
        let wished = suffix.and_then(wish);
        let asks = ligature.is_some() || wished.is_some();
        if !asks {
            continue;
        }
        let Some(target) = spelled(name) else {
            skipped.push(Skipped {
                glyph: name.to_owned(),
                reason: "feature code cannot spell this glyph name".into(),
            });
            continue;
        };
        if let Some(parts) = ligature.filter(|_| matches!(suffix, None | Some("dlig"))) {
            let Some(inputs) = parts
                .iter()
                .map(|part| spelled(part))
                .collect::<Option<Vec<_>>>()
            else {
                skipped.push(Skipped {
                    glyph: name.to_owned(),
                    reason: "feature code cannot spell a component name".into(),
                });
                continue;
            };
            let tag = if suffix == Some("dlig") {
                "dlig"
            } else {
                "liga"
            };
            // Longer ligatures first, so `f_f_i` wins over `f_i`.
            let key = format!("{:04}{name}", 9999 - parts.len().min(9999));
            push(tag, key, format!("sub {} by {target};", inputs.join(" ")));
            continue;
        }
        let Some(wished) = wished else { continue };
        if !exported.contains(stem) {
            skipped.push(Skipped {
                glyph: name.to_owned(),
                reason: format!("there is no exported glyph {stem} to substitute"),
            });
            continue;
        }
        let Some(source) = spelled(stem) else {
            skipped.push(Skipped {
                glyph: name.to_owned(),
                reason: "feature code cannot spell the base glyph name".into(),
            });
            continue;
        };
        let rule = format!("sub {source} by {target};");
        match wished {
            Wish::Set(tag) => {
                push(&tag, name.to_owned(), rule);
                alternates
                    .entry(stem.to_owned())
                    .or_default()
                    .insert(target);
            }
            Wish::Alternate => {
                // salt takes the first alternate of each base (by name).
                if salt_bases.insert(stem.to_owned()) {
                    push("salt", stem.to_owned(), rule);
                }
                alternates
                    .entry(stem.to_owned())
                    .or_default()
                    .insert(target);
            }
            Wish::SmallCap => {
                let upper = by_name
                    .get(stem)
                    .and_then(|g| g.unicodes.first())
                    .and_then(|&cp| char::from_u32(cp))
                    .is_some_and(char::is_uppercase);
                push(if upper { "c2sc" } else { "smcp" }, name.to_owned(), rule);
                if !upper {
                    small_cap_from_capital(font, &by_name, stem, &target, &exported, &mut push);
                }
            }
            Wish::Single(tag) => push(tag, name.to_owned(), rule),
        }
    }

    let mut features = Vec::new();
    if !alternates.is_empty() {
        let rules = alternates
            .iter()
            .filter_map(|(base, targets)| {
                let source = spelled(base)?;
                let list: Vec<&str> = targets.iter().map(String::as_str).collect();
                Some(match list.as_slice() {
                    [one] => format!("sub {source} by {one};"),
                    many => format!("sub {source} from [{}];", many.join(" ")),
                })
            })
            .collect();
        features.push(GeneratedFeature {
            tag: "aalt".into(),
            rules,
        });
    }
    for (tag, set) in rules {
        features.push(GeneratedFeature {
            tag,
            rules: set.into_iter().map(|(_, rule)| rule).collect(),
        });
    }

    let mut fea = String::new();
    for system in DEFAULT_SYSTEMS {
        fea.push_str(system);
        fea.push('\n');
    }
    for feature in &features {
        write_feature(&mut fea, feature);
    }
    Generated {
        fea,
        features,
        skipped,
    }
}

/// For a small capital `l.sc` of a lowercase `l`, the `c2sc` rule from the
/// capital of `l` (by code point), unless that capital has its own `.sc`.
fn small_cap_from_capital(
    font: &Font,
    by_name: &HashMap<&str, &Glyph>,
    lower: &str,
    target: &str,
    exported: &HashSet<&str>,
    push: &mut impl FnMut(&str, String, String),
) {
    let Some(capital) = by_name
        .get(lower)
        .and_then(|g| g.unicodes.first())
        .and_then(|&cp| char::from_u32(cp))
        .and_then(|c| {
            let mut upper = c.to_uppercase();
            match (upper.next(), upper.next()) {
                (Some(u), None) if u != c => Some(u),
                _ => None,
            }
        })
    else {
        return;
    };
    let Some(capital) = font
        .glyphs
        .values()
        .find(|g| g.is_exported() && g.unicodes.contains(&u32::from(capital)))
    else {
        return;
    };
    if exported.contains(format!("{}.sc", capital.name).as_str()) {
        return;
    }
    if let Some(source) = spelled(&capital.name) {
        push(
            "c2sc",
            format!("{}.sc", capital.name),
            format!("sub {source} by {target};"),
        );
    }
}

fn write_feature(out: &mut String, feature: &GeneratedFeature) {
    let _ = writeln!(out, "\nfeature {} {{", feature.tag);
    for rule in &feature.rules {
        let _ = writeln!(out, "    {rule}");
    }
    let _ = writeln!(out, "}} {};", feature.tag);
}

/// The feature file `font` compiles with: the default language systems and
/// those of the hand-written code, the generated features (when automatic is
/// on) except those the code declares, and then the code.
///
/// # Errors
///
/// The diagnostics of the hand-written code, positioned in it, if it does
/// not compile against the exported glyphs; or those of the combined text
/// if only the combination fails.
pub fn combine(font: &Font) -> Result<String, Vec<Diagnostic>> {
    let names: Vec<&str> = font
        .glyph_order
        .iter()
        .filter_map(|id| font.glyphs.get(id))
        .filter(|glyph| glyph.is_exported())
        .map(|glyph| glyph.name.as_str())
        .collect();
    let code = font.features.code.as_str();
    if !code.trim().is_empty() {
        let problems = check(code, &names);
        if !problems.is_empty() {
            return Err(problems);
        }
    }
    let manual = manual_tags(code);
    let (systems, body) = split_language_systems(code);
    let mut header: Vec<String> = DEFAULT_SYSTEMS.iter().map(|s| (*s).to_owned()).collect();
    for system in systems {
        if !header.contains(&system) {
            header.push(system);
        }
    }
    let mut fea = header.join("\n");
    fea.push('\n');
    if font.features.automatic {
        for feature in generate(font).features {
            if !manual.contains(&feature.tag) {
                write_feature(&mut fea, &feature);
            }
        }
    }
    if !body.trim().is_empty() {
        fea.push('\n');
        fea.push_str(&body);
        if !body.ends_with('\n') {
            fea.push('\n');
        }
    }
    let problems = check(&fea, &names);
    if problems.is_empty() {
        Ok(fea)
    } else {
        Err(problems)
    }
}
