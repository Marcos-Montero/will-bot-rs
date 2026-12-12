# Observer privacy and H5 Blue Four on 9f27470

The independent run used native and WASM release builds from clean commit `9f27470b73d740933e16a8d521448b2ecca8027d`. Fourteen JS-led H-Group deals used seed 93811 and levels 1 through 14. Eleven reached the last round. Three ended earlier. The 41 last-round turns produced 184 distinct turn-and-seat observations. On both targets, all 184 free simulations and all 184 simulations forced to play the original first action returned the final JS score. All 184 requests with a visible own draw returned an error, even with a compatible full deck supplied. Each target processed 552 requests.

Another run exercised every turn in Prism6 (six players, H10, seed 93811), White6 (two players, H6, seed 93811), and Referential Sieve (four players, base game, seed 4208). Of 139 observations, 138 produced different sampled own hands and 132 produced different sampled futures between two seeds. Supplying either sampled deck to `analyze` preserved every result. Both targets rejected all 139 observations containing the observer's own draw. These tests cover the observation boundary and action selection. They do not measure transport or database access controls.

The H5 incident was replayed in all five suit permutations that exchange blue with one suit, including blue itself. All five produced the same physical move, playing order 34. The original, the Finesse reference and both compiled targets agreed on the action, literal and inferred beliefs, common chop-moved orders, and the ordering of review candidates. The compiled targets and Finesse also agreed on the action reason, `priority-play`.

## Reproduction

Run from the repository root with Node 26, both release artifacts, and the pinned original Will-Bot checkout at `$WILL_UPSTREAM`. The current harness can exercise artifacts from an earlier commit by changing `native` and `wasm`.

```bash
native=target/release/will-bot
wasm=dist/will_bot_rs_bg.wasm
audit=$(mktemp -d)
while read -r variant players level; do
  node oracle/upstream-profiles.mjs --variant "$variant" --players "$players" \
    --levels "$level" --seed 93811 --turns 150 --budget 0 \
    > "$audit/full-$variant.ndjson" || exit 1
  node scripts/check-seat-privacy.mjs --final-round --native "$native" --wasm "$wasm" \
    --input "$audit/full-$variant.ndjson" || exit 1
done <<'PROFILES'
base 2 1
base6 3 2
black5 4 3
black6 5 4
white5 6 5
white6 2 6
rainbow5 3 7
rainbow 4 8
prism5 5 9
prism6 6 10
pink5 2 11
brown6 5 12
pink6 3 13
brown5 4 14
PROFILES
node oracle/upstream-profiles.mjs --convention RefSieve --variant base \
  --players 4 --seed 4208 --turns 150 --budget 0 > "$audit/ref.ndjson"
node scripts/check-seat-privacy.mjs --native "$native" --wasm "$wasm" \
  --input "$audit/full-prism6.ndjson" --input "$audit/full-white6.ndjson" --input "$audit/ref.ndjson"
node oracle/compare.mjs --filter blue-four-suits --native "$native" --wasm "$wasm" \
  --budget 0 --dump > "$audit/blue-four.ndjson"
node --import ./oracle/upstream-suite/expired-worker-clock.mjs oracle/upstream-suite/raw-seed-review.mjs \
  --upstream "$WILL_UPSTREAM" --input "$audit/blue-four.ndjson" --native "$native" --wasm "$wasm"
```
