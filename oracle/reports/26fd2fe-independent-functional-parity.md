# Independent functional comparison at 26fd2fe

On fresh seed `314159`, the original Will-Bot Node engine and each Rust target chose the same action on **211 of 214** comparable pre-turns. They agreed on the observer's literal and inferred identity masks on **212 of 214** and on chop-moved orders on **214 of 214**. The two compiled targets agreed on every field on all 214. Three decisions and 14 H-Group review candidate lists differ from the original with the search deadline already expired. This revision therefore falls short of 1:1 functional parity.

## Revisions and observable behavior

| Component | Revision or artifact |
| --- | --- |
| Will-Bot JS 1.12.0, original Node classes and worker | `7fe96649b09476ed6f5b8f5bd53004ced3b3b396` |
| Rust, clean native and browser builds | `26fd2fe7ec4d07e64e69d62f10b87564d553df66` |
| Native release binary SHA-256, macOS arm64 | `684f9d754c97ac5a7df3027f41932c16cb220aac44a84c08feec1819b8bbd99a` |
| Rust WASM SHA-256 | `b540b8873f2fa54f1557f32b635a8fb22722b4e81ff510fdf9c9a788d53657cf` |
| Finesse application and its production review worker | `847be0d46f3f3e502b57f267bb02e369d8487b64` |
| WASM pinned by **that Finesse application** | `5e4dc19958ff8e651afd961e192feb8c9f7f5a5b` |
| Hanabi Live physical variant registry | `d3151f30e4a844aa3fb7d04f852de729bc337ad0` |

The Finesse-adapted JS oracle selected each physical action to advance the table. An independent replay then instantiated the three classes from an archive of original Will-Bot, ran `handle_action` on the same seat-redacted histories and called its own `take_action`. The original returned the same **214 actions, 214 belief snapshots and 214 chop lists** as the adapter. H-Group reason strings come from the Finesse callback. Neither original Sieve policy returns that callback. The Node worker's virtual clock advanced one minute per read to exercise the expired 30-second search deadline. The original source alteration only removes its two import-time catalog requests. The runner supplies each profile's descriptor directly.

| JS-led profile, seed 314159 | Outcome | Action | H-Group reason | Beliefs | Chop moved | All compared fields |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| H-Group Base, 2 players, 5 cards, level 4 | Final round, score 23 | 63/63 | 63/63 | 63/63 | 63/63 | 63/63 |
| H-Group Pink (6 suits), 3 players, 5 cards, level 11 | Final round, score 25 | 70/73 | 71/73 | 71/73 | 73/73 | 70/73 |
| Referential Sieve Base, 2 players, 5 cards | Third strike, score 2 | 29/29 | — | 29/29 | 29/29 | 29/29 |
| Referential Sieve Black (5 suits), 3 players, 5 cards | Original JS exception on turn 44 | 44/44 | — | 44/44 | 44/44 | 44/44 |
| Playful Sieve Base, 2 players, 5 cards | Original JS exception on turn 5 | 5/5 | — | 5/5 | 5/5 | 5/5 |

On Black turn 44 the original endgame worker throws `8 == 3`, reported by the adapter as `Invalid reference arrangement: 8 cards for 3 draws`. Rust returns discard order 36. On Playful turn 5 original and adapted JS both throw `Cannot assign to read only property 'suitIndex' of object '#<Card>'`. Rust returns discard order 9. These two observations have no JS decision and are excluded from the denominators above.

### Three Pink decisions

| Turn | Original JS | Native and WASM | Private belief difference |
| ---: | --- | --- | --- |
| 37 | Discard 28, `generation-discard` | Discard 33, `generation-discard` | All masks agree |
| 69 | Discard 53, `chop` | Play 1, `priority-play` | Order 54, JS Pink 3, Rust Pink 4 |
| 72 | Play 59, `last-turn-risk` | Play 1, `last-turn-play` | Same order 54 discrepancy |

At turns 69 and 72 the literal mask for order 54 is `939524096` in both engines. The inferred mask is `134217728` in JS and `268435456` in Rust. Each position comes from the JS trajectory, so comparison of later turns is independent of the earlier Rust move choice.

### Alternatives shown in a paired review

Finesse builds its list from `take_action`, `find_all_clues`, the observer's `thinksPlayables` and common chop. It removes duplicate actions while preserving order. The original methods and Rust's `candidates` returned identical **ordered** lists on 61/63 Base and 61/73 Pink turns. All 14 disagreements change membership. Native and WASM agreed on all 136 lists. The first recommended action agrees on 11 of the 14 discrepant lists.

