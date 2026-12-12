# will-bot-rs

Independent Rust port in development of the Will-Bot 1.12.0 H-Group Hanabi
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
| op=inspect | observation | beliefs by live order, with possible and inferred bitmasks |
| op=candidates | observation | up to ten candidate actions |
| op=sample | observation, integer seed | compatible ordered deck |
| op=simulate | observation, sampled deck, optional firstAction | final score |

Forecasting replays one independently masked observation per seat. The sampled
deck is a referee input and is never passed to the decision function. The
same deck can be reused with different forced first actions for paired reviews.

## Migration status

The Rust model, seat projection, physical-copy sampler, native interface and
WASM worker are implemented. The H-Group clue interpretation, connections,
clue search, action priorities and endgame search are under development.
Reference parity is incomplete. See oracle/cases.mjs for the seeded matrix
and the anonymized H5 blue-four and empty-deck replays. Use the differential
command above to identify remaining mismatches before adopting this engine.

See LICENSE and NOTICE for upstream credit and the GPLv3 license.
