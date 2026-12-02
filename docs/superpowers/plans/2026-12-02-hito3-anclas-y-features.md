# Hito 3 — Anclas y features: plan de implementación

> **Para agentes:** se ejecuta en línea, por bloques de dependencia, directo en `main` (superpowers:executing-plans; memoria "execution in blocks"). TDD en cada paso, con una revisión independiente al final.

- **Objetivo:** anclas en el modelo, composición y `mark`/`mkmk` por anclas, features automáticas y FEA manual validado, shaping con harfrust, y una fuente original líquida construida por MCP.
- **Arquitectura:**
  - el modelo v5 guarda las anclas y el FEA;
  - `forma-features` (nueva) decide las categorías, genera y valida el FEA;
  - el UFO de exportación lleva anclas, categorías y `features.fea`, y fontc genera `kern`, `mark` y `mkmk`;
  - el motor expone 6 herramientas nuevas y extiende cuatro.
- **Stack:** Rust (workspace `core/`), fontc 1.0, fea-rs 1.0, harfrust 0.16.2 y el oráculo Python (`tools/oracle/.venv`: uharfbuzz, fontTools).
- **Especificación:** `docs/superpowers/specs/2026-12-02-hito3-anclas-y-features-design.md` (vinculante) y ADR 0013.

## Restricciones globales

- Sin `unwrap`/`expect` en código de librería; errores con `thiserror`; `#[non_exhaustive]` en los enums públicos que crecen.
- Schemas MCP con `schemars`. El snapshot de `tools/list` cambia solo de forma aditiva y se explica.
- Los tests usan imágenes generadas por código y fuentes OFL. Nunca el dibujo de la hermana.
- Código y commits en inglés; documentos en español. Los commits terminan con `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- `export PATH="$HOME/.cargo/bin:$PATH"`. Clippy con `-D warnings` y la suite completa antes de cada push.
- Límites (§6 de la especificación): FEA ≤ 256 KiB, ≤ 50 diagnósticos, ≤ 64 anclas por capa, `text_shape` ≤ 1024 caracteres y ≤ 32 features, `include` prohibido.

## Foco de la revisión

1. Un FEA que nombra un glifo luego borrado o renombrado: `validate` da `features.invalid` y la exportación da `FEA_INVALID`; nunca exporta en silencio sin features.
2. Una marca sin `_x`, o una base sin `x`, en `glyph_compose` con `position: anchor`: da `ANCHOR_MISSING`, sin pánico ni glifo a medias.
3. Recomponer o volver a trazar la base después de componer: las anclas propagadas siguen a la base (`font_from_image` recompone).
4. Anclas en glifos no exportados o rechazados: no entran al UFO ni a `GDEF`.
5. Un FEA con `include` escondido en comentarios o cadenas: solo se rechaza el `include` real, analizado por fea-rs.

---

## Bloque A — Modelo y formato v5

### Tarea 1: Anclas y features en `forma-model`

**Archivos:**
- `crates/forma-model/src/{glyph.rs, font.rs, ids.rs, lib.rs}`: `Anchor`, `Layer.anchors`, `Features` y `EntityKey::Features`.
- Tests en los mismos módulos.

**Interfaces que produce:**
- `pub struct Anchor { pub name: String, pub x: f64, pub y: f64 }`.
- `Layer.anchors: Vec<Anchor>`, con `#[serde(default, skip_serializing_if = "Vec::is_empty")]`.
- `pub struct Features { pub code: String, pub automatic: bool }`, con `Default` = `{"", true}`.
- `Font.features: Features`, omitido cuando es el valor por defecto.
- `pub fn is_valid_anchor_name(&str) -> bool`.
- `ModelError::{InvalidAnchor, DuplicateAnchor, TooManyAnchors}`, comprobados en `Font::validate`.
- `pub const MAX_ANCHORS_PER_LAYER: usize = 64` y `pub const MAX_FEATURE_CODE_BYTES: usize = 262_144`.