On Base turns 38 and 44, Rust adds green to seat 1. I also ran the actual `candidatesFor` function from the pinned Finesse `vendor/will-bot/review.js` for those two inputs by exporting that function in a test bundle. It returned the same four and three alternatives as the original. The Finesse app accepts Base. Pink is an expanded engine profile. Its differing lists are at turns 33, 35, 37, 44, 45, 47, 52, 53, 62, 63, 69 and 72. The test runner prints each complete list and physical order.

## Engine and application inventory

| Surface | Original behavior and Rust boundary | Verification in this review |
| --- | --- | --- |
| Replay and conventions | Upstream's `HGroup`, `RefSieve` and `PlayfulSieve` implement `interpret_clue`, `interpret_play`, `interpret_discard`, `update_turn` and `take_action` through `Game.handle_action`. Rust `decide_json`, exposed to WASM as `decideJson`, replays draws, clues, plays, discards (including failed plays) and turns, then dispatches to `engine` or `sieve`. Original `gameOver`, and internal rewind actions `identify`, `ignore`, `finesse`, are JS lifecycle/interpretation events. The Rust production observation accepts the five public event types and represents rewinds inside the interpreter. | Three conventions, actor-local histories through replacement draws and final rounds. The terminal table and private JS object model are outside the Finesse decision request. |
| H-Group levels | Original settings allow 1–14 and map 12 to 11. Thresholds include fixes/sarcastic discards at 3, chop moves at 4, intermediate finesses at 5, tempo at 6, last resorts at 7, endgame at 8, stalls at 9, special discards at 10, bluffs at 11, intermediate bluffs at 13 and trash moves at 14. Rust applies the level-12 alias. The Finesse picker offers 1–11, 13 and 14. | Independent fresh games at 4 and 11. Other levels have separate upstream fixtures and prior reports. The original `test/conventionless` suite is a set of common-mechanics tests, not a fourth selectable convention. |
| Seats, hands, variants and table options | Production Rust accepts 2–6 seats for H-Group and RefSieve, 2 for Playful. Default hand sizes are 5, 5, 4, 4, 3. Either hand-size flag shifts the default by one, `oneLessCard` wins when both are set, and explicit `handSize` takes precedence. The wire supports `playerCount`/`playerNames`, `seat`/`ourPlayerIndex`, `variant`/`options.variantName`, `startingSeat` and public puzzle openings. Variant names, IDs and descriptors carry their suit order and special-rank rules. Original `speedrun` alters note output and command scheduling. The downstream app chooses Base/Rainbow and 2–5 seats, rotates the starting player to bot seat zero and maps stable orders back to local cards. | `table-contract` verified 163 unique views and decisions twice (326 requests), including table flags `emptyClues`, `deckPlays`, `speedrun`, `allOrNothing` and `detrimentalCharacters`. This checks how those flags reach the engine, not operation of an online referee. The full physical catalog test passed for 2,428 descriptors using the pinned JSON. |
| Decision and inspection | The real Finesse turn worker sends a raw observation, receives physical action and optional reason and validates the translated move. Rust also provides `decide`, `analyze`, `inspect`, `inspect-conventions` and diagnostics for clues, waiting state and safety. Feature `upstream-fixtures` admits test-only private mutations. | The matrix compares `analyze.action`, H-Group `reason`, every held order's actor-local literal/inferred mask, and commonly chop-moved orders. It does not compare every intermediate `Thought` flag on each fresh turn. |
| Reviews, sampling and forecasts | The Finesse Rust forecast worker uses `candidates`, `sample` and `simulate`. It appends an unlisted human action, reuses the same sampled deck for alternatives, and accumulates scores and sample counts across resume. The sampled deck belongs to the referee. Rust rebuilds each actor with `Observation::for_seat`; `simulate` supports a forced first action. | Two established unforced forecast deals had equal actions, reasons and final scores for all 139 turns: 16 on seed 122506 and 22 on seed 122507. Three forced/unforced rollout fixtures matched across native/WASM. Finesse's eight Will test files passed 20/20 against its own pinned release, including forced alternative, resume, sampling and projection tests. |
| Exact solver | H-Group and Referential Sieve have original endgame callbacks and Rust `solve-endgame`. Playful has no upstream solver. Live decision and forecast budgets are 30 s and 100 ms respectively. The Rust API also exposes deterministic expiry, winning weights as numerator/denominator and `monteCarlo`. | Three H-Group fixtures gave the exact original action and winning fraction on both builds (1/6, 4/5 and 1/1). The table contract compared 72 sampled final deals and 60 reference-defined policy forecast scores across six configurations. The fresh seed uses 0 ms. Timing-dependent live decisions and the solver over all legal states remain unmeasured here. |

