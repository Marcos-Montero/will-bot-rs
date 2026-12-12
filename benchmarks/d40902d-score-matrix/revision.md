# Revisión de las diferencias entre motores

La tabla de puntuaciones y tiempos de esta carpeta corresponde al WASM publicado de `d40902d`. En 19 de las 64 parejas H-Group los motores eligieron acciones distintas. Para estudiar cada primera divergencia se reconstruyó la misma observación privada para ambos motores a partir del prefijo de acciones idénticas.

Al expirar inmediatamente la búsqueda de final de partida, la acción y el motivo coincidieron en 5 de las 19 posiciones con el binario publicado. Al repetir el control con la revisión Rust `e4db1222865fb3dc8881223110aa96fd87bd8d19`, coincidieron en 19 de 19. El CSV codifica acciones como tipo/destino/valor, omitiendo el valor para jugar o descartar. [Comparación por posición](first-divergences.csv).

Corregir la primera diferencia modifica la trayectoria de la partida. En multicolor a dos, semilla 10006, al repetir la partida con la revisión `26b1cb9` y el presupuesto de 30 segundos, ambos motores coincidieron en los primeros 59 turnos. En el turno 60 JS descartó la carta 34 y Rust jugó la 46. La diferencia se reprodujo al consultar exactamente la misma observación con presupuestos de cero y 30.000 ms. JS terminó con 22 puntos, el WASM publicado con 29 y la revisión intermedia con 27. [Observación de seguimiento](rainbow-2-10006-followup.json).
