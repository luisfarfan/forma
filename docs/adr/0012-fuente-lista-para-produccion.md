# ADR 0012: Fuente lista para producción — métricas medidas, permisos instalables y minúsculas propias

- Estado: aceptada (Hito 2.6, por delegación del responsable el 2026-12-01)
- Fecha: 2026-12-01
- Referencias: `docs/superpowers/specs/2026-12-01-hito2-6-fuente-lista-para-produccion-design.md`, `docs/04-roadmap.md` (Hito 2.6), ADR 0006, ADR 0010, guía de métricas de Google Fonts (`googlefonts.github.io/gf-guide/metrics.html`, leída el 2026-12-01)

## Contexto

El 2026-11-02 el responsable fijó que las fuentes de FORMA deben funcionar en apps web y móviles reales. La fuente demo del Hito 2.5 pasa OTS y fontspector `opentype`, pero:
- declara `fsType` 4 (solo vista previa e impresión), sin licencia, fabricante ni diseñador;
- tiene `USE_TYPO_METRICS` apagado y las métricas de Windows copiadas del ascender, no de los contornos, así que Windows recorta y usa otra altura de línea;
- no tiene `gasp`;
- es unicase: no sirve para texto corrido.

## Decisión

1. **Regla de métricas verticales del motor** (guía de Google Fonts): `hhea = typo = master`, `lineGap` 0, `USE_TYPO_METRICS` activo, `win` medido de la caja real de los glifos en cada exportación; ascender y descender cubren las acentuadas y descendentes del juego de caracteres; altura de línea total entre el 120 % y el 130 % del em. `metrics_fit` la aplica al modelo.
2. **Permisos instalables por defecto** (`fsType` 0): FORMA crea fuentes propias u OFL. Restringir es una decisión explícita (`embedding`).
3. **Metadatos de licencia en el modelo** (`FontInfo` ampliado, formato v4 con migración pura v3 → v4).
4. **Perfil `latin-es-en` con minúsculas propias** como perfil por defecto; `unicase-es` se mantiene para fuentes display.
5. **Las minúsculas vienen de una imagen** (dibujo, escaneo o imagen generada por IA fuera de FORMA) y nunca se sintetizan desde las mayúsculas. Generar imágenes con un modelo dentro de FORMA se evalúa con el agente integrado (Hito 8).
6. **`gasp` para fuentes sin hinting** en toda exportación; el hinting real sigue en el Hito 6.

## Alternativas consideradas

- **Dejar las métricas al compilador (fontc por defecto):** es lo de hoy; produce `win` sin medir y `USE_TYPO_METRICS` apagado.
- **Sintetizar minúsculas desde las mayúsculas con `forma-synth`:** rechazada; contradice ADR 0010 (rechazar antes que crear glifos mediocres).
- **Engrosar contornos para una negrita en este hito:** rechazada por la misma razón; los pesos llegan con multi-master (Hito 5).
- **Emuladores de iOS y Android en la CI:** costosos de instalar y mantener; los motores de texto de macOS (CoreText, el mismo de iOS), Chrome y HarfBuzz cubren la altura de línea, y el teléfono real queda como prueba manual.

## Consecuencias

- El formato sube a v4; los documentos v3 se migran con respaldo.
- La exportación siempre mide la caja de los glifos (costo lineal en el número de glifos).
- Las fuentes existentes cambian al reexportarlas: `fsType`, `win`, `fsSelection` y `gasp`. Es intencional.
- `validate` gana el objetivo `app` con códigos estables nuevos.
