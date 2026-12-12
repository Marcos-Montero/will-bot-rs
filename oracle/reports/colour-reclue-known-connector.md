# A repeated colour clue with a known connecting copy

In synthetic Base game 10005 with five players at H1, the acting seat is 2 on
turn 53. Will-Bot 1.12.0 gives white to seat 3 as an endgame stall. The
released Rust 0.2.0 gave white to seat 1 for the same reason. Seat numbers and
card orders below use the engine's zero-based indexing.

White to seat 1 singles out order 35, already known to be a white 3. The giver
can account for the white 2 at order 33 and a different white 3 at order 32.
The JavaScript colour-clue search follows both known cards and looks for white
4. The focus cannot be white 4, so the hypothetical clue resets its inference
and the clue finder rejects that stall. The revised Rust search now follows
the known duplicate in this position. It preserves the reference's exception
for a newly clued connector whose identities could overlap with the focus.

The regression fixture checks the reset flag and the exact chosen action and
reason. The corrected native binary and WASM both select white to seat 3 with
endgame budgets of 0 and 30,000 milliseconds. Comparing the native candidate
with the preceding build on 8,203 recorded turns yielded identical actions,
reasons, beliefs and chop moves throughout that corpus. The published release
benchmark retains its original scores and timings.

```sh
cargo test --locked --offline --test hgroup-puzzles a_colour_reclue_cannot_promise_a_rank_a_known_copy_already_supplies
```
