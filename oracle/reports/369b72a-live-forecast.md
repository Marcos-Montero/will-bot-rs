# A live deadline changes the forecast for seed 122507

On the second compatible deal from the Base H1 opening benchmark, the
JavaScript forecast scored **22** and both Rust targets scored **23** with a
100 ms search budget per turn. The first different action was at turn index
61. JavaScript exhausted the deadline and discarded order 31. Rust completed
the search and gave a yellow clue to seat 0. With search disabled, all four
implementations discarded order 31. With 30 seconds available, all four gave
the yellow clue and returned the same underlying solver action and win rate.

The comparison uses the original Will-Bot Node worker at `7fe96649`, the
Finesse JavaScript adaptation and the native and WASM builds at `369b72a`.
The original Node decision API returns an action. Reason labels below come
from the Finesse adaptation and the Rust decision API. [Recorded trials](369b72a-live-forecast.json).

| JS trajectory, actor seat 1 | Search disabled, all targets | 100 ms, original and Finesse JS | 100 ms, native and WASM | 30 s, all targets |
| --- | --- | --- | --- | --- |
| Turn 59, score 20/23, two cards left, seven clues | Yellow to seat 0, `efficient-clue` | Same action and reason, solver timed out | Yellow to seat 0, `endgame-clue` | Yellow to seat 0, `endgame-clue` |
| Turn 61, score 21/23, one card left, six clues | Discard order 31, `chop` | Same action and reason, solver timed out | Yellow to seat 0, `endgame-clue` | Yellow to seat 0, `endgame-clue` |

### The solver's choice

At turn 59 the four completed searches returned a rank-four clue to seat 0.
At turn 61 they returned the unspecified clue action `{type:3,target:-1,value:-1}`.
H-Group uses its preferred legal clue when the solver asks it to give a clue.
That produces yellow to seat 0 at both turns. The original and adapted
JavaScript solvers each logged 15 representative arrangements at each turn.
Every representative voted for the same action with win rate **1/1**. The
full enumeration also selected the same action and win rate on all four
targets. Upstream returns the first certain win it finds, so the trace
establishes which action it selected without establishing a unique winning move.

On separate calls at the 30-second budget, the representative search took
857 and 344 ms in the original JavaScript for turns 59 and 61. The native
calls took 20 and 11 ms. WASM took 24 and 11 ms. The raw report includes the
other budgets and the full-enumeration timings. The Finesse JS exhaustive
search finished turn 59 in 28,777 ms in the recorded run and expired at
30,007 ms in a subsequent cold run. The optional exhaustive replay allows
120 seconds. Live deadlines depend on device and host load.

### Reproduce

The single fixture is the acting seat's redacted history at turn 61 on the
synthetic deal. The turn-59 input is its prefix at the corresponding turn
event. Every draw by seat 1 has suit and rank `-1` until a later public play
or discard reveals its face. [Seat-1 fixture](../fixtures/forecast-122507-t61.json).

From the Rust checkout, with a matching CLI and WASM build and an upstream
clone in `$upstream`, run:

```sh
node oracle/live-forecast-audit.mjs --upstream "$upstream" \
  --native target/release/will-bot --wasm dist/will_bot_rs_bg.wasm --exhaustive
```

The runner extracts the exact upstream archive and supplies the variant
descriptor directly. The original solver hard-codes a 30-second deadline.
A Node preloader scales its clock for the shorter trials and the optional
120-second enumeration. The 30-second
comparison uses its ordinary clock and unchanged search code. Each original
decision launches its own worker. Omitting `--exhaustive` runs the production
representative search alone. To regenerate the original 100 ms trajectory
and both full-game scores, run `node oracle/forecast-parity.mjs 2 100 --wasm dist/will_bot_rs_bg.wasm`.
