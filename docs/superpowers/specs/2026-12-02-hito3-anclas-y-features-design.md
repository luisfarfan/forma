# Hito 3 — Anclas, features OpenType y fuente original líquida — Diseño

> **Estado:** aprobado por delegación del responsable el 2026-12-02 ("sigue con eso, y terminalo"). Las decisiones que el agente tomó por él están en §10.
> **Relaciones:** ADR 0013. Sigue al Hito 2.6.
> **Roadmap:** `docs/04-roadmap.md`, Hito 3. Aquí se fijan sus criterios provisionales.

## 1. Contexto: lo que hay hoy

Revisado en `main` (`ef9f0bc`) el 2026-12-02.

| Aspecto | Hoy | Consecuencia |
|---|---|---|
| Anclas | No existen en el modelo | El texto descompuesto (`n` + U+0301) pone la marca donde cae, sin posicionarla. Ninguna app puede apilar marcas. |
| Acentuadas | `glyph_compose` coloca la marca por la caja del contorno (`above`, `below`, `center`) | Funciona para las precompuestas, pero la fuente no lleva `mark` ni `mkmk` |
| Features | Solo `kern`, que fontc genera desde el kerning del UFO. No hay FEA en el modelo | No hay alternativas, ligaduras, versalitas ni conjuntos estilísticos |
| `GDEF` | fontc adivina las categorías con su tabla interna de nombres | Una marca con nombre propio queda como base |
| `preview_text` | Coloca los glifos por su avance y el kerning del modelo, sin shaping | No muestra ligaduras, alternativas ni marcas posicionadas |

**Lo que ya existe y se reutiliza.** Los tres se verificaron en las fuentes de cada crate, en el registro local de cargo.

- **fontc 1.0** genera `mark`, `mkmk` y `mark2liga` desde las anclas del UFO.
  - Usa las categorías de `public.openTypeCategories` si el UFO las declara.
  - Una feature declarada a mano en el FEA, sin comentario de inserción, reemplaza a la generada, igual que en ufo2ft.
- **fea-rs 1.0**, el analizador de FEA de fontc, devuelve diagnósticos con su rango en el texto.
- **harfrust 0.16.2** es el port de HarfBuzz a Rust (MIT, del proyecto HarfBuzz). Trae su propio `read-fonts` 0.47, que convive con el 0.43 del workspace.

## 2. Objetivo

Una fuente de FORMA posiciona los diacríticos con anclas en cualquier app. Incluye alternativas, ligaduras y features escritas a mano y validadas. Y FORMA demuestra todo esto con una **fuente original líquida**, construida de punta a punta por MCP.

### Fuera de alcance
- **Kerning y features contextuales complejas** (`calt` con reglas de clase). El FEA manual las admite, pero FORMA no las genera.
- **Escrituras no latinas, `locl`, `ccmp` y verticales.**
- **Anclas por master con interpolación:** Hito 5. El modelo ya las guarda por master; este hito usa el master por defecto.
- **Editor de FEA con resaltado:** Hito 8. Aquí basta la validación con línea y columna.
- **Muestra histórica de dominio público:** queda para cuando el responsable aporte un escaneo con su procedencia (§10.3). Los datos reales de este hito vienen de las fuentes OFL del corpus.

## 3. Principios

1. **El motor declara lo que la fuente hace.**
   - Las categorías `GDEF` las decide FORMA con una regla escrita (§5.3); nunca se adivinan por el nombre.
   - Las features automáticas se pueden ver antes de exportar (`features_generate`).
2. **Lo manual manda.** Una feature escrita a mano reemplaza a la automática del mismo tag. El FEA inválido no entra al documento.
3. **Sin regresiones de forma.** Con anclas automáticas, las acentuadas de `font_from_image` quedan exactamente donde quedaban con las reglas por caja, en coordenadas.
4. Todo es un comando del registro, con MCP, CLI (`forma call`), test de paridad y escenario MCP.

## 4. Modelo y formato v5 (ADR 0013)

