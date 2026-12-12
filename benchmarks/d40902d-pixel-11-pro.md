# Release 0.2.0 on a physical Pixel 11 Pro

The first populated Finesse histogram appeared in a median of **507 ms with
WASM** and **4,067 ms with JavaScript** across three paired seeds. In two
ten-second windows from the opening, WASM completed 72 games each time.
JavaScript completed eight and five.

The device ran Android 17 on 12 December 2026. Chrome Mobile reported major
version 158 and seven logical threads. Both benchmark pages and Finesse
served the Ubuntu CI release of Rust commit
`d40902d70663378eeb13368f5e3526dd554ce5b2`. Each served WASM file had
SHA-256 `be9fe32178c990bc26d3ab4b713ece725f240348bc9d300e60a3898a90feac56`.
The Finesse checkout was `faf49827b44da79bc83a9fe382aca853574a6451`.
The JavaScript engine used upstream `7fe96649b09476ed6f5b8f5bd53004ced3b3b396`.

| Position | Engine | Median decision (3 trials) | Time to first score (2 trials) | Completed games in 10 s |
| --- | --- | ---: | ---: | ---: |
| Opening, Base H1, 2 players | JS | 185.6 ms | 1,634.6 / 2,188.0 ms | 8 / 5 |
| Opening, Base H1, 2 players | WASM | 213.2 ms | 347.8 / 283.9 ms | 72 / 72 |
| Final round, Base H5, 4 players | JS | 881.0 ms | 11,441.0 / 16,210.3 ms | 0 / 0 |
| Final round, Base H5, 4 players | WASM | 282.4 ms | 1,253.3 / 690.4 ms | 19 / 17 |

Both engines gave a rank-two clue to seat 1 in the opening and played order
46 in the final round in every decision trial. The first five opening
forecasts scored 16, 22, 12, 20, 17 in JS and 16, 23, 12, 20, 17 in WASM.
At the second seed the 100 ms endgame deadline can change the move. The final
round returned 18 for the first five WASM samples in each window. Both JS
trials delivered their first score after the window closed.
[Opening trials](d40902d-pixel-11-pro-opening.json), [final-round trials](d40902d-pixel-11-pro-last-round.json), [replay of the deadline-sensitive move](../oracle/reports/369b72a-live-forecast.md).

| React histogram seed | JavaScript | WASM |
| ---: | ---: | ---: |
| 122506 | 1,591.3 ms | 506.9 ms |
| 122507 | 4,507.3 ms | 162.2 ms |
| 122508 | 4,067.4 ms | 767.6 ms |

Each timing starts just before rendering the production
`WillScoreProbabilityBar` and ends when its first populated summary appears
in the DOM. All six summaries displayed one completed simulation.
[React trials](d40902d-pixel-11-pro-react-histogram.json).

## Measurement conditions

Chrome loaded the three pages over local reverse port forwarding. Each
policy trial started a new module worker and used normal browser caches.
The engines ran sequentially in alternating order. The opening fixes one
visible hand and draws compatible deals from seed 122506. The final round
uses the same fully dealt position each time. Policy and forecasts used
the normal live endgame deadline of 100 ms. Temperature, power mode and
background scheduling were unmeasured.
