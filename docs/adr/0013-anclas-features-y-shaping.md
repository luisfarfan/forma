# ADR 0013: Anclas en el modelo, features generadas por FORMA, FEA validado y shaping con harfrust

- **Estado:** aceptada (Hito 3, por delegación del responsable, 2026-12-02)
- **Fecha:** 2026-12-02
- **Referencias:** `docs/superpowers/specs/2026-12-02-hito3-anclas-y-features-design.md`, `docs/04-roadmap.md` (Hito 3), ADR 0004, ADR 0006 y ADR 0010

## Contexto

Hoy FORMA compone las acentuadas por la caja de los contornos y no guarda anclas. La fuente exportada no tiene `mark` ni `mkmk`, así que el texto descompuesto no posiciona las marcas. Tampoco tiene alternativas, ligaduras ni FEA manual. fontc ya sabe generar `mark` y `mkmk` desde las anclas de un UFO y valida el FEA con fea-rs. Sin categorías explícitas, adivina el `GDEF` con su tabla interna de nombres.

## Decisión

1. **Anclas en el documento.**
   - `Layer.anchors`, por glifo y master, y la entidad `Features` (`code`, `automatic`) en la fuente.
   - El formato sube a v5, con una migración pura y respaldo.
   - Mover anclas no es un cambio de diseño: no invalida la aprobación del glifo (ADR 0010).
2. **Anclas automáticas alineadas con la composición por caja.** `top` y `bottom` van en los bordes de la caja, y el `_top` y el `_bottom` de las marcas van a un `gap` del 4 % del em. Componer por anclas da las mismas coordenadas que la regla `above`/`below`, así que ninguna acentuada existente cambia.
3. **FORMA escribe las categorías `GDEF`** (`public.openTypeCategories`) con una regla propia: un ancla `_x` hace marca, un nombre con `_` cuyas partes son glifos hace ligadura, y todo lo demás es base. Las marcas se exportan con avance 0.
4. **Features automáticas por nombre**, en la crate nueva `forma-features`:
   - las genera FORMA: `ssNN`, `salt`, `aalt`, `smcp`/`c2sc`, `case`, cifras y `liga`/`dlig`;
   - las genera fontc: `kern` desde el kerning, `mark` y `mkmk` desde las anclas;
   - lo manual manda: una feature declarada en el FEA manual reemplaza a la automática del mismo tag.
5. **FEA validado con fea-rs**, el mismo analizador que usa fontc, contra los nombres de glifo del documento.
   - El FEA inválido no entra al documento: da `FEA_INVALID` con línea y columna.
   - `include` está prohibido.
6. **Shaping con harfrust 0.16** (MIT, del proyecto HarfBuzz) sobre la fuente compilada en memoria, para `text_shape` y `preview_text` con `shape: true`.

## Alternativas consideradas

- **Dejar que fontc adivine `GDEF` por el nombre:** depende de una tabla externa que FORMA no controla, y deja como base a las marcas con nombre propio.
- **Generar `mark` y `mkmk` en FORMA:** duplicaría lo que fontc ya hace bien. Se usa el generador de fontc y FORMA controla sus entradas (anclas y categorías).
- **Guardar el FEA inválido con avisos, como Glyphs:** permite guardar a medio escribir, pero rompe la regla de salida perfecta. Se rechaza al guardar; `validate` detecta cuando un FEA guardado deja de compilar.
- **Anclas ópticas** (centro de masa, alturas de x y de mayúscula): mejores en letras asimétricas, pero moverían las acentuadas que ya existen. Quedan para un hito posterior, como una opción de `anchors_auto`.
- **Shaping con HarfBuzz en C (`harfbuzz-sys`):** exige compilar C y enlazarlo. harfrust es Rust puro, con licencia compatible.

## Consecuencias

- **Formato v5:** los documentos v4 se migran con respaldo.
- **Fuentes reexportadas** cambian en `GDEF`, ahora explícito, y en el avance de las marcas, que pasa a 0.
- **Dependencias nuevas:**
  - `fea-rs` (Apache-2.0 OR MIT), que ya estaba en el grafo a través de fontc;
  - `harfrust` (MIT), que agrega `read-fonts` 0.47 al grafo.
- **El snapshot de `tools/list`** crece de forma aditiva, con 6 herramientas nuevas.
