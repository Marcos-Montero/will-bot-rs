# will-bot-rs

Independent Rust port of the Will-Bot 1.12.0 H-Group Hanabi
engine. The pinned behavior reference is the upstream revision in NOTICE
plus Finesse's browser changes. The JavaScript in oracle/ runs only in tests
and comparison benchmarks. The native CLI and browser worker call Rust.

## Build and exercise the engine

Install Rust through rustup and Node 24 or later. This repository pins Rust,
Cargo dependencies and the wasm-bindgen generator version.

```sh
cargo test --locked
cargo build --release --locked
cargo install --locked wasm-bindgen-cli --version 0.2.130
scripts/build-wasm.sh
node scripts/browser-smoke.mjs
node --test tests/parity-oracle.test.mjs
node oracle/compare.mjs --native target/release/will-bot --wasm dist/will_bot_rs_bg.wasm --matrix --turns 2
```

The final command checks actions, selected reason codes and private inference
masks against identical JS histories. Differences give a failing exit code.
A clean build puts the matching source archive and Git revision in dist/.
CI publishes that directory as a downloadable artifact on each successful run.

The CLI reads one JSON request per line and writes one response per line.
A raw observation contains variant, level, playerCount, handSize, seat and
events. The response contains action and reason. Physical card orders survive
draws and removals. Each seat receives -1 for both fields of its own draws.
The browser equivalent is a module worker created from dist/worker.mjs.

| Request | Additional input | Output |
|---|---|---|
| Raw observation | — | action, reason |
| op=analyze | observation, optional endgameBudgetMs | action, reason, beliefs and chopMoved in one replay |
| op=inspect | observation | beliefs by live order, with possible and inferred bitmasks |
| op=candidates | observation | distinct candidate actions, including eligible stalls |
| op=sample | observation, integer seed | compatible ordered deck |
| op=simulate | observation, sampled deck, optional firstAction and endgameBudgetMs | final score |

Forecasting replays one independently masked observation per seat. The sampled
deck is a referee input and is never passed to the decision function. The
same deck can be reused with different forced first actions for paired reviews.
Live decisions allow 30 seconds for an endgame search. Forecast continuations
use the reference's 100 ms wall-clock budget. Tests can pass
`endgameBudgetMs: 0` on a simulation for a deterministic deadline. A forced
finish with a fully known hand and empty deck is resolved immediately. Other
positions use the H-Group fallback. Run `node scripts/check-rollouts.mjs` to
compare complete forced and unforced continuations and the last winning play.
A real deadline can expire at a different search node on another machine.

## Supported tables and migration status

Base and Rainbow support 2 players with 5 cards, 3 with either 4 or 5 cards,
and 4 or 5 players with 4 cards. H-Group levels are 1–11, 13 and 14.

| Area | Verification and remaining work |
|---|---|
| State, events and observations | Physical orders, initial and replacement draws, touched orders, rainbow negatives, turn rotation, empty deck, malformed events and seat-local projection have regression tests. |
| Sampling and simulation | Samples respect visible faces, clue evidence and the physical copy counts. Every simulated actor has a separate replay. Forced first actions share a referee deck. CI requires identical actions, reasons and final scores for five full paired forecasts with the search deadline expired. Live search can finish at different times on each target. |
| H-Group | The port includes public and private elimination, links, projected stacks, finesses, bluffs, chop moves, discard signals, rewinds, clue search and urgent actions. The complete-game and upstream differential suites cover waiting connections and subsequent move selection. |
| Final round | The bounded solver evaluates weighted hidden arrangements from the acting observer, with an optimistic bound and a deadline fallback. Fixtures cover three differently weighted arrangements and last-draw ordering. Strict checks include the final winning play. |
| Browser | Public CI rebuilds the WASM offline from its source archive, exercises a real Chrome worker and compares both compiled targets. See the [benchmark report](benchmarks/README.md) for measured environments, revisions and trial data. |

The [browser releases](https://github.com/Marcos-Montero/will-bot-rs/releases) include the worker, loader and corresponding offline-buildable source archive. CI checks the original upstream suite at its pinned revision, then replays its 169 reconstructible decisions and the 337 additional observers through both compiled targets. See the [fixture eligibility rules](oracle/upstream-suite/README.md).

With the endgame deadline expired, the JS reference, native Rust and WASM at
`b9d5de1` agree on all **8,203 pre-turn observations** in the 130 recorded
games, across every supported level, table size and variant. Each comparison
requires an identical physical action, reason code, private possibility and
inference masks, and chop-moved orders. They also agree on **2,043** opening
observations and fixtures, **169** decisions from the upstream suite and
**337** additional nonacting views. Five unforced forecasts on matching deals
finish with the same 347 actions, reasons and final scores. [Full-game audit](oracle/reports/b9d5de1-expired-deadline.json) · [Second seed](oracle/reports/b9d5de1-second-seed.json) · [Upstream results](oracle/reports/b9d5de1-upstream.json) · [Forecast traces](oracle/reports/b9d5de1-paired-forecasts.json)

Six further, independently selected full games contribute **409/409** turns
with all fields matching at the controlled deadline. Two alternative compatible
deals produced identical decisions at every turn, and both compiled targets
rejected all 409 observations containing a hidden face. [Independent review and seat privacy](oracle/reports/b9d5de1-independent-games.json)

When the reference completed its live endgame search, native and WASM
reproduced its physical choice and explanation on all **505** positions in
this corpus. With an actual clock, one engine can finish while another takes
the deadline fallback. See the [solver audit](oracle/reports/b9d5de1-endgames.json), [deadline measurements](oracle/reports/52a6d61-search-budgets.json), and [weighted five-player regression](oracle/reports/95fc257-search-branch.json).

To audit complete games at all supported tables, run the following command after building the CLI and WASM. The script replays the recorded physical histories, caches oracle observations by table, and writes per-field counts and the first disagreement to `audit.json`. Any difference fails the run. Use `--filter base-2p-5c-` to run a single table. Timing figures and sample counts are tied to the revision that produced them.

```sh
node scripts/audit-full.mjs --recorded --combined --budget 0 --cache /tmp/will-bot-audit --seed 1200 --turns 150 \
  --native target/release/will-bot --wasm dist/will_bot_rs_bg.wasm
```

See LICENSE and NOTICE for upstream credit and the GPLv3 license.
