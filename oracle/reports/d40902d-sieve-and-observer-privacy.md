# Sieve and observer privacy on d40902d

The release builds from clean commit `d40902d70663378eeb13368f5e3526dd554ce5b2` matched all 348 decisions reached by the original on 48 new Playful Sieve games. All 48 games stopped at a JavaScript exception. Native and WASM reproduced the same error at the same stage in each game. No game in that sample finished normally.

## Sieve decisions and errors

| Comparison | Decisions or states matched | Error states matched |
| --- | ---: | ---: |
| Playful, seeds 10 through 25 on Base, Black5 and Prism5 | 348/348 | 48/48 |
| Sieve actor observations from the original suite | 136/136 | 0 |
| Original Sieve snapshots | 292/292, including 12 original decisions | 0 |
| Additional initialized observer perspectives | 27/27 | 0 |
| Sieve internals, using separate fixture-enabled builds | 3/3, including actions and projected stacks | 0 |
| Previously captured deep RefSieve sample, expired search deadline | 348/348 | 20/20 |
| Its 48 endgame positions, 30-second search budget | 28/28 | 20/20 |

The seeded Playful comparison checked each accepted action and the common and observer values for possible and inferred identities, called-to-play, called-to-discard, finesse, chop move and discard permission. Sieve does not emit a policy reason in the original JavaScript. The unmodified original also reproduced all 348 actions, beliefs and chop moves when replayed independently from the recorded observations.

Forty Playful games stopped on an attempt to write a private card still frozen from its draw. Eight reached the `Game.minimalCopy` depth limit during replay. At an adjacent Black5 position, playing order 0 allowed a direct action on the next turn. Discarding that same order allowed inspection but exceeded the limit when the policy tried to simulate a clue. In another boundary test, changing one visible 2 to a 5 exhausted that identity, copied the private notes and allowed the same play and rewind to complete. Both other conventions accepted that play on either deal.

On Black5, three players, seed 314159, the original RefSieve solver asserted `8 == 3`. Both release targets returned the reference adapter's diagnostic `Invalid reference arrangement: 8 cards for 3 draws`. The table contract tested a second such state where inspection succeeded and the decision failed. Across 12 deals for each of six tables, all 72 forced simulations returned the expected score. Unforced policy produced 60 scores and the 12 expected decision errors. The contract also matched all 746 repeated views and decisions and all 14 exact or Monte Carlo solver calls with colliding suit abbreviations.

## Original test counts

The pinned original revision was `7fe96649b09476ed6f5b8f5bd53004ced3b3b396`. The tests supply their own variant descriptors. The two obsolete external catalogue fetches, which return HTTP 404, were suppressed using the same offline startup adjustment as the repository's original-suite collector.

| JavaScript invocation | Passed | Skipped | Failed |
| --- | ---: | ---: | ---: |
| Original test files in the four convention directories | 600 | 3 | 0 |
| Node's automatic discovery from the complete original checkout | 602 | 3 | 0 |
| Original files in the two Sieve directories | 87 | 2 | 0 |

Automatic discovery also ran the two helper files `test/extra-asserts.js` and `test/test-utils.js` as passing file-level tests. The original omits two RefSieve fix-clue cases and one H-Group rainbow finesse case. The separate Rust/JS Sieve regression runner passed all six tests, including the depth and frozen-card boundaries.

## Privacy and release artifacts

All 14 H-Group trajectories from the earlier audit were replayed against this clean release. Eleven reached the last round. Across 41 turns and 184 observer projections, each target matched the original final score on 184 free simulations and 184 simulations forced to use the original first action. All 184 simulations that supplied an observer's own draw unredacted were rejected. A separate 139-turn sample rejected 139 injected own draws. Two sampling seeds produced 138 different hidden hands and 132 different future stocks across those turns. Both release targets matched the original in all five H5 Blue Four suit transpositions, including ordered review candidates. The trajectories, seeds and reproduction commands are in the [observer privacy report](9f27470-seat-privacy.md).

The Apple Silicon native release binary SHA-256 was `e757ae050b28243bceb82a6e06af4ab34ee892bb32684b388d3c681150e7b9c1`. The WASM SHA-256 was `54b8183691ebd4595b301c6cb2767460304bc1b56517b99e3a6f6d2b21511769`. Rebuilding from the clean release's source archive with Cargo in offline mode produced byte-identical WASM. The runtime and tests used Node 26.5.1. These measurements cover the listed replay and search positions. The 30-second results apply to the observed machine and timings.

## Reproduction

```bash
cargo build --locked --release --bin will-bot
scripts/build-wasm.sh
targets=(--native target/release/will-bot --wasm dist/will_bot_rs_bg.wasm)
node --test tests/sieve-status.test.mjs
node oracle/sieve-status.mjs --convention PlayfulSieve --variant base,black5,prism5 \
  --players 2 --turns 150 --seed 10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25 \
  "${targets[@]}"
node oracle/table-contract.mjs "${targets[@]}"
```

The [original-suite instructions](../upstream-suite/README.md) generate the actor, direct, observer and initialized fixtures. The 48-game Playful command runs in the Sieve CI job and records its separate successful-observation and matched-error counts in `playful-results.ndjson`.
