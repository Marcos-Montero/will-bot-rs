# Independent replay review of d5183e5

The review used a clean checkout of `d5183e5453a14bdd7619bdd962def75d3b4ae5e5`, the vendored JavaScript oracle, the native release binary and the WASM made from the same commit. The machine was a native Apple Silicon Mac running Node 26.5.1. All observations below are synthetic except the anonymous H5 blue-four regression. The figures describe this commit before subsequent changes.

## Reproduction

```sh
git checkout d5183e5453a14bdd7619bdd962def75d3b4ae5e5
cargo build --release --locked
./scripts/build-wasm.sh
node oracle/compare.mjs --matrix --seed 32602 --turns 150 \
  --filter base-3p-4c-h5- --dump > /tmp/will-new-trajectory.ndjson
node oracle/compare.mjs --input /tmp/will-new-trajectory.ndjson --combined \
  --native target/release/will-bot --wasm dist/will_bot_rs_bg.wasm
node oracle/regressions.mjs --native target/release/will-bot --wasm dist/will_bot_rs_bg.wasm
```

The seeded trajectory derives deal 32702 from seed 32602. Each observation is projected to the active seat before the JS oracle chooses its next move. The comparison command exits nonzero and prints the disagreements. The named regression command passes on both compiled targets, including the declined-finesse replay, projected stacks and the previously connected rank.

| Pair over 60 turns | Action | Explanation | All actor belief masks | Chop-moved orders | All four |
| --- | ---: | ---: | ---: | ---: | ---: |
| JS / native | 51 | 52 | 44 | 60 | 44 |
| JS / WASM | 51 | 52 | 44 | 60 | 44 |
| Native / WASM | 60 | 60 | 60 | 60 | 60 |

At turn 2, two prior clues have been given. Seat 0 gave a five to seat 2 touching order 9. Seat 1 then gave a two to seat 0 touching orders 1 and 3. JS rejects red 2 on order 3 because its physical interpretation requires the recipient to play blue 1 as a hidden finesse, then red 1 from a different slot. Rust retains red 2 as a single symmetric connection. The literal possibility mask is 2164802 on both engines. The inference mask is 2164800 on JS and 2164802 on Rust. JS gives rank 4 to seat 1 and Rust gives red to seat 0, both with reason `efficient-clue`. The rank-clue route selection in `src/engine/focus.rs` around line 1754 masks the receiver’s cards during the search for alternatives. The corresponding physical and symmetric checks are in `focus-possible.js` and `connection-helper.js`. This first difference arises in clue interpretation. The literal masks alone do not account for it.

Two ties in this trajectory preserve the first maximum. On turn 50, rank 3 and red to seat 1 each score 1.101. All engines give rank 3 with reason `efficient-clue`. On turn 56, rank 4 to seat 0 and red to seats 0 and 1 each score 1.601. All give rank 4 to seat 0 with reason `endgame-clue`. The scores can be obtained from `find_clues` and `find_clue_value` in the JS reference and from `inspect-clues` on either compiled target.

## H5, final plays and timeouts

For each fixture below, pass its observation to `reference(observation, budgetMs)` in `oracle/reference.mjs`, and submit `{op:"decide", observation, endgameBudgetMs:budgetMs}` to native and WASM. The JS wrapper maps a zero budget to an already expired deadline. All three engines chose the same physical move in every cell.

| Fixture and chosen action | 0 ms | 1,000 ms | 30,000 ms |
| --- | --- | --- | --- |
| H5 blue-four, play order 34 | All priority-play | All priority-play | All priority-play |
| Last winning play, play order 49 | JS endgame-search, Rust last-turn-play | All endgame-search | All endgame-search |
| Three arrangements, play order 45 | All priority-play | JS priority-play, Rust endgame-search | All endgame-search |

The last-winning-play zero-budget difference is reproducible with an expired deadline. JS checks a completely deduced trivial win before testing the deadline. The Rust solver in `src/engine/endgame.rs` returns immediately when the budget is zero. The 1,000 ms three-arrangement result depended on the host’s live clock. It converged when repeated with the 30,000 ms budget.
