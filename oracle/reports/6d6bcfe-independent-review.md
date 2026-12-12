# Two complete seeded games at 6d6bcfe

The JavaScript, native and WASM engines chose the same action on all 134 turns. They agreed on every acting player's literal and inferred card masks and every chop-moved order. With the normal search budget, one explanation depended on whether the endgame solver finished before its deadline.

The test used a clean public checkout of `6d6bcfe9424f6d839eb428bd91f898aed73bb64f` on an Apple M3 Pro, macOS 26.5.2 arm64, Node 26.5.1. The JS oracle chose all moves to terminal state. The runner compared each engine on the same seat's observation immediately before each move. Both games are synthetic and were selected for independent review before the follow-up fixes. These counts describe the two games, including the cases used to verify those fixes.

| Deal and budget | Pair | Actions | Explanations | Belief masks | Chop moves | All fields |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Base 3 players, 4 cards, H5, seed 32702, normal or expired | Each of the three pairs | 60/60 | 60/60 | 60/60 | 60/60 | 60/60 |
| Rainbow 4 players, 4 cards, H11, seed 32903, expired | Each of the three pairs | 74/74 | 74/74 | 74/74 | 74/74 | 74/74 |
| Same Rainbow deal, normal | JS/native and JS/WASM | 74/74 | 73/74 | 74/74 | 74/74 | 73/74 |
| Same Rainbow deal, normal | Native/WASM | 74/74 | 74/74 | 74/74 | 74/74 | 74/74 |

The earlier H5 review found 51/60 matching actions and 44/60 matching belief snapshots. Replaying the corrected physical and symmetric clue interpretations also resolves the later action differences in that deal. On H11 turn 3, the private identity demonstrated for a blue 2 now rules out an extra rainbow 2 inference on order 8. On turn 43, removing saved identities from an earlier self-finesse interpretation restores the expected inference on order 36. [Earlier H5 review](d5183e5-independent-review.md)

## Endgame timing on Rainbow turn 64

All three engines played order 23. With budgets of 0 ms and 1,000 ms, all returned `priority-play`. With 30,000 ms, JS reached the deadline and returned `priority-play`, while native and WASM finished searching and returned `endgame-search`. The table gives one wall-clock measurement per call, rounded to milliseconds. The JS reference includes belief extraction, the native call includes process launch, and the WASM instance was already loaded. These measurements establish which branch ran on this host.

| Budget | JS | Native | WASM |
| --- | ---: | ---: | ---: |
| 0 ms | 1,465 ms | 22 ms | 86 ms |
| 1,000 ms | 2,090 ms | 1,032 ms | 1,026 ms |
| 30,000 ms | 31,067 ms | 2,318 ms | 3,022 ms |

## Reproduce

```sh
git clone https://github.com/Marcos-Montero/will-bot-rs.git
cd will-bot-rs
git checkout --detach 6d6bcfe9424f6d839eb428bd91f898aed73bb64f
cargo build --locked --release
./scripts/build-wasm.sh
node scripts/browser-smoke.mjs

for game in base-3p-4c-h5 rainbow-4p-4c-h11; do
  node oracle/compare.mjs --matrix --seed 32602 --turns 150 \
    --filter "${game}-" --dump > "/tmp/${game}.ndjson"
  node oracle/compare.mjs --input "/tmp/${game}.ndjson" --combined --budget 0 \
    --native target/release/will-bot --wasm dist/will_bot_rs_bg.wasm
  node oracle/compare.mjs --input "/tmp/${game}.ndjson" --combined \
    --native target/release/will-bot --wasm dist/will_bot_rs_bg.wasm
done

sed -n '65p' /tmp/rainbow-4p-4c-h11.ndjson > /tmp/turn64.ndjson
for ms in 0 1000 30000; do
  node oracle/compare.mjs --input /tmp/turn64.ndjson --combined --budget "$ms" \
    --native target/release/will-bot --wasm dist/will_bot_rs_bg.wasm
done
```

The comparison exits nonzero when any observed field differs. On this host the normal Rainbow comparison printed the two JS explanation differences above. The browser check loaded the release WASM inside a module worker in HeadlessChrome 159 and returned the same colour clue to seat 1 and `alternative-save` explanation as native.

| Local artifact | SHA-256 |
| --- | --- |
| Native release binary | `ce93322e28fc35ef1be905b75dac876762f8c6ab9f38f2299f4d389947ce329a` |
| Browser WASM | `984ae18635d6842c1f5cbae43390d67607a507f2e017db6f4590fe04406791de` |
| H5 oracle trajectory | `7599bcc7bd9a088aea8f835641c2c73fb94fc09c8863d890eaeb211581d1ef64` |
| H11 oracle trajectory | `4465df32381907793a310178792217530a523958e5377db6e1ee199df0fbbd9a` |
