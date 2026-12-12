# Differential tests

The pinned engine under `reference/` reproduces the Will-Bot 1.12.0 decision worker adapted by Finesse. It uses no npm packages. Run these commands from the repository root with Node 24 or newer.

```sh
node --test tests/parity-oracle.test.mjs
cargo build --locked --release --bin will-bot
scripts/build-wasm.sh
node oracle/compare.mjs --matrix --seed 1200 --turns 2 \
  --native target/release/will-bot --wasm dist/will_bot_rs_bg.wasm
```

The last command checks each combination of 13 supported levels, 2 variants, and 5 table configurations, including three-player hands of four and five. Each seed selects a shuffled physical deck. Each position is projected for the acting seat, then the JS move advances the test referee. Later comparisons stay on the same reference trajectory after the first disagreement. Use `--turns 150` to play complete games, `--seed` for another family of deals, or `--filter base-3p-5c-h1-` for a narrower run. Without `--matrix` the runner selects one level per variant and table configuration.

The CLI reports exact equality of the action including physical order, the explanation branch and the actor's possible and inferred masks for every live card, along with the common chop-moved orders. Mask bit `5*suitIndex + rank - 1` identifies one suit and rank. JS, native and WASM each receive the same input. A mismatch or engine error exits nonzero. Add `--equivalence` to require cross-target equivalence only. This still prints all JS disagreements and rejects errors on either compiled target. Use `--dump` to emit each observation together with its JS expectations as NDJSON. The suite compares the actual chosen move even in tied positions. A different move alone does not establish a tie. Search-budget-dependent decisions need a separate timing investigation before attributing the difference to a timeout.

```sh
node oracle/compare.mjs --filter blue-four --dump
node oracle/compare.mjs --filter empty-deck --native target/release/will-bot
```

The H5 blue-four fixture contains only seat-scoped event fields. The actor can see two blue threes, the blue stack is at two, and a symmetric finesse demonstration causes Will to identify its freshly clued order 34 as blue three. Will chooses that card with reason `priority-play`. Its actual identity, revealed by the subsequent failed play, is blue four. The fixture ends before the misplay. Its hidden draws all remain unknown. The four-seat empty-deck fixture replays a synthetic 51-move prefix and then asks the oracle for each remaining turn. Additional fixtures cover order, trash, five and tempo chop moves, a hidden layer, and H11/H13 bluffs. The three basic color-clue cases come from the upstream level-1 suite. Their original red-one focus assertions run independently of the generated decision expectations. [Upstream play clue tests](https://github.com/will-hanabi-bot/hanabi-bot/blob/7fe96649b09476ed6f5b8f5bd53004ced3b3b396/test/h-group/level-1/play-clues.js)


A diagnostic replay compares a specific recorded turn with the search deadline
expired and with a chosen wall-clock budget. It prints each engine's selected
branch, wall time and scored play/save clues. Competing actions with the same
score can still differ by clue eligibility, urgency, seat order or a reserved
giver. The raw scores and both selections are retained for review.

```sh
node oracle/diagnose.mjs --input corpus.ndjson --id rainbow-3p-5c-h5-s1401-t4 \
  --budget 100 --native target/release/will-bot --wasm dist/will_bot_rs_bg.wasm
node oracle/signal-cases.mjs --native target/release/will-bot --wasm dist/will_bot_rs_bg.wasm
node oracle/fix-cases.mjs --native target/release/will-bot --wasm dist/will_bot_rs_bg.wasm
```

[Measured complete-game groups at revision 687daad](reports/687daad-full-games.json)
include per-level turn counts and independent comparisons of decisions,
reason codes, private belief snapshots and common chop moves.

[All 130 complete games at revision 2fbce8f](reports/2fbce8f-full-games.json) cover 8,203 acting-seat observations. JS and WASM agreed on 7,658 actions, 7,691 reasons, 6,603 complete private-belief snapshots, and 7,892 chop-move lists. Both compiled targets agreed on 8,202 actions, 8,200 reasons, and every belief and chop-move snapshot. The report identifies the first disagreement in each game, includes the engine hashes and preserves each compiled-target discrepancy separately. All three positions with a compiled-target difference reproduced the same action and reason on JS, native and WASM when rerun with the deadline expired and again with a 1,000 ms budget. The audit used a 30,000 ms wall-clock budget.

For a turn-by-turn audit of the benchmark's opening, run
`node oracle/forecast-parity.mjs 5 100`. The two engines see the same seat
observation on each reference move. The report also runs a complete native
continuation on the same physical deck. Add `--wasm dist/will_bot_rs_bg.wasm`
to include the browser binary, and `--strict` to fail on a different action,
reason or final score. The second argument is the endgame
budget in milliseconds. Use zero to compare the deterministic fallback.

The complete-game cache at seed 1200 contains 8,203 pre-turn observations
from 130 games. Each of the 13 H-Group levels is run in both variants, at
each of the five supported table configurations. The corpus is generated
from the public oracle with `scripts/audit-full.mjs`. Its `--combined` flag
compares decision, beliefs and chop moves from one Rust reconstruction per
actor and target. Omit the flag for binaries predating the analyze operation.
