# Score y latencia de decisión de Will-Bot

| Modalidad | Jugadores | Máximo | Score medio JS | Score medio Rust/WASM | JS ms/decisión | Rust/WASM ms/decisión |
|---|---:|---:|---:|---:|---:|---:|
| Normal | 2 | 25 | 22,125 | 22,125 | 131,1663 | 3,2826 |
| Normal | 3 | 25 | 23,500 | 23,875 | 625,7761 | 144,1495 |
| Normal | 4 | 25 | 23,625 | 23,625 | 557,1863 | 152,1406 |
| Normal | 5 | 25 | 23,375 | 23,375 | 710,8035 | 16,7444 |
| Multicolor | 2 | 30 | 27,625 | 28,500 | 422,5719 | 104,5533 |
| Multicolor | 3 | 30 | 29,250 | 29,250 | 721,8030 | 447,1139 |
| Multicolor | 4 | 30 | 25,500 | 27,875 | 995,4860 | 378,9504 |
| Multicolor | 5 | 30 | 28,750 | 27,500 | 1383,9012 | 246,0217 |
| Pólvora | 2 | 30 | N/D | 20,375 | N/D | 0,0995 |
| Pólvora | 3 | 30 | N/D | 22,125 | N/D | 0,0916 |
| Pólvora | 4 | 30 | N/D | 21,125 | N/D | 0,0906 |
| Pólvora | 5 | 30 | N/D | 19,875 | N/D | 0,0898 |
| Pólvora + multicolor | 2 | 35 | N/D | 18,625 | N/D | 0,1192 |
| Pólvora + multicolor | 3 | 35 | N/D | 23,625 | N/D | 0,1072 |
| Pólvora + multicolor | 4 | 35 | N/D | 21,375 | N/D | 0,1078 |
| Pólvora + multicolor | 5 | 35 | N/D | 21,750 | N/D | 0,1037 |

192 partidas completas incluidas en las medias, de 194 intentos medidos. Cada celda disponible reúne ocho partidas completas con el primer turno en el asiento 0. Las semillas comienzan en 10001. Si un motor falla, se registran ambos intentos y se juega con los dos motores la siguiente semilla de la misma modalidad y número de jugadores hasta completar ocho parejas. El CSV resumen enumera las semillas incluidas en cada fila. Se excluyó la partida de calentamiento con semilla 10000 de cada configuración y motor.

El score es la media por partida. La latencia es el tiempo total de decisión dividido entre todos los turnos medidos. Incluye reconstruir y decidir desde la observación privada ya preparada. La carga, la proyección de la observación y la aplicación de la acción por el árbitro se midieron fuera de ese intervalo.

Node v26.5.1 en Apple M3 Pro, darwin 25.5.0 arm64. H-Group se probó en nivel 1 con el presupuesto de final de 30.000 ms. Las variantes de pólvora usan la política FinesseGunpowder. N/D indica que el adaptador Will-Bot JS de Finesse carece de esas reglas.

De las 64 parejas H-Group, 34 coincidieron en todas las acciones y motivos, 11 coincidieron en todas las acciones con algún motivo diferente y 19 tuvieron al menos una acción diferente. El CSV por partida identifica la primera acción diferente y los desacuerdos de motivos con acciones iguales en el tramo común. A partir de la primera acción diferente las observaciones pueden divergir.

Finesse `faf49827b44da79bc83a9fe382aca853574a6451`. Motor Rust `d40902d70663378eeb13368f5e3526dd554ce5b2`. WASM SHA-256 `be9fe32178c990bc26d3ab4b713ece725f240348bc9d300e60a3898a90feac56`.

Normal a dos jugadores y las dos modalidades con pólvora se midieron en serie. El resto de H-Group se ejecutó en hasta cuatro grupos simultáneos en el mismo ordenador. Los dos motores de cada pareja se alternaron dentro del mismo grupo. [Datos por turno y órdenes para reproducir las partidas](trials.zip).

## Partidas excluidas

- Multicolor, 4 jugadores, semilla 10002, js, tras 66 decisiones completadas. `Error: order 58 has no more possible ids after removing m3! 58,56,43,2 2`.

El archivo attempts-excluded.csv contiene el estado, el score disponible, el hash del mazo y los tiempos de las decisiones completadas por ambos motores en cada pareja excluida.

Los [resultados por configuración](summary.csv) y los [resultados por partida](games.csv) proceden del WASM publicado de la versión 0.2.0. El [archivo de ensayos](trials.zip) incluye los datos por turno, el informe de los intentos excluidos y los arneses usados, sin el código de Finesse. El SHA-256 del archivo es `7e66af05e47002a939943fe404355600995ca1a8fd1b0d130d3a5c2cbb375706`.

Las ocho parejas de multicolor a cinco jugadores dieron tres empates y cinco repartos en los que JS consiguió más puntos. En multicolor a cuatro, la semilla de sustitución 10009 terminó 13–30 y explica 17 de los 19 puntos acumulados de diferencia. El historial de cada reparto permite distinguir los cambios de puntuación de los cambios de jugada.

[Controles de paridad de la revisión posterior](revision.md).