- **`Layer.anchors`:** una lista de `{name, x, y}`, por glifo y master. Se omite cuando está vacía.
  - El nombre tiene de 1 a 63 caracteres ASCII imprimibles y es único en la capa.
  - `_nombre` es el ancla de una marca, que se engancha al ancla `nombre` de la base.
  - `nombre_N` es el ancla `nombre` del componente N de una ligadura (convención de los UFO de ufo2ft).
  - Coordenadas finitas, dentro de ±32 768.
- **`Font.features`:**
  - `code`: el FEA escrito a mano, vacío por defecto, a lo sumo 256 KiB;
  - `automatic`: `true` por defecto, genera las features de §5.4.
  - Se omite cuando tiene los valores por defecto.
- **Entidad nueva `Features`**, con su revisión propia: dos actores que cambian el FEA a la vez reciben `REVISION_CONFLICT`.
- **Formato 5.** `user_version = 5` y `format_version = 5`.
  - La migración v4 → v5 es pura: sin anclas, y features con los valores por defecto.
  - Antes de migrar se respalda el archivo, como en v2 → v3 y v3 → v4.
  - Un FORMA anterior rechaza un v5; ese comportamiento ya está testeado.
- **Comandos nuevos de `forma-edit`:**
  - `SetAnchors {glyph, master, anchors}`, que reemplaza el conjunto. Mover anclas no es un cambio de diseño (ADR 0010), así que no invalida la aprobación del glifo.
  - `SetFeatures {code?, automatic?}`.

## 5. Diseño

### 5.1 Anclas: `anchor_set` y `anchors_auto`

- **`anchor_set`:** recibe un glifo, `master?`, `set: [{name, x, y}]` (crea o mueve) y `remove: [name]`.
- **`anchors_auto`:** recibe `glyphs?` (todos si se omite), `master?` y `replace?` (por defecto `false`, que conserva las anclas que ya existen). Es determinista:
  - **Base** (glifo con contorno que no es marca):
    - `top` en (centro horizontal de la caja, `yMax`);
    - `bottom` en (centro, `yMin`).
  - **Marca** (nombre que termina en `comb`, con o sin sufijo, o glifo de una marca combinante Unicode, categoría Mn):
    - si la marca queda por encima de la mitad de la altura de x, lleva `_top` en (centro, `yMin − gap`) y `top` en (centro, `yMax`);
    - si queda por debajo, lleva `_bottom` en (centro, `yMax + gap`) y `bottom` en (centro, `yMin`);
    - `gap` es el 4 % del em, redondeado, el mismo valor por defecto de `glyph_compose`.
  - **Compuesto:** las anclas se propagan (§5.2).
  - **Ligadura** (§5.3): `top_N` y `bottom_N` sobre cada tramo de igual ancho.

  Con esta regla, enganchar `_top` en `top` da la misma posición que `above` con el `gap` por defecto. Esa igualdad es la que sostiene el principio 3.

### 5.2 Composición por anclas (`glyph_compose`)

- **`MarkPlacement.position`** gana el valor `anchor`, con `anchor?`. Si `anchor` se omite, se usa el único ancla `_x` de la marca.
- **Dónde se engancha la marca:** su `_x` va al ancla `x` de la última marca ya colocada que la tenga (`mkmk`, apilado); si ninguna la tiene, al `x` de la base. Si nadie tiene `x`, el error es `ANCHOR_MISSING` y nombra el glifo y el ancla.
- **El glifo compuesto lleva anclas.** Son las de la base; cada ancla usada queda reemplazada por la misma ancla de la marca enganchada, ya transformada. Así `á` + U+0308 apila la diéresis sobre el agudo.
- `above`, `below` y `center` no cambian.

### 5.3 Categorías `GDEF`

FORMA escribe `public.openTypeCategories` en el UFO de exportación para todos los glifos exportados, con esta regla:

| Categoría | Cuándo |
|---|---|
| `mark` | El glifo tiene un ancla `_x` |
| `ligature` | El nombre es `a_b(_c…)`, con un sufijo opcional, y cada parte es un glifo del documento |
| `base` | Todos los demás |

