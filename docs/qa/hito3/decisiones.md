# Hito 3: decisiones de la ejecución

El responsable delegó las decisiones ("no importa, que esto no nos frene"). Cada una dice qué se decidió, por qué y qué cuesta si resulta un error. Las del diseño están en §10 de la especificación; aquí van las que surgieron al implementar.

## Contrato y errores

1. **Sin códigos de error nuevos.** Los once `ErrorCode` son un contrato público. El FEA inválido es `INVALID_ARGUMENT` (en `features_set`) o `COMPILE_FAILED` (al exportar y en `text_shape`), con `details {reason: "fea_invalid", diagnostics: [{line, column, message}]}`. Un ancla que falta es `NOT_FOUND` con `details {reason: "anchor_missing", glyph, anchor}`. Costo si es un error: un cliente que esperaba `FEA_INVALID` lee `details.reason`.
2. **Toolsets.** `anchor_set` y `anchors_auto` van en `components`, porque las anclas sirven para componer. `features_*` van en un toolset nuevo, `features`. `text_shape` va en `preview`. Costo si es un error: un operador que desactivó `components` pierde también las anclas.
3. **Efectos.** `anchor_set` y `anchors_auto` son de escritura, no destructivas: quitar un ancla se deshace y es poco. `features_set` sí es destructiva, porque vaciar código escrito a mano borra datos. Una llamada sobre más de 20 glifos pide aprobación por la política general.
4. **Descripciones ≤ 1000 caracteres.** Se acortaron las de `edit_batch` y `anchors_auto` para cumplir el test de contrato, sin cambiar su significado.

## Features

5. **El corpus FEA** vive en `forma-features/tests/fea/{valid,invalid}`: son datos de prueba escritos por código de una sola crate, no fuentes con licencia.
6. **Los diagnósticos citan el fragmento** (≤ 64 caracteres, una línea) cuando el mensaje de fea-rs no lo nombra. "glyph not in font" sola no dice cuál. Costo si es un error: el mensaje lleva una cita corta de código no confiable, marcada como dato.
7. **fea-rs corre dentro de `catch_unwind`.** El código de features es dato no confiable y un pánico del parser no debe tumbar el servidor.
8. **La exportación UFO** escribe las features combinadas, `public.openTypeCategories` y el avance 0 de las marcas, y falla si el código es inválido. Un UFO sin features sería una fuente distinta en silencio.
9. **El preflight de compilación** combina el código contra la fuente preparada (con `.notdef` y `space`) y decide en un solo lugar, antes de fontc.
10. **`features_set` compila** el código combinado con el automático solo cuando trae `code`. Cambiar solo `automatic` no se comprueba ahí, pero `validate` y la exportación lo atrapan.
11. **`validate` informa `features.invalid` una vez por diagnóstico** (hasta 50), en lugar del hallazgo genérico de compilación.

## Anclas y composición

12. **Una marca se reconoce** porque su nombre termina en `comb`, porque su código está en un bloque combinante o porque ya tiene un ancla `_x`. Va arriba o abajo según el centro de su caja frente a media altura de x.
13. **Las anclas no se redondean** (`f64`, como el contorno). Así, componer por anclas da exactamente las coordenadas de la regla por caja; el compilador redondea.
14. **Un compuesto lleva las anclas de su base**, reemplazadas por las de cada marca colocada que tenga `_x` y `x`, también si se colocó por la regla de caja. Así el compuesto acepta la siguiente marca de cualquier modo. `anchors_auto` sobre un compuesto las propaga igual.
15. **Al reespaciar o retrazar una base**, las anclas de sus compuestos se mueven con ella.
16. **`font_from_image`** recoloca (`replace: true`) las anclas de los glifos que trazó y de los compuestos sobre ellos, porque un contorno nuevo deja viejas las anclas. A las marcas que ya existían solo les añade las que faltan. Compone por anclas solo arriba y abajo, con `top`/`bottom` en la base y `_top`/`_bottom` en la marca; si no, usa la regla por caja.
17. **Piezas con nombre** (`extra` con `name`): si su fila no se puede escalar, se descartan con el mismo aviso que los caracteres de esa fila.

## Shaping

18. **El shaping se divide en dos.** `forma-render::shape_binary` (harfrust y los nombres de `post`) da forma a bytes; el motor compila con forma-compile. Así forma-render no depende del compilador. Costo si es un error: una compilación de fontc por llamada a `text_shape`, sin caché.
19. **Los ajustes de features se validan** con la sintaxis `[+-]tag[rango][=n]` antes de harfrust, que acepta texto sobrante ("no good").
20. **`preview_text`** rechaza `shape` junto con `wrap`, y `features` sin `shape`: una sola línea mantiene honestas las posiciones de los clusters.

## Defectos que encontró la fuente demo (cada uno con su test, rojo y luego verde)

21. **`validate` daba 5 errores falsos en Gota Demo:** `binary.hmtx` esperaba el avance del modelo en las marcas, pero la exportación lo pone en 0. Ahora ambas siguen la misma regla (`forma_features::categories`). Test: `forma-validate/tests/validate.rs::a_combining_mark_exports_with_zero_advance_and_validates_cleanly`.
22. **`iacute` no se componía por anclas:** `dotlessi` se derivaba dentro de la etapa de composición, después de la de anclas. Ahora se deriva antes. Test: `pipeline_latin.rs::latin_profile_composes_lowercase_accents`.
23. **`n` + U+0301 daba `.notdef`:** las recetas de las marcas no tenían código. Ahora cada marca sintetizada lleva su punto combinante (U+0300, U+0301, U+0302, U+0303, U+0308, U+030A, U+030C, U+0327), como es la práctica estándar. Test: `forma-synth/tests/synth.rs::combining_marks_carry_their_code_points`. Costo si es un error: las fuentes nuevas mapean esos códigos; fontspector `opentype` no se queja.
24. **Una fila con marcas al final se leía inclinada:** las seis piezas de las marcas superaban en votos a las ocho mayúsculas en la pendiente de la fila (−0,07). Eso hundía W–Z y convertía la tilde, la diéresis y la circunfleja en marcas inferiores. Ahora la pendiente cuenta solo piezas de al menos media altura típica. Test: `forma-trace/tests/analyze.rs::marks_floating_at_the_end_of_a_row_do_not_tilt_it`; la regresión M/M-hand sigue pasando. Costo si es un error: una fila inclinada hecha solo de piezas cortas se lee nivelada.

## Fuente demo y oráculos

25. **`liquid_sheet` devuelve una `Scene`** (el tipo del corpus, que se renderiza con `degrade::finish`), con las constantes `LAYOUT` y `NAMED`. Las marcas van al final de la fila 3, sobre la línea de mayúsculas, para que conserven su altura; las piezas con nombre van solas en la fila 4.
26. **`verify_hito3.py`** toma las posiciones esperadas del escenario, que las calcula con las anclas de `glyph_get` y las compara con `text_shape` (±1). Luego exige lo mismo a HarfBuzz (±1). fontspector se lee de su informe JSON, como en `verify_hito2_6.py`.

## Contrato `tools/list`

Aditivo: de 56 a 62 herramientas (`anchor_set`, `anchors_auto`, `features_get`, `features_set`, `features_generate`, `text_shape`, al final del registro). Cambian descripciones y el patrón de `EntityKey` (gana `features`); `preview_text` gana `shape` y `features`; `glyph_compose` gana la posición `anchor` y el campo `anchor`; `glyph_get` devuelve `anchors`; `font_from_image` gana `stages.anchors` y `extra[].name`. Ningún campo existente cambia de tipo ni desaparece.
