# Independent replay of seed 314159 at 633e258

**All 214 accepted states matched.** A clean, detached build of Rust `633e25802dadb9a7638894a7be00cdb329cb0652` and its WASM build selected the same action, held-card possible/inferred masks and public chop-move orders as the original Will-Bot `7fe96649b09476ed6f5b8f5bd53004ced3b3b396`. For H-Group, both builds also matched all 136 decision reasons and all 136 ordered, deduplicated action lists used by Finesse for move review.

| Seed 314159 | Accepted states | JS/native and JS/WASM, complete | H-Group reasons | Ordered H-Group candidate lists, each target |
| --- | ---: | ---: | ---: | ---: |
| H-Group Base, 2 players, level 4 | 63 | 63 | 63 | 63 |
| H-Group Pink6, 3 players, level 11 | 73 | 73 | 73 | 73 |
| Referential Sieve Base, 2 players | 29 | 29 | — | — |
| Referential Sieve Black5, 3 players | 44 | 44 | — | — |
| Playful Sieve Base, 2 players | 5 | 5 | — | — |

The audit replayed all five transcripts against the original JS classes from `git archive`, independently of the bundled reference adapter. Original JS produced the recorded actions, beliefs and chop orders on all 214. For H-Group the runner assembled the Finesse candidates by calling the original `take_action`, `find_all_clues`, `me.thinksPlayables` and chop methods. Each accepted position was also run through the reference adapter and the two compiled targets. Native and WASM agreed on everything compared between those builds, including all 214 reason codes. Upstream Sieve does not emit a corresponding reason. Two seeds stopped when the original JS threw, at Black5 Referential turn 44 and Playful turn 5. The runner reproduced both exceptions. The table counts only the accepted turns preceding them.

The prior audit of Rust `26fd2fe7ec4d07e64e69d62f10b87564d553df66` recorded 211/214 actions and 122/136 candidate lists. The fourteen previously differing lists, the three Pink decisions, two Pink masks and two Pink reasons now agree. Endgame decision paths used a zero time budget for this trajectory. A separate exact-solver test recovered all three original decisions and winning fractions (1/6, 4/5 and 1/1).

Both targets rejected all 214 observations with an exposed own-card draw. Sampling two compatible hidden completions per turn changed the hidden hand on 213 positions and the future deck on 207. Decision outputs were invariant on all 214. These checks cover only these traces.

## Reproduction

Use the seed-generation commands and per-file SHA-256 digests in [the seed-generation report](26fd2fe-independent-functional-parity.md#reproduction), compiling the detached Rust checkout at `633e25802dadb9a7638894a7be00cdb329cb0652` instead. Set `review="$PWD/oracle/upstream-suite/raw-seed-review.mjs"` in that checkout. Run `oracle/compare.mjs --combined` for each transcript, `raw-seed-review.mjs --exact` with the original archive and five transcript/two exception files, then `scripts/check-seat-privacy.mjs` with the five transcripts. The engine deadline for trajectory generation and the original worker-clock override for raw replay must match the commands in that report. The two truncated generators exit 1 as described there. The comparisons and privacy checks all exit 0 on this revision.

The native release binary SHA-256 was `e08fc423e487d59727b9cfe021c376cddc243bc6a860bed1aeedffdc9d880ff4` (macOS arm64). The release WASM SHA-256 was `7fd239c6ebefcad9ed5ae46ecceea3394b47859bad948fb391cd84753ae8db67`. The build manifest recorded `dirty: false`. Gunpowder and Rainbow+Gunpowder are Finesse-specific descending-suit variants outside these upstream trajectories.