- Las marcas se exportan con **avance 0**, como es la norma para marcas sin espacio; el modelo conserva su avance.
- La posición la da `GPOS`, así que no depende del origen de la marca.

### 5.4 Features automáticas

Las genera `forma-features`, una crate nueva, desde los nombres de los glifos exportados y en orden determinista:

| Patrón de nombre | Feature |
|---|---|
| `x.ss01`…`x.ss20` | `ss01`…`ss20` (`sub x by x.ssNN`) |
| `x.salt` o `x.alt`, `x.alt1`… | `salt` (la primera alternativa) |
| Todas las alternativas de `x` | `aalt` (`sub x from [...]`) |
| `x.sc` | `smcp`, desde la minúscula; `c2sc`, desde la mayúscula cuya minúscula tiene `.sc` |
| `x.case` | `case` |
| `x.onum`, `x.lnum`, `x.tnum`, `x.pnum` | `onum`, `lnum`, `tnum`, `pnum` |
| `a_b(_c…)` | `liga` (`sub a b by a_b`) |
| `a_b.dlig` | `dlig` |

Reglas de la generación:
- **Ligaduras:** las más largas van primero.
- **Base sin glifo:** no se genera nada para ese caso y `features_generate` lo informa.
- **Encabezado:** `languagesystem DFLT dflt; languagesystem latn dflt;`.
- **Lo que no genera FORMA:** `kern`, `mark` y `mkmk` los genera fontc desde el kerning y las anclas.
- **Prioridad de lo manual:** una feature declarada en `code` reemplaza a la automática del mismo tag, también a `kern`, `mark` y `mkmk` (§1).
- **FEA exportado:** es el automático seguido del manual. Los `languagesystem` del manual se fusionan en el encabezado.

### 5.5 Herramientas de features

- **`features_get`** (lectura): devuelve `code`, `automatic`, el FEA generado, el combinado y la lista de features con su origen (`automatic`, `manual`, `fontc`).
- **`features_set`** (escritura): recibe `code?` y `automatic?`.
  - El código se valida con fea-rs contra los nombres de glifo del documento antes de guardarlo.
  - Si es inválido, devuelve `FEA_INVALID` con `diagnostics: [{line, column, message}]` (líneas y columnas desde 1, a lo sumo 50) y el documento no cambia.
  - `include` está prohibido: FORMA no lee archivos desde el FEA (§6).
- **`features_generate`** (lectura): devuelve el FEA automático, qué glifos alimentan cada feature y los casos saltados con su motivo. No cambia nada.
- **`validate`:** si el FEA guardado dejó de compilar (por ejemplo, porque se borró un glifo), da el error `features.invalid` con línea y columna. Si una marca tiene `_x` y ningún glifo exportado tiene `x`, da el aviso `anchors.mark_unattached`.
- **Exportación:** con FEA inválido, falla con `FEA_INVALID`; nunca exporta una fuente sin sus features.

### 5.6 Shaping: `text_shape` y `preview_text`

- **`text_shape`** (lectura, nueva):
  - compila el documento en memoria y le aplica harfrust al texto, con `features: ["ss01", "-liga"]`, `script?` y `language?`;
  - devuelve `[{glyph, cluster, x_advance, x_offset, y_offset}]` en unidades de fuente;
  - el texto tiene a lo sumo 1024 caracteres.
- **`preview_text`** gana `shape: bool` (por defecto `false`, como hoy) y `features`. Con `shape: true` dibuja los glifos donde los pone `text_shape`, con los contornos del modelo.

### 5.7 `font_from_image`

- **Etapa nueva `anchors`,** después de `trace` y antes de `compose`. Ejecuta `anchors_auto` sobre los glifos producidos y las marcas.
- **`compose`** usa `position: anchor` cuando la base y la marca tienen anclas, y la regla por caja cuando no. Con el principio 3, las coordenadas no cambian.
- **`extra`** gana `name`, como alternativa a `char`: la pieza se traza como un glifo sin código, por ejemplo `A.ss01` o `T_T`. Con las features automáticas, la alternativa o la ligadura funciona sin más pasos.

