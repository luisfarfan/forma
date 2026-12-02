"""External oracle checks for the fonts of milestone 3 (anchors, features and
shaping: docs/superpowers/specs/2026-12-02-hito3-anclas-y-features-design.md,
criteria 1, 2, 3 and 5).

Usage (an isolated interpreter that has tools/oracle/requirements.txt):

    python -I verify_hito3.py --ttf X.ttf --expected X-expected.json [--ttf Y.ttf --expected Y.json]

Each `expected.json` is written by `mcp_scenario_hito3.rs`:

- `marks`: shaping cases {text, glyphs, positions: [[x_offset, y_offset], ...]}
  whose positions FORMA computed from the anchors (base anchor minus mark
  anchor, stacked on the previous mark for mkmk). HarfBuzz must give the same
  glyphs and positions within 1 unit (criteria 1 and 2).
- `substitutions`: {text, features, glyphs} (criterion 3: ss01, liga, -liga).
- `marks_gdef` and `ligatures_gdef`: glyph names whose GDEF class must be 3
  (mark) and 2 (ligature) (criterion 5).
- `aalt`: whether GSUB must have an `aalt` feature.

Checks: OTS accepts each font; HarfBuzz shaping; fontTools GDEF and GSUB;
fontspector `--profile opentype` (if on the PATH; required with
FORMA_REQUIRE_FONTSPECTOR) with no FAIL or ERROR.

Exits 0 only if every check passes, 1 if one fails, 2 on a usage error or a
missing package.
"""

from __future__ import annotations

import argparse
import json
import os
import shutil
import subprocess
import sys
from pathlib import Path

# `python -I` leaves the script's folder off sys.path: the shared helpers of
# the milestone 2 oracle are imported from it explicitly.
sys.path.insert(0, str(Path(__file__).resolve().parent))

try:
    import uharfbuzz as hb
    from fontTools.ttLib import TTFont
    from verify_hito2 import Check, check_ots
except ImportError as error:  # pragma: no cover - environment problem
    print(f"verify_hito3: missing package ({error}); install tools/oracle/requirements.txt",
          file=sys.stderr)
    sys.exit(2)

TOLERANCE = 1


def shape(ttf: Path, text: str, features: str) -> list[tuple[str, int, int]]:
    """The glyph names and (x_offset, y_offset) HarfBuzz gives `text`."""
    face = hb.Face(hb.Blob.from_file_path(str(ttf)))
    font = hb.Font(face)  # scale = units per em: positions in font units
    buf = hb.Buffer()
    buf.add_str(text)
    buf.guess_segment_properties()
    settings = {}
    for setting in features.split(","):
        setting = setting.strip()
        if not setting:
            continue
        if setting.startswith("-"):
            settings[setting[1:]] = False
        else:
            settings[setting.lstrip("+")] = True
    hb.shape(font, buf, settings)
    names = []
    for info, pos in zip(buf.glyph_infos, buf.glyph_positions):
        names.append((font.glyph_to_string(info.codepoint), pos.x_offset, pos.y_offset))
    return names


def check_marks(check: Check, ttf: Path, expected: dict) -> None:
    for case in expected.get("marks", []):
        shaped = shape(ttf, case["text"], case.get("features", ""))
        names = [name for name, _, _ in shaped]
        if names != case["glyphs"]:
            check.fail(f"{case['text']!r}: glyphs {names}, expected {case['glyphs']}")
            continue
        for (name, dx, dy), (ex, ey) in zip(shaped, case["positions"]):
            if abs(dx - ex) > TOLERANCE or abs(dy - ey) > TOLERANCE:
                check.fail(f"{case['text']!r}: {name} at ({dx}, {dy}), anchors say ({ex}, {ey})")
        check.notes.append(case["text"].encode("unicode_escape").decode())


def check_substitutions(check: Check, ttf: Path, expected: dict) -> None:
    for case in expected.get("substitutions", []):
        names = [name for name, _, _ in shape(ttf, case["text"], case.get("features", ""))]
        if names != case["glyphs"]:
            check.fail(f"{case['text']!r} with {case.get('features') or 'defaults'}: {names}, "
                       f"expected {case['glyphs']}")
        else:
            check.notes.append(f"{case['text']}:{case.get('features') or 'default'}")


