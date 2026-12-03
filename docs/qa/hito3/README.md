# Hito 3: anclas, features OpenType y shaping (estado y evidencia)

Trabajo directo en `main`. Especificación: `docs/superpowers/specs/2026-12-02-hito3-anclas-y-features-design.md` (enmiendas en §11). Plan: `docs/superpowers/plans/2026-12-02-hito3-anclas-y-features.md`. ADR 0013 (formato v5).

| Documento | Contenido |
|---|---|
| `decisiones.md` | decisiones tomadas durante la ejecución, defectos que encontró la fuente demo y contrato `tools/list` |

## Criterios de aceptación (§8)

| # | Criterio | Estado | Evidencia |
|---|---|---|---|
| 1 | **Acentuadas por anclas:** `font_from_image` crea `Á É Í Ó Ú Ñ á é í ó ú ñ` componiendo por anclas, en el mismo lugar que la regla por caja; `hb-shape` coloca `n` + U+0301 y `x` + U+0303 en ancla base − ancla de la marca (±1) | Cumplido | `font_from_image.rs::composites_keep_their_coordinates_with_anchors`; `pipeline_latin.rs::latin_profile_composes_lowercase_accents`; el escenario `mcp_scenario_hito3.rs` (hoja de Patrick Hand, OFL) y `tools/oracle/verify_hito3.py` con HarfBuzz |
| 2 | **`mkmk`:** `x` + U+0301 + U+0308 apila la diéresis sobre el `top` del agudo; `á` + U+0308 apila sobre el ancla propagada (±1) | Cumplido | los mismos casos en el escenario (comprobados contra `text_shape`) y en el oráculo (contra HarfBuzz); `anchors_features.rs::second_mark_stacks_on_first_mark_top_and_the_composite_carries_anchors` |
| 3 | **Alternativas y ligaduras:** `ss01` da `A.ss01` y `R.ss01`; `liga` da `T_T` y `-liga` no; `aalt` existe; `text_shape` = `hb-shape` | Cumplido | escenario (`text_shape`) y oráculo (HarfBuzz y `aalt` en `GSUB`) sobre Gota Demo; `text_shape.rs::text_shape_applies_liga_and_ss01` |
| 4 | **FEA:** 30 válidos que compilan, 10 inválidos con línea y columna exactas, `include` rechazado, una feature manual reemplaza a la automática | Cumplido | `forma-features/tests/corpus.rs` y `tests/features.rs`; `forma-compile/tests/features.rs::invalid_stored_fea_fails_the_compilation` |
| 5 | **Salida perfecta:** `validate` 0 errores, OTS 0 errores, fontspector `opentype` 0 FAIL, marcas `mark` y ligaduras `ligature` en `GDEF` | Cumplido | escenario (`validate` con 0 errores, `target: app` en Gota Demo) y oráculo: OTS; fontspector `opentype` (31 PASS, 2 WARN, 0 FAIL en las dos fuentes); fontTools (`GDEF`, `mark`/`mkmk` en `GPOS`) |
| 6 | **Fuente original líquida:** A–Z propias con terminales en gota, cinco marcas, `A.ss01`, `R.ss01`, `T_T`; escenario MCP en las dos eras; hoja de prueba HTML; el responsable la aprueba | Automático cumplido; falta la aprobación | `forma-bench/src/liquid.rs`, `forma-bench/tests/liquid.rs`, `mcp_scenario_hito3.rs` (legacy y moderna) y `hito3-proof.html` en `out/acceptance/` |
| 7 | **Disciplina:** registro con paridad MCP/CLI, snapshot aditivo, migración v4 → v5, cobertura ≥ 80 %, regresión de los Hitos 2.5 y 2.6 sin cambios, `scripts/acceptance.sh` en verde | Cumplido | ver abajo |

Detalle del criterio 7:
- **Herramientas nuevas:** `anchor_set`, `anchors_auto`, `features_get`, `features_set`, `features_generate` y `text_shape`. Todas son comandos del registro, con CLI (`forma call`) y MCP; `edit_batch` acepta `anchor_set`, `anchors_auto` y `features_set`.
- **Snapshot `tools/list`: aditivo.** Pasa de 56 a 62 herramientas, las seis nuevas al final del registro. Cambian descripciones (`edit_batch` nombra las mutaciones nuevas; `preview_text`, `glyph_compose`, `glyph_get` y `font_from_image` describen sus campos nuevos) y el patrón de `EntityKey` gana `features`. Ningún campo existente cambia de tipo ni desaparece. Hay un toolset nuevo, `features`.
- **Migración v4 → v5:** `forma-store/tests/migration.rs::v4_document_opens_and_saves_as_v5_with_backup`, sobre los `.forma` y `.formapackage` v4 de `forma-store/tests/fixtures/v4/`.
- **Regresión:** `forma-bench/tests/regression.rs -- --ignored` (M y M-hand) pasa tras el cambio del trazador (2026-12-02).
- **Aceptación:** `scripts/acceptance.sh` gana los pasos 11 y 12: el escenario del Hito 3 y `verify_hito3.py`; corre en verde con sus 12 pasos (2026-12-02).
- **Cobertura (≥ 80 % de líneas por crate, `scripts/coverage_gate.py` sobre `cargo llvm-cov` del workspace, 2026-12-02):** forma-model 98,45 %, forma-edit 95,96 %, forma-engine 91,83 %, forma-store 94,83 %, forma-trace 91,91 %, forma-spacing 97,32 %, forma-features 91,65 %, forma-render 90,25 %, forma-compile 88,70 %, forma-interop 86,51 %, forma-validate 91,48 %, forma-synth 91,29 %. La puerta nocturna mide desde ahora también forma-features, forma-render, forma-compile, forma-interop, forma-validate y forma-synth. Bajo instrumentación falla solo el test de tiempo `a_column_of_rows_is_grouped_quickly` (conocido desde el Hito 2.6: mide milisegundos y la instrumentación lo hace lento).

## Lo que queda del responsable

1. **Aprobar la hoja de prueba** `out/acceptance/hito3-proof.html` (la deja `scripts/acceptance.sh`): alfabeto, acentuadas, marcas tecleadas tras la letra, `ss01` y `liga`, con y sin cada feature.
2. **La muestra histórica de dominio público** sigue pendiente (spec §10, decisión 3): elegir un escaneo y documentar su procedencia es del responsable.