**Tests:** `anchors_round_trip_through_json`, `anchor_names_follow_the_glyph_name_rules`, `duplicate_anchor_in_a_layer_is_rejected`, `non_finite_anchor_is_rejected`, `features_default_is_omitted_from_json`.

### Tarea 2: Formato v5 en `forma-store`

**Archivos:** `crates/forma-store/src/{parts.rs, package.rs, sqlite.rs, backup.rs}` y sus tests.

**Requisitos:**
- `FORMAT_VERSION = 5` y `READABLE_VERSIONS = [1, 2, 3, 4, 5]`.
- La migración v4 → v5 es la identidad sobre el JSON: los campos nuevos son opcionales.
- La primera vez que se guarda un v4 como v5, se respalda como `<archivo>.v4.bak`.
- Las anclas viajan en el documento de cada glifo; las features, en el de la fuente.
- **Tests:**
  - `v4_document_opens_and_saves_as_v5_with_backup` (`.forma` y `.formapackage`);
  - `anchors_and_features_survive_save_and_load` (los dos formatos);
  - `a_v6_document_is_rejected`.

### Tarea 3: Comandos `SetAnchors` y `SetFeatures` en `forma-edit`

**Archivos:** `crates/forma-edit/src/{command.rs, apply.rs, diff.rs}`.

**Interfaces que produce:**
- `Command::SetAnchors { glyph: GlyphRef, master: Option<MasterId>, anchors: Vec<Anchor> }`, que reemplaza el conjunto, toca `Glyph(id)` y no es un cambio de diseño.
- `Command::SetFeatures { code: Option<String>, automatic: Option<bool> }`, que toca `Features`.

**Tests:** `setting_anchors_keeps_an_approval`, `set_anchors_on_a_missing_master_layer_fails`, `set_features_touches_only_the_features_entity`, `set_features_undo_restores_the_code`.

**Commit del bloque A:** `feat(model): anchors and feature code, format v5`.

---

## Bloque B — `forma-features` y exportación

### Tarea 4: Crate `forma-features`

**Archivos:**
- `crates/forma-features/{Cargo.toml, src/lib.rs, src/categories.rs, src/generate.rs, src/check.rs}`;
- `tests/fixtures/fea/{valid,invalid}/*.fea`;
- `crates/forma-features/tests/corpus.rs`.

Dependencias: `forma-model` y `fea-rs` 1.0 (`default-features = false`, si compila así).

**Interfaces que produce:**
- `pub enum Category { Base, Mark, Ligature }` y `pub fn categories(font: &Font) -> BTreeMap<String, Category>` (solo glifos exportados; reglas de §5.3).
- `pub struct Generated { pub fea: String, pub features: Vec<GeneratedFeature>, pub skipped: Vec<Skipped> }`, con `GeneratedFeature { tag, rules: Vec<String> }` y `Skipped { glyph, reason }`.
- `pub fn generate(font: &Font) -> Generated` (§5.4), determinista y ordenado por tag y por nombre.
- `pub struct Diagnostic { pub line: u32, pub column: u32, pub message: String }`.
- `pub fn check(code: &str, glyph_names: &[&str]) -> Vec<Diagnostic>`. Analiza y valida con fea-rs. Un `include` da un diagnóstico propio, "include is not allowed", en su posición. Tope de 50.
- `pub fn manual_tags(code: &str) -> BTreeSet<String>`, los tags de los bloques `feature` del manual.
- `pub fn combine(font: &Font) -> Result<String, Vec<Diagnostic>>`. Une el automático, sin los tags manuales, con el manual, fusionando los `languagesystem`. Valida el resultado.

**Tests:**
- `marks_ligatures_and_bases_get_their_category`;
- `suffixes_generate_their_features` (una tabla por patrón de §5.4);
- `ligatures_longest_first`;
- `alternate_without_base_is_skipped`;
- `manual_feature_replaces_automatic_tag`;
- `include_is_rejected_with_position`;
- `corpus_valid_fea_has_no_diagnostics` (30);
- `corpus_invalid_fea_reports_line_and_column` (10; cada archivo declara en su primera línea `# expect: L:C`).

