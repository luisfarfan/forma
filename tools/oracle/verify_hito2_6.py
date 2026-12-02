"""External oracle checks for the fonts of milestone 2.6 (production fonts:
docs/superpowers/specs/2026-12-01-hito2-6-fuente-lista-para-produccion-design.md,
criteria 3, 4 and 5).

Usage (an isolated interpreter that has tools/oracle/requirements.txt):

    python -I verify_hito2_6.py --ttf X.ttf --woff2 X.woff2 --expected X-expected.json

`expected.json` is written by `mcp_scenario_hito2_6.rs`: family, upm,
fs_type, names {id: text} (name 5 is compared by its start, since fontc
appends its own stamp) and sample (text drawn in Chrome).

Checks:

1. OTS accepts the TTF and the WOFF2.
2. fontTools, the vertical metrics rule (ADR 0012): hhea ascender and
   descender equal OS/2 typo ones, both line gaps are 0, fsSelection has
   USE_TYPO_METRICS (bit 7), usWinAscent/usWinDescent equal head yMax/-yMin;
   no letter or digit goes above the ascender or below the descender; fsType
   and the expected name records; a gasp table.
3. CoreText (macOS): ascent + descent + leading at a size of one em equals
   the hhea line (ascender - descender + lineGap) within 1 unit.
4. Chrome: a block of `line-height: normal` at a font size of one em, in
   pixels, is as tall as the hhea line within 1 unit. Same Chrome discovery
   and FORMA_SKIP_CHROME / FORMA_REQUIRE_CHROME rules as verify_hito2.py.
5. HarfBuzz: the font extents (ascender - descender + line gap) equal the
   hhea line exactly.
6. fontspector `--profile universal` (if on the PATH; required with
   FORMA_REQUIRE_FONTSPECTOR): no FAIL or ERROR, and every WARN is in
   ALLOWED_WARNINGS.

Exits 0 only if every check passes, 1 if one fails, 2 on a usage error or a
missing package.
"""

from __future__ import annotations

import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import unicodedata
from pathlib import Path

# `python -I` leaves the script's folder off sys.path: the shared helpers of
# the milestone 2 oracle are imported from it explicitly.
sys.path.insert(0, str(Path(__file__).resolve().parent))

try:
    import uharfbuzz as hb
    from fontTools.ttLib import TTFont
    from verify_hito2 import Check, _kill_tree, check_ots, find_chrome
except ImportError as error:  # pragma: no cover - environment problem
    print(f"verify_hito2_6: missing package ({error}); install tools/oracle/requirements.txt",
          file=sys.stderr)
    sys.exit(2)

MARKER = "FORMA_LINE_CHECK"
USE_TYPO_METRICS = 1 << 7
TOLERANCE = 1.0

# fontspector `universal` warnings that are expected for a FORMA font, each
# with why it is acceptable.
ALLOWED_WARNINGS = {
    # A static font of one style: STAT is for variable fonts and families.
    "opentype/STAT/ital_axis": "STAT is not written for a single static style",
    # The Indian rupee is outside the latin profiles.
    "rupee": "U+20B9 is outside latin-es-en and latin-west",
    # Looks the family name up on a web service: not run offline.
    "fontdata_namecheck": "needs the network",
    # WWS names (IDs 21/22) only matter for families beyond weight/width/slope.
    "opentype/fsselection_wws": "a single style has no WWS family to declare",
    # Synthesized math signs follow the drawing's widths, not a tabular one.
    "math_signs_width": "math signs keep the drawn style's widths",
}

HERE = Path(__file__).resolve().parent


def hhea_line(font: TTFont) -> float:
    hhea = font["hhea"]
    return float(hhea.ascent - hhea.descent + hhea.lineGap)


