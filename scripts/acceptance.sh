#!/usr/bin/env bash
# Acceptance with external oracles (docs/04-roadmap.md).
# Milestone 1 (criteria 2 and 8): an AI agent builds "Forma Demo" through
# `forma mcp` (the stdio scenario test), then independent tools check the font
# it exported: OTS, HarfBuzz, fontTools, fontmake parity and fontspector.
# Milestone 2.6 (criteria 3 to 5): a font ready for apps, made over MCP from
# a mixed-case sheet, checked for one line height in CoreText, Chrome and
# HarfBuzz, the vertical metrics rule, its names and fontspector universal.
# Milestone 2 (criteria 3, 5 and 6): the image-to-font scenario and the
# complete unicase-es test font are built the same way and checked by OTS
# (TTF and WOFF2), HarfBuzz (every kerning pair), fontTools, Chrome (where one
# is installed) and fontspector.
# Milestone 3 (criteria 1 to 3, 5 and 6): "Gota Demo", an original liquid font
# drawn by code, and a mixed-case font from Patrick Hand (OFL) are built over
# MCP; HarfBuzz checks marks on anchors (mark, mkmk), ss01 and liga, fontTools
# the GDEF classes, OTS and fontspector opentype; the proof sheet is left for
# the owner to approve.
#
# Usage (from any folder):  scripts/acceptance.sh
#
# Python: $FORMA_ORACLE_PYTHON if set, else tools/oracle/.venv, else python3
# on the PATH. It needs the packages of tools/oracle/requirements.txt:
#   python3 -m venv tools/oracle/.venv
#   tools/oracle/.venv/bin/pip install -r tools/oracle/requirements.txt
# fontspector is optional: cargo install fontspector --locked
# With FORMA_REQUIRE_FONTSPECTOR=1 (CI sets it) a missing fontspector is a
# failure instead of a SKIPPED line, so a broken install cannot pass unnoticed.
# FORMA_REQUIRE_CHROME=1 (CI on Ubuntu): a missing Chrome is a failure.
# FORMA_SKIP_CHROME=1 (CI on macOS and Windows, no display): skip the Chrome
# load with a SKIPPED line. If both are set, REQUIRE wins.
#
# Artefacts go to out/acceptance/, which is recreated on every run.
set -euo pipefail
# Whatever stops the script (a failed step or die), the log ends with a verdict.
trap 'status=$?; ((status == 0)) || printf "\nACCEPTANCE FAILED (exit code %s)\n" "$status" >&2' EXIT

repo="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd -P)"
core="$repo/core"
out="$repo/out/acceptance"

step() { printf '\n==> %s\n' "$*"; }
die() {
  printf 'error: %s\n' "$*" >&2
  exit 1
}

if [[ -n "${FORMA_ORACLE_PYTHON:-}" ]]; then
  python="$FORMA_ORACLE_PYTHON"
elif [[ -x "$repo/tools/oracle/.venv/bin/python" ]]; then
  python="$repo/tools/oracle/.venv/bin/python"
elif command -v python3 >/dev/null 2>&1; then
  python="$(command -v python3)"
else
  die "no Python found: set FORMA_ORACLE_PYTHON or create tools/oracle/.venv"
fi

# The same head timestamps from both compilers (fontc and fontmake honour it).
export SOURCE_DATE_EPOCH=0

step "1/12 Build the release forma binary"
(cd "$core" && cargo build --release -p forma-cli --locked)
target_dir="$(cd "$core" && cargo metadata --format-version 1 --no-deps |
  "$python" -I -c 'import json, sys; print(json.load(sys.stdin)["target_directory"])')"
forma="$target_dir/release/forma"
[[ -x "$forma" ]] || die "the release binary is not at $forma"

step "2/12 Agent scenario over MCP stdio (artefacts in $out)"
rm -rf -- "$out"
mkdir -p -- "$out"
(cd "$core" && FORMA_ACCEPTANCE_OUT="$out" cargo test -p forma-cli --locked --test mcp_scenario)
for file in forma-demo.ttf forma-demo.woff2 forma-demo.forma expected.json; do
  [[ -s "$out/$file" ]] || die "the scenario did not write $out/$file"
done

step "3/12 Export the scenario document as a UFO"
"$forma" export "$out/forma-demo.forma" --format ufo -o "$out/forma-demo.ufo"

step "4/12 External oracles: OTS, HarfBuzz, fontTools, fontmake parity"
# Run from the artefact folder, never from inside the Python environment.
(cd "$out" && "$python" -I "$repo/tools/oracle/verify_font.py" \
  --ttf "$out/forma-demo.ttf" --expected "$out/expected.json" \
  --woff2 "$out/forma-demo.woff2" \
  --ufo "$out/forma-demo.ufo" --fontmake-parity --work-dir "$out/fontmake") ||
  die "the external oracles rejected the font (see above)"

