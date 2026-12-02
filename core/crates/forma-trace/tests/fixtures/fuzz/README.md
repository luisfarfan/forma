# Entradas del fuzzer

Entradas que el fuzzer nocturno (`core/fuzz`, objetivo `image_decode`) encontró problemáticas. Son bytes generados por libFuzzer a partir de nuestro propio corpus: no contienen material de terceros.

- `dust-column.jpg` (2026-10-19): JPEG de 16 × 57 616 px. Cada fila guarda hasta 129 485 manchas, y la fusión por pares de una fila tardaba más de 10 s bajo los sanitizadores. Test: `analyze.rs::a_column_of_dust_is_analyzed_quickly`.
- `row-column.jpg` (falló del 2026-11-09 al 2026-11-27): JPEG de 16 × 64 011 px con 95 995 piezas en 39 998 filas. Al agruparlas en filas, cada pieza se comparaba con todas las filas ya encontradas (cuadrático), y el análisis tardaba más de 10 s bajo los sanitizadores. Ahora salen de la búsqueda las filas que terminan por encima de la pieza. Tests: `analyze.rs::a_column_of_rows_is_grouped_quickly` y, en `candidates.rs`, `a_column_of_rows_is_grouped_in_linear_time` y `rows_leaving_the_search_change_no_grouping` (mismo resultado que antes).