## 6. Seguridad y límites

- **`include` prohibido** en el FEA, al guardarlo y al exportar, con `FEA_INVALID`. Sin esto, un FEA podría leer archivos fuera de las raíces permitidas al compilar.
- **Límites:**
  - FEA ≤ 256 KiB, con un tope de diagnósticos;
  - anclas ≤ 64 por capa;
  - `text_shape` ≤ 1024 caracteres y ≤ 32 features.
- El FEA, los nombres de ancla y los nombres de glifo son **datos no confiables**. Los mensajes de error los citan, no los ejecutan.

## 7. Compatibilidad

- Formato v5 con migración v4 → v5 testeada y respaldo.
- El snapshot de `tools/list` cambia de forma aditiva:
  - 6 herramientas nuevas: `anchor_set`, `anchors_auto`, `features_get`, `features_set`, `features_generate` y `text_shape`;
  - campos opcionales nuevos en `glyph_compose`, `preview_text`, `font_from_image`, `glyph_get` (las anclas) y `edit_batch` (las operaciones nuevas).
- **Fuentes ya exportadas:** con el mismo documento y sin anclas ni features, el binario solo cambia en `GDEF`, que ahora es explícito, y en el avance 0 de las marcas.

## 8. Criterios de aceptación

Todos están automatizados en la CI de macOS (ADR 0011), salvo la aprobación visual del 6.

1. **Acentuadas por anclas.**
   - Fuente: una hoja propia generada por código con mayúsculas, minúsculas y marcas, de una fuente OFL del corpus rasterizada.
   - `font_from_image` con anclas crea `Á É Í Ó Ú Ñ á é í ó ú ñ` por composición con anclas, sin intervención.
   - Sus coordenadas coinciden con las de la regla por caja.
   - `hb-shape` sobre secuencias descompuestas sin precompuesta (`n` + U+0301, `x` + U+0303) coloca la marca exactamente en ancla base − ancla de la marca (±1 unidad).
2. **`mkmk`.** `x` + U+0301 + U+0308: `hb-shape` pone la diéresis sobre el `top` del agudo (±1 unidad). `á` + U+0308 apila sobre el ancla propagada.
3. **Alternativas y ligaduras.** En la fuente original del criterio 6:
   - con `ss01`, `hb-shape` devuelve `A.ss01`;
   - con `liga`, `TT` da `T_T`, y con `-liga` no;
   - `aalt` lista las alternativas;
   - `text_shape` da lo mismo que `hb-shape`.
4. **FEA.**
   - Corpus propio: 30 casos válidos que se aceptan y compilan, y 10 inválidos que dan `FEA_INVALID` con línea y columna exactas.
   - Un `include` se rechaza.
   - Una feature manual reemplaza a la automática del mismo tag.
5. **Salida perfecta.** Para las fuentes de los criterios 1 y 6:
   - `validate` con 0 errores;
   - OTS con 0 errores;
   - fontspector con perfil `opentype` y 0 FAIL;
   - en `GDEF`, las marcas como `mark` y las ligaduras como `ligature` (fontTools).
6. **Fuente original líquida.**
   - Un alfabeto unicase A–Z propio, dibujado por código con trazo de terminales en gota (`forma-bench`, sin el dibujo de la hermana), con:
     - marcas agudo, grave, diéresis, tilde y circunfleja;
     - `A.ss01`, `R.ss01` y la ligadura `T_T`.
   - Un escenario MCP en las dos eras del protocolo la construye de punta a punta: `font_from_image`, licencia, `metrics_fit`, `validate` y exportación.
   - Escribe la hoja de prueba en HTML, con alternativas, ligaduras y acentos.
   - Demo manual: el responsable aprueba la hoja.
7. **Disciplina.**
   - Comandos del registro con paridad MCP/CLI.
   - Snapshot aditivo y explicado.
   - Migración v4 → v5 testeada.
   - Cobertura ≥ 80 % en las crates tocadas.
   - Regresión de calidad de los Hitos 2.5 y 2.6 sin cambios.
   - `scripts/acceptance.sh` en verde.