def check_rules(check: Check, font: TTFont, expected: dict) -> None:
    hhea, os2, head = font["hhea"], font["OS/2"], font["head"]
    if hhea.ascent != os2.sTypoAscender or hhea.descent != os2.sTypoDescender:
        check.fail(f"hhea {hhea.ascent}/{hhea.descent} != typo "
                   f"{os2.sTypoAscender}/{os2.sTypoDescender}")
    if hhea.lineGap != 0 or os2.sTypoLineGap != 0:
        check.fail(f"line gaps hhea {hhea.lineGap}, typo {os2.sTypoLineGap} (must be 0)")
    if not os2.fsSelection & USE_TYPO_METRICS:
        check.fail("fsSelection lacks USE_TYPO_METRICS (bit 7)")
    if os2.usWinAscent != head.yMax or os2.usWinDescent != -min(head.yMin, 0):
        check.fail(f"win {os2.usWinAscent}/{os2.usWinDescent} != head bbox "
                   f"{head.yMax}/{-min(head.yMin, 0)}")
    check.notes.append(f"line {hhea_line(font):.0f}")
    # No letter or digit outside the line.
    if "glyf" in font:
        glyf = font["glyf"]
        outside = []
        seen = set()
        for code, name in sorted(font.getBestCmap().items()):
            if unicodedata.category(chr(code))[0] not in "LN" or name in seen:
                continue
            seen.add(name)
            glyph = glyf[name]
            if glyph.numberOfContours == 0:
                continue
            glyph.recalcBounds(glyf)
            if glyph.yMax > hhea.ascent or glyph.yMin < hhea.descent:
                outside.append(f"{name} ({glyph.yMin}..{glyph.yMax})")
        if outside:
            check.fail(f"outside the line {hhea.descent}..{hhea.ascent}: "
                       + ", ".join(outside[:20]))
    fs_type = expected.get("fs_type", 0)
    if os2.fsType != fs_type:
        check.fail(f"fsType {os2.fsType}, expected {fs_type}")
    names = font["name"]
    for key, text in expected.get("names", {}).items():
        found = names.getDebugName(int(key))
        if found is None:
            check.fail(f"name {key} is missing")
        elif int(key) == 5 and not found.startswith(text):
            check.fail(f"name 5 {found!r} does not start with {text!r}")
        elif int(key) != 5 and found != text:
            check.fail(f"name {key} {found!r} != {text!r}")
    if "gasp" not in font:
        check.fail("no gasp table")


def check_coretext(check: Check, ttf: Path, line: float) -> bool:
    """Returns False where CoreText does not exist (the check is skipped)."""
    swift = shutil.which("swift")
    if sys.platform != "darwin" or swift is None:
        return False
    result = subprocess.run(
        [swift, str(HERE / "coretext_metrics.swift"), str(ttf)],
        capture_output=True, text=True, timeout=300, check=False,
    )
    if result.returncode != 0:
        check.fail(f"coretext_metrics failed ({result.returncode}): {result.stderr.strip()}")
        return True
    metrics = json.loads(result.stdout)
    total = metrics["ascent"] + metrics["descent"] + metrics["leading"]
    check.notes.append(f"{total:.2f}")
    if abs(total - line) > TOLERANCE:
        check.fail(f"CoreText line {total:.2f} != hhea line {line:.0f} (ascent "
                   f"{metrics['ascent']:.2f}, descent {metrics['descent']:.2f}, "
                   f"leading {metrics['leading']:.2f})")
    return True


def check_chrome_line(check: Check, woff2: Path, upm: int, line: float, sample: str) -> bool:
    """Returns False if no browser exists (the check is skipped)."""
    chrome = find_chrome()
    if chrome is None:
        return False
    with tempfile.TemporaryDirectory(prefix="forma-chrome-") as folder:
        work = Path(folder)
        shutil.copyfile(woff2, work / "font.woff2")
        page = work / "page.html"
        text = json.dumps(sample)
        page.write_text(
            f"""<!doctype html><meta charset="utf-8">
<style>@font-face {{ font-family: "FormaLine"; src: url("font.woff2") format("woff2"); }}
body {{ margin: 0; }}
#t {{ font-family: "FormaLine"; font-size: {upm}px; line-height: normal; white-space: nowrap; }}</style>
<body><div id="t"></div><pre id="r">pending</pre>
<script>
var t = document.getElementById('t');
t.textContent = {text};
document.fonts.load('{upm}px "FormaLine"', {text}).then(function (faces) {{
  var loaded = faces.length > 0 && document.fonts.check('{upm}px "FormaLine"', {text});
  document.getElementById('r').textContent =
    '{MARKER}=' + loaded + ' ' + t.getBoundingClientRect().height;
}}).catch(function (error) {{
  document.getElementById('r').textContent = '{MARKER}=error ' + error;
}});
</script>""",
            encoding="utf-8",
        )
        profile = tempfile.mkdtemp(prefix="profile-", dir=work)
        command = [
            chrome, "--headless=new", "--disable-gpu", "--disable-extensions",
            "--disable-background-networking", "--disable-sync", "--metrics-recording-only",
            "--no-first-run", "--no-default-browser-check", "--password-store=basic",
            "--allow-file-access-from-files", f"--user-data-dir={profile}",
            "--virtual-time-budget=5000", "--dump-dom", page.as_uri(),
        ]
        if sys.platform == "darwin":
            command.insert(1, "--use-mock-keychain")
        if sys.platform.startswith("linux"):
            command.insert(1, "--no-sandbox")
        spawn: dict = {}
        if os.name == "posix":
            spawn["start_new_session"] = True
        else:
            spawn["creationflags"] = subprocess.CREATE_NEW_PROCESS_GROUP
        out_file, err_file = work / "stdout.txt", work / "stderr.txt"
        with open(out_file, "wb") as out, open(err_file, "wb") as err:
            proc = subprocess.Popen(command, stdin=subprocess.DEVNULL, stdout=out,
                                    stderr=err, **spawn)
            try:
                proc.wait(timeout=120)
            except subprocess.TimeoutExpired:
                _kill_tree(proc)
                check.fail("Chrome did not finish within 120 s")
                return True
        dom = out_file.read_text(encoding="utf-8", errors="replace")
        found = re.search(MARKER + r"=(\S+) ([0-9.]+)", dom)
        if found is None or found.group(1) != "true":
            marker = next((l.strip() for l in dom.splitlines() if MARKER in l), "no marker")
            check.fail(f"the font did not load in Chrome: {marker}")
            return True
        height = float(found.group(2))
        check.notes.append(f"{Path(chrome).name} {height:.2f}")
        if abs(height - line) > TOLERANCE:
            check.fail(f"Chrome line {height:.2f} != hhea line {line:.0f}")
    return True