### Tarea 5: UFO y compilación

**Archivos:** `crates/forma-interop/src/ufo.rs` y `crates/forma-compile/src/{preflight.rs, lib.rs}`.

**Requisitos:**
- El UFO lleva las anclas de la capa del master, `features.fea` = `combine(font)` y `public.openTypeCategories` para cada glifo exportado. Las marcas van con `advance` 0.
- El preflight da `CompileError::Features(Vec<Diagnostic>)` si `combine` falla.
- **Tests** (con read-fonts sobre el binario):
  - `compiled_font_has_mark_lookups_from_anchors`;
  - `gdef_classes_follow_forma_categories`;
  - `marks_export_with_zero_advance`;
  - `liga_and_ss01_come_from_names`;
  - `invalid_stored_fea_fails_the_compilation`.

**Commit del bloque B:** `feat(features): categories, generated features and FEA checks at export`.

---

## Bloque C — Herramientas del motor

### Tarea 6: `anchor_set`, `anchors_auto` y `glyph_get`

**Archivos:**
- `crates/forma-engine/src/tools/anchors.rs` (nuevo);
- `registry.rs`, `edit_batch.rs` y `glyphs.rs` (`glyph_get` devuelve `anchors` por master);
- `crates/forma-engine/tests/anchors.rs`.

**Interfaces que produce:**
- `pub(crate) fn auto_anchors(font: &Font, master: MasterId, glyph: &Glyph) -> Vec<Anchor>`, con las reglas de §5.1 y `gap = round(0.04 · upm)`.
- Una marca es un glifo con `_x`, o un nombre que termina en `comb`, con o sin sufijo, o con un código Unicode Mn. Se reconoce con `char::is_mark`, si existe en la versión de la toolchain; si no, con una tabla de los rangos U+0300–U+036F.

**Tests:**
- `anchor_set_upserts_and_removes`;
- `anchors_auto_places_bases_and_marks_by_box`;
- `anchors_auto_keeps_existing_unless_replace`;
- `ligature_gets_numbered_anchors`;
- `glyph_get_lists_anchors`.

### Tarea 7: `glyph_compose` por anclas

**Archivos:** `crates/forma-engine/src/tools/components.rs` y `errors.rs` (`ANCHOR_MISSING`).

**Requisitos:**
- `MarkPosition::Anchor` y `MarkPlacement.anchor: Option<String>`.
- Enganche con `mkmk` y anclas propagadas (§5.2).
- **Tests:**
  - `compose_by_anchor_matches_compose_above` (las coordenadas son idénticas a `above` con anclas automáticas);
  - `second_mark_stacks_on_first_mark_top`;
  - `composite_carries_propagated_anchors`;
  - `missing_anchor_is_anchor_missing`.

### Tarea 8: Features y `validate`

**Archivos:**
- `crates/forma-engine/src/tools/features.rs` (nuevo);
- `crates/forma-validate/src/*` (`features.invalid` y `anchors.mark_unattached`);
- el mapeo de `CompileError::Features` a `FEA_INVALID` en la exportación.

**Tests:**
- `features_set_rejects_invalid_code_and_keeps_document`;
- `features_set_rejects_include`;
- `features_get_lists_origins`;
- `features_generate_does_not_change_the_document`;
- `deleting_a_glyph_used_by_fea_makes_validate_fail_and_export_fea_invalid`;
- `mark_without_base_anchor_warns`.

### Tarea 9: `text_shape` y `preview_text` con shaping

**Archivos:**
- `crates/forma-render/src/shaped.rs` (nuevo; dependencia `harfrust`);
- `crates/forma-engine/src/tools/{shape.rs, preview.rs}`.

