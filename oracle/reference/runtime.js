// Will-Bot browser adaptation, finesse.cards. GPL-3.0.
import HGroup from "./src/conventions/h-group.js"
import RefSieve from "./src/conventions/ref-sieve.js"
import PlayfulSieve from "./src/conventions/playful-sieve.js"
import { HAND_SIZE } from "./src/constants.js"
import { State } from "./src/basics/State.js"
import { globalModify } from "./src/tools/util.js"
import logger from "./src/tools/logger.js"
import { resolveVariant } from "./finesse-variants.js"

import { team_elim } from "./src/basics/helper.js"
import { CARD_STATUS } from "./src/basics/Card.js"
import { produce } from "./src/StateProxy.js"
import { find_possibilities } from "./src/variants.js"

export function createWillGame(observation, seat = observation.seat ?? observation.ourPlayerIndex) {
  const { handSize, level = 1 } = observation
  const playerCount = observation.playerCount ?? observation.playerNames?.length
  const variant = resolveVariant(observation.variant ?? observation.options?.variantName)
  const convention = observation.convention ?? "HGroup"
  const engines = { HGroup, RefSieve, PlayfulSieve }
  if (!Object.hasOwn(engines, convention)) throw Error("Unknown reference convention: " + convention)
  const Engine = engines[convention]
  const playerNames = Array.from({ length: playerCount }, (_, index) => `Seat ${index + 1}`)
  globalModify({ variant, playerNames, cache: new Map() })
  logger.setLevel(logger.LEVELS.ERROR)
  const options = { ...observation.options }
  if (handSize !== undefined) {
    options.oneLessCard = handSize < HAND_SIZE[playerCount]
    options.oneExtraCard = handSize > HAND_SIZE[playerCount]
  }
  const state = new State(playerNames, seat, variant, options)
  state.currentPlayerIndex = observation.startingSeat ?? 0
  const game = new Engine(state, false, undefined, level === 12 ? 11 : level)
  game.catchup = true
  return game
}


// Callers provide per-observer copies of events because the interpreters annotate them.
export function replayWillGame(observation, events, seat, initialize) {
  let game = createWillGame(observation, seat);
  for (const event of events) {
    game = game.handle_action(event);
    if ((observation.opening || initialize) && event.type === "draw" && event.order + 1 === game.state.numPlayers * game.state.handSize)
      installOpening(game, observation.opening ?? {
        stacks:game.state.play_stacks, discards:game.state.discard_stacks,
        strikes:game.state.strikes, clueTokens:game.state.clue_tokens,
      }, initialize);
  }
  return game;
}

// The upstream test helper sets these public fields after dealing, then runs
// team elimination and takes a rewind base. Hidden identities stay redacted.
function installOpening(game, board, initialize) {
  const { state, common } = game;
  state.play_stacks = [...board.stacks];
  for (const view of game.allPlayers) view.hypo_stacks = [...board.stacks];
  state.discard_stacks = board.discards.map(suit => [...suit]);
  for (const [suitIndex, suit] of board.discards.entries()) {
    for (const [index, count] of suit.entries()) {
      if (count === state.cardCount({suitIndex, rank:index+1}))
        state.max_ranks[suitIndex] = Math.min(state.max_ranks[suitIndex], index);
    }
  }
  state.cardsLeft -= state.score + board.discards.flat().reduce((a,b) => a+b, 0);
  state.clue_tokens = board.clueTokens;
  state.strikes = board.strikes;
  if (board.earlyGame !== undefined) state.early_game = board.earlyGame;
  for (const {order, clues} of board.preClues ?? []) {
    const record = draft => {
      draft.clued = true;
      for (const clue of clues) draft.clues.push({...clue, turn:-1});
    };
    state.deck[order] = produce(state.deck[order], record);
    const possible = clues.reduce((ids, clue) => ids.intersect(find_possibilities(clue, state.variant)), state.all_ids);
    common.updateThoughts(order, draft => {
      draft.inferred = possible;
      draft.possible = possible;
      draft.status = CARD_STATUS.CLUED;
      record(draft);
    });
  }
  for (const order of board.chopMoved ?? [])
    common.updateThoughts(order, draft => draft.updateStatus(CARD_STATUS.CM));
  if (initialize) initialize(game);
  let updated = common.card_elim(state);
  if (game.good_touch) updated = updated.good_touch_elim(state);
  Object.assign(common, updated.refresh_links(state));
  team_elim(game);
  game.base = { state:state.minimalCopy(), players:game.players.map(p => p.clone()), common:common.clone() };
}
