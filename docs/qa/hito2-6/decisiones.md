# Hito 2.6: decisiones de ejecución

Cada decisión dice qué se resolvió, por qué y qué cuesta si resulta equivocada. Las que cambian lo que dice la especificación se recogen en su §11.

## Metadatos y exportación (tareas 1–3)

1. `vendor_id: ""` borra el campo, igual que los demás textos; no da error. Costo: un agente puede borrar el vendor.
2. Un comando nuevo, `SetFontMetadata`, en lugar de agrandar `SetFontInfo`. `font_set_info` emite uno o los dos en la misma transacción.
3. `license_preset: ofl-1.1` escribe el texto completo de la OFL, como pide SIL ("How do I apply the OFL"), no el aviso corto de Google Fonts.
4. Límite de 16 KiB por campo de texto de la tabla `name` (`LIMIT_EXCEEDED`).
5. `gasp` con los cuatro bits (0x000F, `rangeMaxPPEM` 0xFFFF): es lo que escribe `gftools fix-nonhinting` y lo que recomienda fontspector.
6. El `name` 5 es `Version M.mmm;fontc 1.0.0`: fontc siempre agrega su sello. Los tests comparan el comienzo.
7. `win` cae a la línea solo si ningún glifo exportado tiene contorno.
8. `achVendID` se escribe como `NONE` si no hay vendor (fontc siempre escribe el campo); `validate` avisa con `app.vendor_missing`.

## Métricas y validación (tareas 4–5)

9. `metrics_fit` va al final del registro: las demás herramientas conservan su posición en `tools/list`.
10. Las mayúsculas se centran con la altura medida de `H` (si no hay, `I` o `E`), no con la declarada.
11. Los valores se redondean hacia afuera (ascendente hacia arriba, descendente hacia abajo): nada medido queda fuera de la línea.
12. `app.glyph_above_line` y `app.glyph_below_line` son errores; la línea floja o apretada y las alturas que no coinciden son avisos.
13. `app.unicase_in_cased_font` salta cuando un glifo lleva mayúscula y minúscula y otro glifo es solo minúscula.
14. No hay chequeo de `hhea` contra `typo`: la exportación siempre los escribe iguales.

## Perfiles y síntesis (tareas 6–7 y 11)

15. Las marcas que no están en AGLFN conservan los nombres del proyecto (`circumflexcomb`, `ringcomb`, `cedillacomb`, `caroncomb`).
16. `cedillacomb` queda como `needs_design`: la síntesis solo sabe poner marcas arriba.
17. `ª` y `º` son esqueletos propios, no `a`/`o` reducidas: reducir solo el ancho las aplastaría.
18. Las marcas latinas (grave, circunfleja, anillo, carón, cedilla) solo se sintetizan para `latin-west`. En `latin-es-en` ninguna letra las usa, y quedaban inalcanzables (el oráculo lo encontró: fontspector `unreachable_glyphs`).

## Minúsculas desde una imagen (tareas 8–10)