**Requisitos:**
- **Shaping:** compila el TTF en memoria con `forma-compile`, aplica harfrust con las features pedidas y mapea cada GID a su nombre de glifo.
- **Nombres:** salen de la tabla `post` del binario. Si fontc no la escribe en formato 2, se usa el orden de glifos del preflight; se verifica en el paso RED.
- **`preview_text` con `shape: true`:** dibuja los contornos del modelo en las posiciones del shaping.

**Tests:**
- `text_shape_applies_liga_and_ss01`;
- `text_shape_positions_mark_by_anchors`;
- `text_shape_limits`;
- `preview_text_shape_draws_the_ligature` (el ancho de la imagen es el de la ligadura).

### Tarea 10: `font_from_image` con anclas y piezas con nombre

**Archivos:** `crates/forma-engine/src/tools/pipeline.rs` y `crates/forma-bench/tests/*`.

**Requisitos:**
- Etapa `anchors` antes de `compose`; `compose` usa `position: anchor` cuando las dos partes tienen anclas.
- `ExtraPiece.name`, alternativa a `char` (exactamente uno de los dos).
- **Tests:**
  - `composites_keep_their_coordinates_with_anchors` (la regresión del Hito 2.6 da las mismas coordenadas);
  - `named_extra_piece_becomes_unencoded_glyph`;
  - `retrace_moves_propagated_anchors`.

**Al cerrar el bloque:**
- actualizar el snapshot de `tools/list`;
- comprobar que la paridad MCP/CLI cubre las 6 herramientas nuevas;
- verificar que `escenario MCP` sigue en verde.

**Commit del bloque C:** varios, uno por tarea.

---

## Bloque D — Fuente original, oráculo y cierre

### Tarea 11: Alfabeto líquido y escenario MCP

**Archivos:**
- `crates/forma-bench/src/liquid.rs` (nuevo);
- `crates/forma-cli/tests/mcp_scenario_hito3.rs`.

**Alfabeto (`liquid.rs`):**
- Skeletons propios de A–Z, de las marcas aguda, grave, diéresis, tilde y circunfleja, de `A.ss01`, `R.ss01` y de `T_T`, trazados con el `Brush` de `organic` y terminales en gota.
- `pub fn liquid_sheet() -> (RgbImage, Vec<String> /* layout */, Vec<ExtraName>)`.

**Escenario MCP** (las dos eras del protocolo):
1. `document_create` "Gota Demo";
2. `font_set_info` con OFL;
3. `font_from_image` (`unicase-es`, con las piezas con nombre);
4. comprobación de que `Á…Ú Ñ` se compusieron por anclas;
5. `text_shape` con `ss01`, `liga` y `-liga`;
6. `metrics_fit`, `validate` (objetivo `app`) y exportación de TTF y WOFF2.

En la era legacy, escribe en `FORMA_ACCEPTANCE_OUT`:
- `hito3-gota.ttf` y `hito3-gota-expected.json`;
- `hito3-latin.ttf` y su `expected`, construida desde la hoja de Patrick Hand con `latin-es-en`;
- `hito3-proof.html`.

### Tarea 12: Oráculo y aceptación

**Archivos:** `tools/oracle/verify_hito3.py` y `scripts/acceptance.sh` (pasos 11 y 12).

**Verificaciones (uharfbuzz, fontTools, OTS y fontspector `opentype`):**
- **Criterio 1:** `n` + U+0301 y `x` + U+0303; offset = ancla base − ancla de la marca, ±1.
- **Criterio 2:** `x` + U+0301 + U+0308.
- **Criterio 3:** `+ss01`, `liga` y `-liga`.
- **Criterio 5:** `GDEF` y 0 FAIL.

### Tarea 13: Documentación y cierre

- `docs/qa/hito3/{README.md, decisiones.md}`.
- Roadmap: Hito 3 completado y sus criterios fijados. CLAUDE.md: estado. Enmiendas en la §11 de la especificación.
- Cobertura por crate con `cargo llvm-cov`.
- Revisión final independiente; los hallazgos importantes se corrigen con un test que primero falla.