## 9. Riesgos

- **`anchors_auto` con letras asimétricas.** En la `a` de dos pisos, la `f` o la `j`, el centro de la caja no es el centro óptico. Mitigación: la regla es transparente y se corrige con `anchor_set`; la mejora óptica queda para un hito posterior.
- **Diferencias entre CoreText y HarfBuzz** con marcas de avance 0. Mitigación: la hoja de prueba se abre en Safari y Chrome, y `hb-shape` es el oráculo numérico.
- **fea-rs y fontc divergen en un caso límite.** Mitigación: el FEA se valida con el mismo fea-rs que usa fontc, y el corpus lo cubre.
- **harfrust trae una segunda versión de `read-fonts`.** Solo sube el tamaño del binario; no hay tipos compartidos.

## 10. Decisiones que tomó el agente por delegación (2026-12-02)

1. Anclas por bordes de la caja, alineadas con la regla de `glyph_compose`, para que no cambie ninguna acentuada existente. Costo si es un error: anclas ópticas peores en letras asimétricas, corregibles con `anchor_set`.
2. Las categorías `GDEF` las decide FORMA (§5.3), no la tabla de nombres de fontc. Costo si es un error: un glifo con un nombre poco común queda en una categoría que el usuario no esperaba; hoy no se puede forzar una.
3. La muestra histórica de dominio público se reemplaza por datos reales de las fuentes OFL del corpus. Una muestra histórica exige elegir y verificar un escaneo y su procedencia, que es del responsable. Costo si es un error: la demo histórica llega más tarde, sin cambios de código.
4. La fuente original líquida se dibuja por código (skeletons propios con terminales en gota), no a mano ni con IA. Costo si es un error: menos expresiva que un dibujo; se puede reemplazar por una hoja dibujada sin cambiar el motor.
5. FEA inválido se rechaza al guardar, en lugar de guardarse con avisos. Costo si es un error: no se puede guardar un FEA a medio escribir.
6. Las marcas se exportan con avance 0. Costo si es un error: un programa sin shaping superpone la marca a la letra siguiente, que es la conducta estándar de las marcas combinantes.
7. `text_shape` es una herramienta nueva de lectura, para que agentes y tests comprueben el shaping sin mirar imágenes.

## 11. Enmiendas de la implementación (2026-12-02)

Las decisiones completas, con su costo si son un error, están en `docs/qa/hito3/decisiones.md`.

1. **Códigos de error.** `FEA_INVALID` y `ANCHOR_MISSING` no son códigos nuevos: los once `ErrorCode` son un contrato. El FEA inválido es `INVALID_ARGUMENT` (en `features_set`) o `COMPILE_FAILED` (al exportar y en `text_shape`), con `details.reason = "fea_invalid"` y `details.diagnostics` (línea, columna, mensaje). Un ancla que falta es `NOT_FOUND` con `details.reason = "anchor_missing"`, `glyph` y `anchor`. Donde esta especificación dice `FEA_INVALID` o `ANCHOR_MISSING`, léase así.
2. **Toolsets.** `anchor_set` y `anchors_auto` van en `components`; `features_get`, `features_set` y `features_generate`, en un toolset nuevo, `features`; `text_shape`, en `preview`.
3. **Fuente líquida.** `forma_bench::liquid::liquid_sheet` devuelve una `Scene` del corpus (no una `RgbImage`); se renderiza con `degrade::finish`.
4. **Marcas con código.** Las marcas sintetizadas llevan su punto combinante (U+0300–U+0327): sin él, `n` + U+0301 (criterio 1) no llega a la marca.
5. **Avance de las marcas en `validate`.** `binary.hmtx` espera 0 en las marcas, como las escribe la exportación (§10, decisión 6).
6. **`dotlessi` antes de las anclas.** `font_from_image` deriva `dotlessi` antes de la etapa de anclas, para que `í` se componga por anclas como las demás.
7. **Pendiente de una fila.** El trazador mide la inclinación de una fila solo con las piezas de al menos media altura típica, para que las marcas dibujadas al final de una fila no la inclinen.