def check_harfbuzz(check: Check, ttf: Path, line: float) -> None:
    face = hb.Face(hb.Blob.from_file_path(str(ttf)))
    extents = hb.Font(face).get_font_extents("ltr")
    total = extents.ascender - extents.descender + extents.line_gap
    check.notes.append(f"{total}")
    if total != line:
        check.fail(f"HarfBuzz extents {extents.ascender}/{extents.descender}/"
                   f"{extents.line_gap} give {total}, hhea line {line:.0f}")


def check_fontspector(check: Check, ttf: Path, work: Path) -> bool:
    """Returns False if fontspector is not on the PATH (the check is skipped)."""
    fontspector = shutil.which("fontspector")
    if fontspector is None:
        return False
    report = work / f"fontspector-universal-{ttf.stem}.json"
    subprocess.run(
        [fontspector, "--profile", "universal", "--json", str(report), str(ttf)],
        capture_output=True, timeout=600, check=False,
    )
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
                messages = [s.get("message", "") for s in item.get("subresults", [])
                            if s.get("severity") not in ("PASS", "SKIP", "INFO")]
                detail = (messages[0] if messages else "")[:160]
                if status in ("FAIL", "ERROR", "FATAL"):
                    check.fail(f"{status} {check_id}: {detail}")
                elif status == "WARN" and check_id not in ALLOWED_WARNINGS:
                    check.fail(f"WARN not allowed {check_id}: {detail}")
    check.notes.append(", ".join(f"{k} {v}" for k, v in sorted(counts.items())))
    return True


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--ttf", required=True, type=Path)
    parser.add_argument("--woff2", required=True, type=Path)
    parser.add_argument("--expected", required=True, type=Path)
    args = parser.parse_args()
    for path in (args.ttf, args.woff2, args.expected):
        if not path.is_file():
            print(f"verify_hito2_6: {path} does not exist", file=sys.stderr)
            return 2
    expected = json.loads(args.expected.read_text(encoding="utf-8"))
    font = TTFont(str(args.ttf))
    line = hhea_line(font)
    upm = font["head"].unitsPerEm
    print(f"verify_hito2_6: {args.ttf.name} (HarfBuzz {hb.version_string()})")

    ok = True
    ots_check = Check("OTS (TTF and WOFF2)")
    check_ots(ots_check, args.ttf, args.woff2)
    ok &= ots_check.report()
    rules = Check("fontTools: vertical metrics rule, fsType, names, gasp")
    check_rules(rules, font, expected)
    ok &= rules.report()
    coretext = Check("CoreText line height")
    if check_coretext(coretext, args.ttf, line):
        ok &= coretext.report()
    else:
        print("[SKIPPED] CoreText line height (not macOS, or no swift)")
    chrome = Check("Chrome line height")
    if os.environ.get("FORMA_SKIP_CHROME") and not os.environ.get("FORMA_REQUIRE_CHROME"):
        print("[SKIPPED] Chrome line height (FORMA_SKIP_CHROME)")
    elif check_chrome_line(chrome, args.woff2, upm, line, expected.get("sample", "H")):
        ok &= chrome.report()
    elif os.environ.get("FORMA_REQUIRE_CHROME"):
        chrome.fail("no Chrome found and FORMA_REQUIRE_CHROME is set")
        ok &= chrome.report()
    else:
        print("[SKIPPED] Chrome line height (no Chrome found)")
    harfbuzz = Check("HarfBuzz font extents")
    check_harfbuzz(harfbuzz, args.ttf, line)
    ok &= harfbuzz.report()
    spector = Check("fontspector universal (no FAIL, allowed WARN only)")
    if check_fontspector(spector, args.ttf, args.ttf.parent):
        ok &= spector.report()
    elif os.environ.get("FORMA_REQUIRE_FONTSPECTOR", "0") not in ("", "0"):
        spector.fail("fontspector is required but is not on the PATH")
        ok &= spector.report()
    else:
        print("[SKIPPED] fontspector universal (not on the PATH)")
    print("verify_hito2_6: " + ("PASS" if ok else "FAIL"))
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
