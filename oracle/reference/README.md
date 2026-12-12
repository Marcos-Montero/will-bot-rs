This directory contains the GPL-3.0 JavaScript test oracle. The H-Group engine is Will-Bot JS 1.12.0, with the Finesse browser adaptations from commit a3f3155bf8139583b19dd4c18a1a815d42f5696d. The decision oracle uses the engine under src/, runtime.js and finesse-variants.js. The benchmark uses forecast-game.js to continue sampled deals. The Rust engine does not load this directory. The original source notices and GNU General Public License are retained.

[Will-Bot upstream at 7fe9664](https://github.com/will-hanabi-bot/hanabi-bot/tree/7fe96649b09476ed6f5b8f5bd53004ced3b3b396)

The Playful Sieve and Referential Sieve test oracles come from the same
upstream revision. Referential Sieve invokes upstream's endgame solver
directly in the test process and supplies its own clue and discard callbacks.
The test harness selects the convention from the observation, defaults to
H-Group for existing fixtures and uses upstream physical clue and card-count
functions for its fixtures.