### Seat privacy and browser transport

On every one of the 214 fresh turns, two compatible samples agreed with visible past draws. The sampled hidden hand differed on 213 turns and the undealt suffix differed on 207. Both targets returned the same action, reason, beliefs and chop orders with either extra deck attached to the decision request. Both rejected **214/214** observations with a physical face injected into the observer's own draw. All seats in each deal were tested. These checks cover hidden information at the JSON boundary; the Rust rollout unit test also checks masking for each simulated actor at each turn.

A real Chrome 159 module worker returned the same actions and explanations as native for four profiles spanning all three conventions and up to six seats. The compiled Rust fixture suite passed 62 tests with the private-fixtures feature, plus the separately enabled full catalog test. Node was v26.5.1, Rust 1.96.1 and wasm-bindgen 0.2.130.

## Reproduction

Use a clean detached Rust checkout at the SHA above for compilation. Keep the checkout containing this report as `report_checkout` and the detached build in a separate directory. The accompanying runner uses the variant descriptors from the report checkout and resolves the original classes from the exact upstream archive. Run the following in Bash from the detached build checkout.

```bash
review="$report_checkout/oracle/upstream-suite/raw-seed-review.mjs"
cargo build --locked --release && ./scripts/build-wasm.sh
native="$PWD/target/release/will-bot"
wasm="$PWD/dist/will_bot_rs_bg.wasm"
audit=$(mktemp -d)
profiles=(base:HGroup:base:2:4 pink:HGroup:pink6:3:11 refbase:RefSieve:base:2:1 ref:RefSieve:black5:3:1 playful:PlayfulSieve:base:2:1)
inputs=()
for profile in "${profiles[@]}"; do
  IFS=: read -r name convention variant players level <<<"$profile"
  node oracle/upstream-profiles.mjs --convention "$convention" --variant "$variant" \
    --players "$players" --levels "$level" --seed 314159 --turns 150 --budget 0 \
    --errors "$audit/$name.errors" > "$audit/$name.ndjson"
  inputs+=(--input "$audit/$name.ndjson")
  node oracle/compare.mjs --combined --input "$audit/$name.ndjson" --native "$native" --wasm "$wasm"
done
node --import 'data:text/javascript,import {isMainThread} from "node:worker_threads";if(!isMainThread){let t=0;Date.now=()=>t+=60000}' \
  "$review" --exact --upstream "$upstream" --native "$native" --wasm "$wasm" "${inputs[@]}" \
  --input "$audit/ref.errors" --input "$audit/playful.errors"
node scripts/check-seat-privacy.mjs --native "$native" --wasm "$wasm" "${inputs[@]}"
node oracle/table-contract.mjs --native "$native" --wasm "$wasm"
node oracle/forecast-parity.mjs 2 0 --strict --wasm "$wasm"
node scripts/check-rollouts.mjs --native "$native" --wasm "$wasm"
node scripts/browser-smoke.mjs
cargo test --locked --all-targets --features upstream-fixtures
git -C "$hanabi_live" show d3151f30e4a844aa3fb7d04f852de729bc337ad0:packages/game/src/json/variants.json > "$audit/catalog.json"
WILL_VARIANT_CATALOG="$audit/catalog.json" cargo test --locked --test variant-model complete_upstream_catalog -- --ignored
```

`upstream` and `hanabi_live` are Git checkouts of Will-Bot and Hanabi Live containing the commits listed above. For Finesse, run `npm ci` and `npx vitest run lib/game/will` in its pinned checkout. Both truncated profile generators exit 1 and write their JS exceptions. The Pink turn comparison and the direct candidate comparison also exit 1 on this audited revision. Each command can be run independently.

| Generated JS rows | SHA-256 |
| --- | --- |
| Base H4 | `3e8f1648d5d06dabccee3557c545801efe876750e493fa97bbd80faa12ffdfb8` |
| Pink H11 | `dd73db273435ae677773f205bbdb6d1c69b1e2e58eff538e6b459be9c9760771` |
| Referential Sieve Base | `728ec353df1b8e1ba935132271413554f5d239fde9579bd7d98280c51fa5328f` |
| Referential Sieve Black | `a094616849c1800ab334bf393485ee6cb62271166f0ca32776afade44cd7efcb` |
| Playful Sieve Base | `e0e4bf2607408aca776da047341700900cf1c21d68a47037c5538c40bc567a99` |