def check_tables(check: Check, font: TTFont, expected: dict) -> None:
    if "GDEF" not in font or font["GDEF"].table.GlyphClassDef is None:
        check.fail("no GDEF glyph classes")
        return
    classes = font["GDEF"].table.GlyphClassDef.classDefs
    for name in expected.get("marks_gdef", []):
        if classes.get(name) != 3:
            check.fail(f"{name} has GDEF class {classes.get(name)}, expected 3 (mark)")
    for name in expected.get("ligatures_gdef", []):
        if classes.get(name) != 2:
            check.fail(f"{name} has GDEF class {classes.get(name)}, expected 2 (ligature)")
    if "GPOS" not in font:
        check.fail("no GPOS table")
    else:
        tags = {r.FeatureTag for r in font["GPOS"].table.FeatureList.FeatureRecord}
        for tag in ("mark", "mkmk"):
            if tag not in tags:
                check.fail(f"GPOS lacks {tag}")
    if expected.get("aalt"):
        tags = set()
        if "GSUB" in font:
            tags = {r.FeatureTag for r in font["GSUB"].table.FeatureList.FeatureRecord}
        if "aalt" not in tags:
            check.fail("GSUB lacks aalt")
    marks = len(expected.get("marks_gdef", []))
    ligatures = len(expected.get("ligatures_gdef", []))
    check.notes.append(f"{marks} marks, {ligatures} ligatures")


def check_fontspector(check: Check, ttf: Path) -> bool:
    """Returns False when fontspector is not on the PATH (the check is skipped)."""
    tool = shutil.which("fontspector")
    if tool is None:
        return False
    report = ttf.parent / f"fontspector-opentype-{ttf.stem}.json"
    subprocess.run([tool, "--profile", "opentype", "--json", str(report), str(ttf)],
                   capture_output=True, timeout=600, check=False)
    if not report.is_file():
        check.fail("fontspector wrote no report")
        return True
    results = json.loads(report.read_text(encoding="utf-8"))["results"]
    counts: dict[str, int] = {}
    for sections in results.values():
        for checks in sections.values():
            for item in checks:
                status, check_id = item["worst_status"], item["check_id"]
                counts[status] = counts.get(status, 0) + 1
                if status in ("FAIL", "ERROR", "FATAL"):
                    messages = [s.get("message", "") for s in item.get("subresults", [])
                                if s.get("severity") not in ("PASS", "SKIP", "INFO")]
                    check.fail(f"{status} {check_id}: {(messages[0] if messages else '')[:160]}")
    check.notes.append(", ".join(f"{k} {v}" for k, v in sorted(counts.items())))
    return True


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--ttf", action="append", required=True, type=Path)
    parser.add_argument("--expected", action="append", required=True, type=Path)
    args = parser.parse_args()
    if len(args.ttf) != len(args.expected):
        print("give one --expected per --ttf", file=sys.stderr)
        return 2
    ok = True
    for ttf, expected_path in zip(args.ttf, args.expected):
        expected = json.loads(expected_path.read_text(encoding="utf-8"))
        font = TTFont(str(ttf))
        print(f"== {ttf.name}")
        checks = []
        ots_check = Check("OTS")
        check_ots(ots_check, ttf)
        checks.append(ots_check)
        marks = Check("HarfBuzz marks on anchors (criteria 1 and 2)")
        check_marks(marks, ttf, expected)
        checks.append(marks)
        subs = Check("HarfBuzz substitutions (criterion 3)")
        check_substitutions(subs, ttf, expected)
        checks.append(subs)
        tables = Check("fontTools GDEF, GPOS and GSUB (criterion 5)")
        check_tables(tables, font, expected)
        checks.append(tables)
        spector = Check("fontspector --profile opentype")
        if check_fontspector(spector, ttf):
            checks.append(spector)
        elif os.environ.get("FORMA_REQUIRE_FONTSPECTOR"):
            spector.fail("fontspector is required but not on the PATH")
            checks.append(spector)
        else:
            print("[skip] fontspector (not on the PATH)")
        for check in checks:
            ok = check.report() and ok
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