step "5/12 fontspector (opentype profile)"
if command -v fontspector >/dev/null 2>&1; then
  version="$(fontspector --version)"
  echo "${version%%$'\n'*}"
  # Exit code 1 if any check ends in FAIL or worse (--error-code-on fail).
  (cd "$out" && fontspector --profile opentype --error-code-on fail \
    --json "$out/fontspector.json" "$out/forma-demo.ttf") ||
    die "fontspector reported a FAIL (report: $out/fontspector.json)"
elif [[ -n "${FORMA_REQUIRE_FONTSPECTOR:-}" && "${FORMA_REQUIRE_FONTSPECTOR}" != "0" ]]; then
  die "fontspector is required (FORMA_REQUIRE_FONTSPECTOR=${FORMA_REQUIRE_FONTSPECTOR}) but is not on the PATH; install it with: cargo install fontspector --locked"
else
  echo "fontspector: SKIPPED (not on the PATH; install it with: cargo install fontspector --locked)"
fi

step "6/12 Milestone 2 scenarios: image to font and the unicase-es font"
(cd "$core" && FORMA_ACCEPTANCE_OUT="$out" cargo test -p forma-cli --locked \
  --test mcp_scenario_hito2 --test unicase_font)
for file in hito2-specimen.ttf hito2-specimen.woff2 hito2-specimen.forma hito2-expected.json \
  unicase-es.ttf unicase-es.woff2 unicase-expected.json; do
  [[ -s "$out/$file" ]] || die "the milestone 2 tests did not write $out/$file"
done

step "7/12 External oracles for milestone 2: OTS, HarfBuzz, fontTools, Chrome"
for pair in "hito2-specimen:hito2-expected" "unicase-es:unicase-expected"; do
  font="${pair%%:*}"
  expected="${pair##*:}"
  (cd "$out" && "$python" -I "$repo/tools/oracle/verify_hito2.py" \
    --ttf "$out/$font.ttf" --woff2 "$out/$font.woff2" --expected "$out/$expected.json") ||
    die "the external oracles rejected $font (see above)"
done

step "8/12 fontspector on the milestone 2 fonts (opentype profile)"
if command -v fontspector >/dev/null 2>&1; then
  for font in hito2-specimen unicase-es; do
    (cd "$out" && fontspector --profile opentype --error-code-on fail \
      --json "$out/fontspector-$font.json" "$out/$font.ttf") ||
      die "fontspector reported a FAIL on $font (report: $out/fontspector-$font.json)"
  done
elif [[ -n "${FORMA_REQUIRE_FONTSPECTOR:-}" && "${FORMA_REQUIRE_FONTSPECTOR}" != "0" ]]; then
  die "fontspector is required (FORMA_REQUIRE_FONTSPECTOR=${FORMA_REQUIRE_FONTSPECTOR}) but is not on the PATH"
else
  echo "fontspector: SKIPPED (not on the PATH)"
fi

step "9/12 Milestone 2.6 scenario: a font ready for apps (artefacts in $out)"
(cd "$core" && FORMA_ACCEPTANCE_OUT="$out" cargo test -p forma-cli --locked \
  --test mcp_scenario_hito2_6)
for file in hito2-6.ttf hito2-6.woff2 hito2-6-expected.json; do
  [[ -s "$out/$file" ]] || die "the milestone 2.6 scenario did not write $out/$file"
done

step "10/12 Line height in CoreText, Chrome and HarfBuzz; fontspector universal"
(cd "$out" && "$python" -I "$repo/tools/oracle/verify_hito2_6.py" \
  --ttf "$out/hito2-6.ttf" --woff2 "$out/hito2-6.woff2" \
  --expected "$out/hito2-6-expected.json") ||
  die "the milestone 2.6 oracles rejected the font (see above)"

step "11/12 Milestone 3 scenario: Gota Demo and marks by anchors (artefacts in $out)"
(cd "$core" && FORMA_ACCEPTANCE_OUT="$out" cargo test -p forma-cli --locked \
  --test mcp_scenario_hito3)
for file in hito3-gota.ttf hito3-gota.woff2 hito3-gota-expected.json \
  hito3-latin.ttf hito3-latin-expected.json hito3-proof.html; do
  [[ -s "$out/$file" ]] || die "the milestone 3 scenario did not write $out/$file"
done

step "12/12 HarfBuzz marks and substitutions, GDEF, OTS, fontspector opentype"
(cd "$out" && "$python" -I "$repo/tools/oracle/verify_hito3.py" \
  --ttf "$out/hito3-gota.ttf" --expected "$out/hito3-gota-expected.json" \
  --ttf "$out/hito3-latin.ttf" --expected "$out/hito3-latin-expected.json") ||
  die "the milestone 3 oracles rejected a font (see above)"
echo "Proof sheet for the owner: $out/hito3-proof.html"

printf '\nACCEPTANCE OK\n'
