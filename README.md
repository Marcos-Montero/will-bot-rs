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

## Migration status

| Area | Verification and remaining work |
|---|---|
| State, events and observations | Physical orders, initial and replacement draws, touched orders, rainbow negatives, turn rotation, empty deck, malformed events and seat-local projection have regression tests. |
| Sampling and simulation | Samples respect visible faces, clue evidence and the physical copy counts. Every simulated actor has a separate replay. Forced first actions share a referee deck. CI requires identical actions, reasons and final scores for five full paired forecasts with the search deadline expired. Live search can finish at different times on each target. |
| H-Group | The port includes public and private elimination, links, projected stacks, finesses, bluffs, chop moves, discard signals, rewinds, clue search and urgent actions. Interpretation of waiting connections and subsequent move selection remain under differential test. |
| Final round | The bounded solver evaluates weighted hidden arrangements from the acting observer, with an optimistic bound and a deadline fallback. Fixtures cover three differently weighted arrangements and last-draw ordering. Strict checks include the final winning play. |
| Browser | Public CI rebuilds the WASM offline from its source archive, exercises a real Chrome worker and compares both compiled targets. See the [benchmark report](benchmarks/README.md) for measured environments, revisions and trial data. |

The [browser releases](https://github.com/Marcos-Montero/will-bot-rs/releases) include the worker, loader and corresponding offline-buildable source archive. CI checks the original upstream suite at its pinned revision, then replays its 169 reconstructible decisions and the 337 additional observers through both compiled targets. See the [fixture eligibility rules](oracle/upstream-suite/README.md).

Revision 95fc257 reproduces the JS action, reason, complete private identity masks and common chop moves on **8,203/8,203 turns** from 130 complete games with an expired search deadline. JS, native and WASM also match across **2,043/2,043 observations** in the independent opening matrix, **169/169 decisions** from upstream and **337/337 nonacting views**. The complete-game comparison follows the JS trajectories one turn at a time. Paired forecast tests also run each engine's own continuation on the same initial physical deck. [Full-game audit](oracle/reports/95fc257-expired-deadline.json) · [Second seed](oracle/reports/95fc257-second-seed.json) · [Upstream results](oracle/reports/95fc257-upstream.json) · [Harness](oracle/README.md)

To audit complete games at all supported tables, run the following command after building the CLI and WASM. The script caches seeded public-oracle observations per table, writes per-field counts and the first disagreement to `audit.json`, and exits nonzero for any remaining difference. Use `--filter base-2p-5c-` to run a single table. Timing figures and sample counts are tied to the revision that produced them.

```sh
node scripts/audit-full.mjs --combined --cache /tmp/will-bot-audit --seed 1200 --turns 150 \
  --native target/release/will-bot --wasm dist/will_bot_rs_bg.wasm
```

See LICENSE and NOTICE for upstream credit and the GPLv3 license.
