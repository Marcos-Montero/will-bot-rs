# Physical Android browser benchmark

On 12 December 2026 a Google Pixel 11 Pro running Android 17 compared the
adapted Will-Bot JavaScript engine at `7fe96649b09476ed6f5b8f5bd53004ced3b3b396`
with the clean Rust WASM release build at
`369b72ad52cf258add6b783f75af5e2f6e265e03`. Chrome Mobile reported major
version 158 and seven logical threads. The WASM file served by the benchmark
and by the Finesse app had SHA-256
`be0f6a065ef708f60d9462761d3e7c31697ab91f4eefb3ce6bc79d4f5b6579d8`.

The first populated React histogram appeared after a median **210 ms with
WASM** and **1,317 ms with JavaScript** across three paired seeds. WASM
completed more forecasts in both ten-second windows at each position. The
opening decision was slower with WASM in these trials.

| Position | Engine | Median decision (3 trials) | First completed score (2 trials) | Completed games in 10 s |
| --- | --- | ---: | ---: | ---: |
| Opening | JS | 175.3 ms | 2,729.2 / 34,047.7 ms | 4 / 0 |
| Opening | WASM | 1,425.8 ms | 994.4 / 465.3 ms | 43 / 39 |
| Final round | JS | 826.7 ms | 3,677.1 / 18,571.6 ms | 1 / 0 |
| Final round | WASM | 297.9 ms | 1,060.6 / 589.8 ms | 23 / 18 |

Both engines gave a rank-two clue in the opening and played order 46 in the
final round, with matching reasons. The first four paired opening scores
were 16, 22, 12, 20 in JS and 16, 23, 12, 20 in WASM. Every recorded
final-round score was 18. The two JS forecast trials with zero completed
scores inside the window eventually delivered a sample after the deadline.
The raw trials retain those latencies. [Opening measurements](369b72a-pixel-11-pro-opening.json) and [final-round measurements](369b72a-pixel-11-pro-last-round.json).

| React histogram seed | JavaScript | WASM |
| ---: | ---: | ---: |
| 122506 | 2,581.5 ms | 521.8 ms |
| 122507 | 1,147.8 ms | 134.5 ms |
| 122508 | 1,316.7 ms | 209.7 ms |

Each React trial displayed one completed sample when the observer saw its
first populated summary. [React measurements](369b72a-pixel-11-pro-react-histogram.json).

## Conditions

The browser loaded three local HTTP pages over Android reverse port forwarding.
The opening position is a two-player Base H1 table with five cards per player.
The final round uses four players at Base H5 with an empty deck. Each timing
starts at fresh module-worker creation. The browser retained its normal caches
and the engines ran sequentially in alternating order. Each forecast trial
counts complete scores received in a ten-second window. If the first sample
arrives later, its measured latency is recorded and that window contains zero
scores. Opening samples use identical compatible decks from seed 122506 and a
live 100 ms search budget per simulated turn. The device's temperature, power
mode and background scheduling were unmeasured.

The React measurement mounts Finesse's production `WillScoreProbabilityBar`
and observes the first populated histogram summary in its DOM. It pairs
providers on seeds 122506, 122507 and 122508. The Finesse checkout was based
on `847be0d46f3f3e502b57f267bb02e369d8487b64` with the new engine staged locally.