19. El perfil por defecto es `latin-es-en` si la hoja dibuja una minúscula de verdad (la minúscula de una mayúscula: `ª` y `º` no cuentan) o si el documento ya tiene una; si no, `unicase-es`.
20. `latin-west` compone también las demás letras acentuadas de Windows-1252 (44) cuando existen la base y la marca; la cedilla va abajo.
21. Una letra cuya base o marca no tiene contorno se salta, con el aviso `compose_skipped`, en lugar de abortar la llamada.
22. `dotlessi` se deriva de `i` quitando el contorno más alto que empieza por encima de la altura de x. Si el punto no está separado, se avisa con `needs_design`. La derivada queda marcada en su procedencia (`Composed`, estrategia `derive:i`) y se deriva otra vez cuando la `i` se vuelve a trazar. Una `dotlessi` dibujada o editada a mano no se toca; una aprobada vuelve a quedar pendiente, porque su aprobación era para la `i` anterior.
23. La línea de una fila se mide con las cajas de píxel enteras de sus letras, hasta ~1 px más alta que la tinta.
24. Con mayúsculas en la hoja, todas las filas toman su escala y la altura de x se mide y se escribe en el master. Solo una hoja de puras minúsculas escala su línea de x a la del master. Una fila de minúsculas sin letras de altura de x toma la escala de la hoja; se salta (`row_unscalable`) solo si ninguna fila de la hoja da una escala.
25. El código de una minúscula que una mayúscula unicase también lleva pasa al glifo nuevo (aviso `codepoint_moved`) en los dos modos, y aunque la mayúscula se trace otra vez en la misma llamada, en cualquier orden de filas.
26. En modo `add`, el espaciado cubre solo los glifos nuevos: reespaciar movería las mayúsculas. El kerning cubre los nuevos entre sí y contra los glifos que ya había (To, Va), sin tocar los pares entre glifos viejos. Si los pares contra los viejos no caben en una transacción, se kernean los nuevos entre sí, y el aviso `kerning_partial` pide completar con `kerning_auto`.
27. El kerning se calcula entero antes de cambiar nada. Primero se intenta glifo a glifo; si no cabe en una transacción (2000 comandos), se intenta con grupos. Si tampoco cabe, el kerning queda como estaba y un aviso dice que se haga con `kerning_auto`.
28. "IA" se detecta como palabra entera (`IA` o `AI`) en `source_label`. Las hojas etiquetadas así, o cualquier hoja etiquetada bajo la política `auto`, esperan una mirada glifo por glifo.
29. La hoja del criterio 1 incluye una fila de cifras y otra `& @ €`: el `1` y el `8` de una letra manuscrita no siguen un esqueleto, y `& @ €` no tienen receta.

## Revisiones independientes

- **Bloque B** (exportación, métricas, validación): 0 críticos y 2 importantes, corregidos con un test que primero falló:
  1. `usWinAscent` quedaba por debajo de `head.yMax`, porque los puntos fuera de curva de las cuadráticas pasan la cima de la cúbica exacta. Ahora la compilación iguala `win` a la caja del binario.
  2. La tabla `name` se descartaba en silencio pasados los 64 KiB. Ahora hay límites por campo y un presupuesto total.

  De los menores, se corrigieron cinco y el séptimo es la decisión 8. La corrida del oráculo encontró además un FAIL: los nombres terminaban en un salto de línea. Ahora se recortan al exportar.
- **Bloques C y D** (perfiles, síntesis, minúsculas): 0 críticos y 5 importantes, todos corregidos con un test que primero falló:
  1. Una hoja con las minúsculas antes de las mayúsculas fallaba sobre una fuente unicase.
  2. `ª` y `º` convertían una hoja de mayúsculas en `latin-es-en`.
  3. Al volver a trazar la `i`, `dotlessi` quedaba vieja.
  4. Una hoja completa de mayúsculas y minúsculas quedaba sin kerning, y al volver a trazarla se borraba.
  5. En modo `add` no se kerneaban las minúsculas nuevas contra las mayúsculas.

  Los menores diferidos (comprobar la altura de x medida, el umbral de filas atípicas en el camino escalado, la `i` con punto de dos contornos, `source_label` con caracteres de control) quedan para un hito posterior.
- **Revisión final** (bloque E: oráculo, escenario, página y las correcciones anteriores): 0 críticos y 2 importantes, corregidos con un test que primero falló:
  1. Una hoja de minúsculas agregada con `add` a una fuente completa quedaba sin ningún kerning, porque los pares contra todos los glifos viejos no cabían.
  2. Una `dotlessi` editada a mano se reemplazaba al volver a trazar la `i`.

  Los menores quedan diferidos:
  - el oráculo trata como fallo el ERROR de red de `fontdata_namecheck`, que el criterio 5 permite;
  - la comparación del `name` 5 es por prefijo;
  - no se reserva lugar en la transacción para el comando de `fit_metrics`;
  - los errores del intento con grupos se informan como "demasiados comandos";
  - la prueba de línea usa caracteres que una fuente puede no tener.
