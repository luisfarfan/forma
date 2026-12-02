# Hito 2.6: fuente lista para producción (estado y evidencia)

Trabajo directo en `main` (desde el 2026-12-01). Especificación: `docs/superpowers/specs/2026-12-01-hito2-6-fuente-lista-para-produccion-design.md` (enmiendas en §11). Plan: `docs/superpowers/plans/2026-12-01-hito2-6-fuente-lista-para-produccion.md`. ADR 0012.

| Documento | Contenido |
|---|---|
| `decisiones.md` | decisiones tomadas durante la ejecución, revisiones independientes de los bloques, contrato `tools/list` |

## Criterios de aceptación (§8)

| # | Criterio | Estado | Evidencia |
|---|---|---|---|
| 1 | **Minúsculas propias:** 100 % de `latin-es-en`, `a` ≠ `A`, acentos como componentes, `í` sobre `dotlessi`, `x_height` medida ±2 % del em | Cumplido | `forma-bench/tests/lowercase.rs::criterion1_lowercase_font_is_complete` (hoja de Patrick Hand, OFL, generada por el test) |
| 2 | **Agregar minúsculas a una fuente unicase** con `mode: add`: contornos de las mayúsculas intactos, códigos movidos y listados, `x_height` del master ±2 % | Cumplido | `criterion2_add_lowercase_to_unicase_font`; además, el kerning de mayúscula con minúscula nueva: `added_lowercase_kern_against_the_capitals` |
| 3 | **Métricas iguales en todos los motores:** `hhea = typo`, `lineGap` 0, `USE_TYPO_METRICS`, `win` = caja real, nada fuera de la línea; CoreText, Chrome y HarfBuzz ±1 unidad | Cumplido | `tools/oracle/verify_hito2_6.py` sobre la fuente de `mcp_scenario_hito2_6.rs`, paso 10 de `scripts/acceptance.sh`: línea de 1302 unidades en los tres motores |
| 4 | **Metadatos:** con `license_preset: ofl-1.1`, `vendor_id` y `designer`, `name` 0, 5, 8, 9, 13 y 14 correctos y `fsType` 0; un documento nuevo exporta `fsType` 0 y `gasp` | Cumplido | el oráculo (nombres y `fsType` contra `hito2-6-expected.json`); `forma-compile/tests/production.rs` (`exports_installable_embedding_by_default`, `exports_a_gasp_table`) |
| 5 | **Salida perfecta:** `validate` (`target: app`) 0 errores; OTS 0 errores; fontspector `universal` sin FAIL y solo WARN permitidos | Cumplido | el escenario MCP (`validate` con 0 errores) y el oráculo (OTS; fontspector `universal`: 0 FAIL, 4 WARN de la lista `ALLOWED_WARNINGS`, cada uno con su razón) |
| 6 | **Disciplina:** registro y paridad MCP/CLI, snapshot aditivo, escenario MCP en las dos eras, migración v3 → v4, cobertura ≥ 80 %, regresión del Hito 2.5 sin cambios | Ver abajo | |
| 7 | **Demo (manual, local):** la fuente de la hermana pasa los criterios 3–5; prueba en un iPhone y un Android | Fuente lista; falta el teléfono | ver abajo |

Detalle del criterio 6:
- **Herramientas:** `metrics_fit` es nueva; `font_set_info`, `validate`, `charset_check`, `glyph_synthesize` y `font_from_image` ganan campos opcionales. Todas son comandos del registro con CLI (`forma call`) y MCP; el escenario `mcp_scenario_hito2_6.rs` corre en las dos eras del protocolo.
- **Snapshot `tools/list`: aditivo.** Pasa de 55 a 56 herramientas (`metrics_fit`, al final del registro para no mover las demás). Las 6 líneas que cambian son descripciones que ahora nombran los perfiles `latin-es-en` y `latin-west` y los campos nuevos (`license_preset`, `vendor_id`, `embedding`, `target`, `mode`, `source_label`, `stages.fit_metrics`); ningún campo existente cambia de tipo ni desaparece. El único cambio de comportamiento es el perfil por defecto de `font_from_image` (`latin-es-en` cuando la hoja o el documento tienen minúsculas), que manda la especificación (§10.3).
- **Migración v3 → v4:** `forma-store/tests/migration.rs::v3_forma_migrates_to_v4_with_defaults`, con respaldo.
- **Cobertura de líneas** (`cargo llvm-cov --release`, 2026-12-02, cada crate con sus propios tests): `forma-engine` 91,7 %, `forma-synth` 91,4 %, `forma-validate` 90,4 %, `forma-trace` 89,0 %, `forma-compile` 88,9 %, `forma-interop` 88,8 %. Con la instrumentación, `a_column_of_rows_is_grouped_quickly` (un test de tiempo del Hito 2.5) pasa su límite de 1 s en local bajo carga; en la CI nocturna pasa.
- **Regresión del Hito 2.5:** las hojas sin minúsculas siguen por `trace_groups` sin cambios (por construcción); `forma-bench/tests/regression.rs` pasa.
- **Aceptación local:** `bash scripts/acceptance.sh` → `ACCEPTANCE OK` (10 pasos, 2026-12-02).

Detalle del criterio 7 (evidencia solo en local, `~/fonts/hermana/v2-6/`, nunca en el repositorio):
- El documento del Hito 2 (unicase-es completo) se reajustó con `metrics_fit` (ascendente 975, descendente −275, línea del 125 %) y se reexportó. `validate` (`target: app`) da 0 errores y 2 avisos: `app.license_missing` y `app.vendor_missing`, porque la licencia y el vendor los elige la autora.
- `verify_hito2_6.py` pasa entero: OTS; regla de métricas, `fsType` 0 y `gasp`; línea de 1250 unidades en CoreText, Chrome y HarfBuzz; fontspector `universal` sin FAIL. La exportación de octubre fallaba en cuatro de estos chequeos: sin `USE_TYPO_METRICS`, `win` distinto de la caja real, `fsType` 4 y sin `gasp`.
- La página `index.html` de esa carpeta trae la prueba de línea (12, 16, 24 y 48 px) y un campo para escribir. **Falta:** que el responsable la abra en un iPhone y en un Android.
- La corrida autónoma de `font_from_image` sobre la imagen (`v2-6/auto/`) sigue sin poder sintetizar 36 de los 119 caracteres en este estilo de bolas pesadas. Es la decisión pendiente 4 del Hito 2.5: esos glifos se dibujan y se trazan.

## Decisiones pendientes del responsable

1. **Licencia y vendor de la fuente de la hermana.** Los elige la autora. Mientras tanto, `validate` avisa.
2. **Hoja de minúsculas de la hermana**, dibujada o generada por IA fuera de FORMA. Con ella, `mode: add` y se repite el criterio 7. Las hojas que la etiqueta `source_label` marca como IA esperan una mirada glifo por glifo.
3. **Prueba en teléfonos reales** de `~/fonts/hermana/v2-6/index.html`.
