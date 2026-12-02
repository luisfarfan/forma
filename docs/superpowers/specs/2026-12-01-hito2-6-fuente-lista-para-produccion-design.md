# Hito 2.6 — Fuente lista para producción — Diseño

> Estado: aprobado por delegación del responsable (2026-12-01: "que esto no nos frene"; las decisiones que el agente tomó por él están en §10). ADR 0012. Sigue al Hito 2.5 (PR #3) y precede al Hito 3.
> Objetivo del responsable (2026-11-02): **las fuentes que produce FORMA deben funcionar en apps web y móviles reales**, no solo como demo.

## 1. Contexto: lo que falta hoy, medido

Medido el 2026-12-01 sobre la fuente demo del Hito 2.5 (`~/fonts/hermana/alphabetical.ttf`, local) con fontTools y fontspector 1.x (perfil `universal`):

| Aspecto | Hoy | Problema en una app |
|---|---|---|
| `OS/2.fsType` | 4 (vista previa e impresión) | Una fuente propia u OFL que va dentro de una app debe ser instalable (0) |
| Licencia (`name` 13/14), copyright (0), diseñador (9), fabricante (8) | ausentes | La app no puede declarar la licencia de la fuente que incluye |
| Fabricante (`achVendID`) | `NONE` | Identificador vacío |
| Versión (`name` 5) | `Version 1.000;fontc 1.0.0` | Expone el compilador, no la versión de la fuente |
| `hhea` / `typo` | 980 / −260 en ambas, `lineGap` 0 | Coherentes, pero **`USE_TYPO_METRICS` apagado**, así que Windows usa `win` |
| `usWinAscent` / `usWinDescent` | 980 / 260 (copia del ascender, no de los contornos) | Windows recorta cualquier glifo que pase de esos valores |
| `gasp` | ausente | Sin hinting y sin `gasp`, el suavizado en Windows queda al azar del motor |
| Juego de caracteres | `unicase-es`: 122 códigos y 89 glifos; la `a` es la `A` | Sin minúsculas propias no sirve para texto corrido en una app |
| fontspector `universal` | 0 FAIL, 4 WARN (`fsselection_wws`, `math_signs_width`, `rupee`, `STAT`) y 1 ERROR de red (`fontdata_namecheck`) | — |

Lo que ya funciona y no se toca: el compilador (fontc) lee del UFO todo lo necesario (`openTypeOS2Type`, `openTypeOS2Selection`, `openTypeOS2VendorID`, `openTypeNameLicense*`, `openTypeOS2WinAscent/Descent`, `openTypeGaspRangeRecords`, `openTypeNameVersion`). `font_from_image` ya acepta cualquier carácter en `layout`.

## 2. Objetivo

Una fuente creada con FORMA, sin configuración adicional, se puede incluir en una app web, iOS o Android y en un documento de Windows con la **misma altura de línea en todas**, sin recortes, con licencia y permisos declarados, y con **mayúsculas y minúsculas propias** para español e inglés.

### Fuera de alcance
- **Negrita y otros pesos:** Hito 5 (multi-master). Engrosar contornos por código produce justo el glifo mediocre que el motor rechaza (ADR 0010).
- **Hinting TrueType real** (ttfautohint): Hito 6. Este hito solo escribe `gasp` para fuentes sin hinting; iOS, Android y macOS ignoran el hinting.
- **`STAT`:** Hito 5, junto con los ejes. En una fuente estática fontspector lo pide como WARN.
- **Anclas, `mark`/`mkmk`:** Hito 3. Las acentuadas siguen por componentes y reglas de posición.
- **Generar minúsculas con un modelo de imágenes dentro de FORMA:** Hito 8 (agente integrado). En este hito FORMA traza una hoja de minúsculas venga de donde venga (dibujo, escaneo o imagen generada por IA fuera de FORMA).
- **Minúsculas sintetizadas desde las mayúsculas:** no. Una minúscula es un diseño propio.
- **Emuladores de iOS y Android en la CI:** no. Las pruebas automáticas usan los motores de texto reales disponibles en macOS (§5.6); el teléfono real es una prueba manual.

## 3. Principios

1. **Listo para producción por defecto.** Un documento nuevo exporta una fuente válida para apps sin que el usuario o el agente configuren nada: permisos instalables, métricas medidas, `gasp`.
2. **Medido, no declarado.** Las métricas de Windows y las verticales salen de los contornos reales, no de valores escritos a mano.
3. **El motor dice lo que no puede garantizar.** Una licencia ausente, un glifo que se sale de la línea o un juego de caracteres incompleto aparecen en `validate` con un código estable.
4. Todo es un comando del registro, con MCP, CLI, test de paridad y escenario MCP (definición de "terminado").

## 4. Regla de métricas verticales (ADR 0012)

Tomada de la guía pública de métricas de Google Fonts (`googlefonts.github.io/gf-guide/metrics.html`, leída el 2026-12-01), que es la práctica estándar para que la altura de línea coincida entre plataformas:

1. `hhea.ascender = OS/2.sTypoAscender = master.ascender`; `hhea.descender = OS/2.sTypoDescender = master.descender`; los dos `lineGap` en 0.
2. `fsSelection` bit 7 (`USE_TYPO_METRICS`) activado.
3. `usWinAscent = yMax` y `usWinDescent = |yMin|` de **todos** los glifos exportados (medido en la exportación, nunca guardado en el modelo).
4. `ascender ≥` la parte más alta de la mayúscula acentuada más alta del juego de caracteres; `descender ≤` la parte más baja de la minúscula con descendente más profunda.
5. La suma `ascender + |descender|` queda entre el 120 % y el 130 % de las unidades por em. Si los contornos exigen más, se usa lo que exigen y `validate` avisa (`LINE_HEIGHT_LOOSE`).
6. Cuando se puede, las mayúsculas quedan centradas en la línea: `ascender − cap_height = |descender|`.

El comando nuevo **`metrics_fit`** aplica 4–6 a un master: mide los contornos y propone (plan) o aplica `ascender` y `descender`. `font_from_image` lo ejecuta como etapa nueva `fit_metrics` después de trazar. Las reglas 1–3 se aplican siempre en la exportación.

## 5. Diseño

### 5.1 Metadatos y permisos (modelo, formato v4)

`FontInfo` gana campos opcionales: `license`, `license_url`, `vendor_id` (4 caracteres ASCII imprimibles), `manufacturer`, `manufacturer_url`, `designer_url`, `description`, `trademark`, `sample_text` y `embedding` (`installable` por defecto, `editable`, `preview_print`, `restricted`).

- `font_set_info` acepta los campos nuevos (cambio aditivo del schema) y un atajo `license_preset`: `ofl-1.1` escribe el texto de aviso estándar de la SIL Open Font License 1.1 y `https://openfontlicense.org` [a verificar en el plan: el texto de aviso exacto que la OFL recomienda para el `name` 13]; `all-rights-reserved` escribe una licencia vacía y `embedding: preview_print`.
- La exportación escribe `name` 0, 7, 8, 9, 10, 11, 12, 13, 14 y 19 cuando el campo existe; `name` 5 como `Version X.YYY` (sin el compilador); `OS/2.fsType` según `embedding`; `achVendID` con `vendor_id` (si falta, se omite y `validate` avisa).
- **Formato v4.** `user_version = 4` y `format_version = 4`. La migración v3 → v4 es pura: los campos nuevos quedan vacíos y `embedding` en `installable`. Se respalda el archivo antes de migrar, como en v2 → v3. La procedencia del glifo gana `source_label` (texto libre opcional: "imagen generada por IA", "escaneo de 1920"), que `font_from_image` acepta como argumento.

### 5.2 `gasp` para fuentes sin hinting

La exportación escribe un único rango `0xFFFF` con el suavizado en escala de grises y el simétrico activados, y sin ajuste a la grilla. El valor exacto se fija con el chequeo de `gasp` de fontspector [a verificar en el plan]. Cuando exista hinting (Hito 6), `gasp` lo decide ese hito.

### 5.3 Perfil `latin-es-en` y cobertura `latin-west`

- **`latin-es-en`** (nuevo, el perfil por defecto de los documentos nuevos y de `font_from_image` cuando la hoja tiene minúsculas): los 119 códigos de `unicase-es` más `^ \` | ~ ª º °` (126 códigos), con **minúsculas como glifos propios**. Las acentuadas `á é í ó ú ü ñ` se componen sobre la minúscula; `í` usa `dotlessi` (U+0131), que el motor deriva de `i` quitando el contorno del punto (el contorno más alto y separado por encima de la altura de las minúsculas); si `i` no tiene punto separable, `dotlessi` queda `needs_design`. Los signos nuevos salen de recetas de `forma-synth` (`ª º` desde `a o` reducidas, `°` anillo, `|` barra, `^ \` ~` desde las marcas) y, como todo lo sintetizado, quedan marcados y pendientes de revisión.
- **`latin-west`** (Windows-1252: inglés, español, francés, alemán, italiano, portugués, catalán, neerlandés, nórdicos): solo **informe de cobertura** en `charset_check`. `glyph_compose` arma todo lo que se pueda con las marcas que existan (`À Â Ä Ç È Ê Ë…` cuando hay grave, circunflejo, diéresis, cedilla y anillo) y lista lo demás como `needs_design`. No es criterio de aceptación.
- `unicase-es` se mantiene para fuentes display de un solo juego de letras.

### 5.4 Minúsculas desde una imagen

`font_from_image` gana:

- **Escala por clase de letra.** Las líneas de referencia de una fila se miden con los candidatos cuya letra del `layout` es de la clase adecuada: mayúsculas de tope plano (`E F H I L T Z`…) para la línea de mayúsculas y minúsculas sin ascendente ni descendente ni punto (`a c e m n o r s u v w x z`) para la línea de las minúsculas. Si la imagen tiene mayúsculas, la escala sale de ellas y las minúsculas conservan la proporción dibujada (y el motor mide `x_height`). Si solo tiene minúsculas, su línea se escala a la `x_height` del master. Las filas sin letras conservan el comportamiento actual.
- **`mode: add`.** Agrega los glifos de la hoja a un documento existente sin tocar los demás. Si el documento es unicase (las mayúsculas tienen también el código de su minúscula), el plan lista y aplica el cambio de la mayúscula a su propio código cuando llega la minúscula propia (hoy el código de la minúscula se descartaría con `unicase_skipped`). Es una transacción y un plan, como el resto del pipeline.
- `source_label` (§5.1) en la procedencia de cada glifo trazado. Todo lo trazado de una imagen marcada como generada por IA queda pendiente de revisión aunque pase las puertas de calidad.
- Las etapas de espaciado, kerning, composición y `fit_metrics` vuelven a correr sobre el conjunto completo.

### 5.5 `validate` con objetivo `app`

`validate` acepta `target: "app"` (el valor por defecto en la exportación con `stages.export`), que agrega chequeos con código estable: `LICENSE_MISSING`, `EMBEDDING_RESTRICTED`, `VENDOR_MISSING`, `METRICS_MISMATCH` (regla 1), `GLYPH_ABOVE_LINE` / `GLYPH_BELOW_LINE` (regla 4), `LINE_HEIGHT_LOOSE` / `LINE_HEIGHT_TIGHT` (regla 5), `XHEIGHT_MISMATCH` y `CAPHEIGHT_MISMATCH` (métrica declarada contra la medida en `x`/`H` con tolerancia de ±2 % del em), `UNICASE_IN_CASED_PROFILE`. Los avisos de licencia y fabricante son warnings; los de métricas, errores.

### 5.6 Verificación entre motores de texto (oráculo de CI en macOS)

Un oráculo en `tools/oracle/` mide la altura de línea de la fuente exportada en tres motores y comprueba que coinciden con el modelo (±1 unidad):

- **CoreText** (el motor de iOS y macOS): script Swift ejecutado con `swift`, que lee ascent, descent y leading de `CTFont`.
- **Chrome sin interfaz** (web): una página con la fuente en WOFF2 y `line-height: normal`; mide la caja de línea.
- **HarfBuzz** (el motor de shaping de Android y Chrome): `font extents` horizontales con `uharfbuzz` (ya en el venv).

El teléfono real es una prueba manual: la página de resultado de `font_from_image` (`stages.export.html`) gana una sección "Prueba de línea" (texto en varios tamaños con las cajas de línea marcadas) para abrirla en un iPhone y un Android; la evidencia, solo con fuentes propias, va a `docs/qa/hito2-6/`.

### 5.7 Herramientas (cambio aditivo del snapshot)

- Nueva: `metrics_fit`.
- Ampliadas (campos opcionales nuevos): `font_set_info`, `validate` (`target`), `font_from_image` (`mode`, `source_label`, etapa `fit_metrics`), `charset_check` (perfiles `latin-es-en` y `latin-west`), `glyph_compose` (minúsculas y `dotlessi`).

## 6. Seguridad y límites

Sin cambios: rutas dentro de las raíces permitidas, límites de imagen, contenido del documento como dato. `source_label`, `license` y `description` son texto no confiable con límite de longitud (como los nombres de glifo).

## 7. Compatibilidad

Formato v4 con migración v3 → v4 testeada y respaldo. Los documentos v3 abren sin pérdida; un FORMA anterior rechaza un v4 (comportamiento ya testeado para versiones futuras). El snapshot de `tools/list` cambia de forma aditiva.

## 8. Criterios de aceptación

Todos automatizados en la CI de macOS (ADR 0011), salvo el 7.

1. **Minúsculas propias.** Con una imagen de prueba propia, generada por código, de mayúsculas y minúsculas (una fuente OFL del corpus del Hito 2.5 rasterizada), `font_from_image` con `latin-es-en` produce una fuente donde `charset_check` da el 100 % de `latin-es-en`; `a` y `A` son glifos distintos; `á é í ó ú ü ñ` son componentes sobre la minúscula, e `í` usa `dotlessi`; la `x_height` medida coincide con la de la fuente original ±2 % del em.
2. **Agregar minúsculas a una fuente unicase.** Sobre una fuente `unicase-es`, una hoja de solo minúsculas con `mode: add` deja intactos los contornos de las mayúsculas, mueve los códigos de las minúsculas a los glifos nuevos (plan listado), y las minúsculas miden la `x_height` del master ±2 % del em.
3. **Métricas iguales en todos los motores.** En la fuente del criterio 1: `hhea = typo`, `lineGap` 0, `USE_TYPO_METRICS` activo, `win` igual a la caja real de los glifos, ningún glifo fuera de la línea; CoreText, Chrome y HarfBuzz dan la misma altura de línea que el modelo (±1 unidad).
4. **Metadatos.** Con `license_preset: ofl-1.1`, `vendor_id` y `designer`, el TTF tiene `name` 0, 5 (`Version X.YYY`), 8, 9, 13 y 14 correctos y `fsType` 0 (fontTools). Un documento nuevo sin configurar exporta `fsType` 0 y `gasp`.
5. **Salida perfecta.** `validate` (`target: app`) con 0 errores; OTS 0 errores; fontspector `universal` con 0 FAIL y solo los WARN de una lista permitida y explicada (`STAT`, `rupee`, `fontdata_namecheck` por red, `fsselection_wws` si aplica).
6. **Disciplina.** Comandos del registro con paridad MCP/CLI; snapshot aditivo explicado; escenario MCP en las dos eras del protocolo; migración v3 → v4 testeada; cobertura ≥ 80 % en las crates tocadas (nightly); regresión de calidad del Hito 2.5 sin cambios.
7. **Demo (manual, local).** La fuente de la hermana se reexporta lista para producción (`unicase-es`, mientras no haya hoja de minúsculas) y pasa los criterios 3–5; el responsable abre la página de prueba en un iPhone y en un Android. Cuando exista una hoja de minúsculas (dibujada o generada por IA fuera de FORMA), se agrega con `mode: add` y se repite. La evidencia de la fuente de la hermana se queda en local.

## 9. Riesgos

- **Hojas generadas por IA con estilo inconsistente** (letras deformes, grosores distintos): las puertas de calidad del Hito 2.5, la revisión por glifo y la hoja de prueba; nada se aprueba solo.
- **Diferencias reales entre motores** (Android con fuentes de sistema, Safari con `line-height: normal`): el oráculo mide tres motores; si alguno diverge con la regla de §4 se documenta y se decide en un ADR.
- **`dotlessi` mal derivada** en letras donde el punto toca el asta: se marca `needs_design` en lugar de cortar el contorno.
- **Texto de la licencia OFL:** se usa el aviso que publica la propia SIL, verificado en el plan.

## 10. Decisiones que tomó el agente por delegación (2026-12-01)

1. Minúsculas desde imagen (de donde venga la imagen), nunca sintetizadas desde las mayúsculas.
2. Negrita en el Hito 5; hinting real en el Hito 6; `STAT` en el Hito 5.
3. `latin-es-en` como perfil por defecto de los documentos nuevos; `unicase-es` sigue disponible.
4. `embedding: installable` por defecto (FORMA crea fuentes propias u OFL; quien quiera restringir lo declara).
5. Regla de métricas de Google Fonts (§4) como regla del motor.
6. Pruebas en motores reales de macOS en la CI; teléfono real como prueba manual.
7. Las cinco decisiones abiertas del Hito 2.5 se mantienen con sus valores actuales (p99, plan humano no exigido bajo `auto` salvo para glifos de imágenes marcadas como IA, métricas del alfabeto privado sin publicar, diacríticos de bolas pesadas dibujados, `os2_metrics_match_hhea` resuelta por la regla de §4).

## 11. Enmiendas de la planificación y la ejecución

Lo que la implementación resolvió distinto de lo escrito arriba, o precisó. El detalle y el costo de cada decisión están en `docs/qa/hito2-6/decisiones.md`.

**De la planificación (2026-12-01):**

1. `glyph_compose` no cambia: las marcas se ubican con la caja de la base, y eso ya funciona sobre minúsculas. La derivación de `dotlessi` vive en `font_from_image` (§5.7 la ponía en `glyph_compose`).
2. `font_from_image` usa `latin-es-en` por defecto solo si hay minúsculas en la hoja o en el documento. Lo demás queda como antes, incluida la puerta de regresión del Hito 2.5.
3. Los chequeos de `validate` usan ids `app.snake_case` (`app.license_missing`, `app.glyph_above_line`, `app.unicase_in_cased_font`…), con la convención de los demás chequeos, en lugar de los códigos en mayúsculas de §5.5.
4. `metrics_fit` mide letras, cifras y letras acentuadas para la línea; `win` usa todos los glifos.

**De la ejecución:**

5. §5.1: `achVendID` se escribe como `NONE` cuando no hay vendor, porque fontc siempre escribe el campo; `validate` avisa igual. El `name` 5 lleva el sello del compilador después de `Version X.YYY` (`;fontc 1.0.0`).
6. §5.1: `license_preset: ofl-1.1` escribe el texto completo de la OFL, como recomienda SIL, y su URL.
7. §5.2: `gasp` con los cuatro bits (0x000F), lo que escribe `gftools fix-nonhinting`.
8. §5.3:
   - `ª` y `º` son esqueletos propios, no `a`/`o` reducidas: escalar solo el ancho las aplastaría.
   - `cedillacomb` queda `needs_design`, porque la síntesis solo pone marcas arriba.
   - Las marcas grave, circunfleja, anillo, carón y cedilla se sintetizan solo para `latin-west`; en `latin-es-en` quedarían inalcanzables.
   - `font_from_image` con `latin-west` compone las 44 acentuadas de Windows-1252 que tengan base y marca.
9. §5.4, escala:
   - Con mayúsculas en la hoja, toda fila (también las de solo minúsculas o sin letras) toma su escala o la mediana de la hoja.
   - Una fila de minúsculas sin letras de altura de x toma la escala de la hoja; solo se salta (`row_unscalable`) si ninguna fila da una escala.
   - Las hojas sin minúsculas no cambian.
10. §5.4, `mode: add` y los códigos:
    - El código de la minúscula pasa de la mayúscula unicase al glifo nuevo en los dos modos, no solo en `add`.
    - En `add`, el espaciado cubre solo los glifos nuevos, porque reespaciar movería las mayúsculas, que el criterio 2 exige intactas.
    - El kerning cubre los nuevos entre sí y contra los glifos que ya estaban, sin tocar los pares entre glifos viejos.
    - Si el kerning no cabe en una transacción, se intenta con grupos; si tampoco cabe, no se cambia nada y se avisa.
11. §5.4: bajo la política `auto`, cualquier hoja con `source_label` espera una mirada, no solo las marcadas como IA.
12. §5.5, severidad y chequeos:
    - Las letras fuera de la línea (`app.glyph_above_line`, `app.glyph_below_line`) son errores.
    - La línea floja o apretada y las alturas de x y de mayúsculas que no coinciden son avisos.
    - No hay chequeo `METRICS_MISMATCH`: la exportación siempre escribe `hhea = typo`.
13. §5.6: la evidencia del teléfono real con la fuente de la hermana se queda en local; en `docs/qa/hito2-6/` solo va la de fuentes propias u OFL.
