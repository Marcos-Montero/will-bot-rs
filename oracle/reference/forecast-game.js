// Will-Bot browser adaptation, finesse.cards. GPL-3.0.
import { replayWillGame } from "./runtime.js"
import { colourableSuits } from "./src/variants.js"
import { legalRankClue } from "./finesse-variants.js"
import { globals, performToAction } from "./src/tools/util.js"
import { ACTION } from "./src/constants.js"

// Each observer gets its own event. The convention engine annotates these
// objects during interpretation, and the annotations can differ by seat.
function viewEvent(event, seat, deck) {
  if (event.type === "draw") {
    const identity = event.playerIndex === seat ? { rank: -1, suitIndex: -1 } : deck[event.order]
    return { ...event, ...identity }
  }
  if (event.type === "clue") return { ...event, clue: { ...event.clue }, list: [...event.list] }
  return { ...event }
}

export function restoreWillSeats(observation, deck) {
  return Array.from({ length: observation.playerCount ?? observation.playerNames.length }, (_, seat) => {
    const events = observation.events.map(event => viewEvent(event, seat, deck))
    const game = replayWillGame(observation, events, seat)
    // Each forecast covers many turns on one background CPU. On timeout
    // H-Group resumes its normal endgame move selection at the same level.
    game.state.options.endgameBudgetMs = 100
    return game
  })
}

function publicAction(state, move, deck) {
  const seat = state.currentPlayerIndex
  if (move.type === ACTION.PLAY || move.type === ACTION.DISCARD) {
    if (!state.hands[seat].includes(move.target) || (move.type === ACTION.DISCARD && state.clue_tokens === 8)) {
      throw new Error("Invalid simulated card action")
    }
  } else if (move.type === ACTION.COLOUR || move.type === ACTION.RANK) {
    if (!state.hands[move.target] || move.target === seat || state.clue_tokens === 0) {
      throw new Error("Invalid simulated clue target")
    }
    const legal = move.type === ACTION.COLOUR
      ? Number.isInteger(move.value) && move.value >= 0 && move.value < colourableSuits(state.variant).length
      : legalRankClue(state.variant, move.value)
    if (!legal) {
      throw new Error("Invalid simulated clue value")
    }
  } else {
    throw new Error("Unsupported simulated action")
  }
  const action = performToAction(state, move, seat, deck)
  if (action.type === "clue") {
    if (action.list.length === 0) throw new Error("Empty simulated clue")
    // The Finesse adapter reports public touched orders oldest first.
    action.list.sort((a, b) => a - b)
  }
  return action
}

/** Continue one sampled deal using each seat's own evolving H-Group beliefs.
 * The omniscient deck resolves public actions and draws only. No engine
 * receives a future card or the identity of its own unrevealed draws. */
export async function playWillForecast(observation, deck) {
  let games = restoreWillSeats(observation, deck)
  for (;;) {
    const state = games[0].state
    // Finesse scores played cards even on a strikeout. When the stacks have
    // reached their maximum possible total, all continuations score the same.
    if (state.strikes >= 3 || state.endgameTurns === 0 || state.score === state.maxScore) return state.score

    const actor = state.currentPlayerIndex
    globals.cache.clear()
    const move = await games[actor].take_action()
    const action = publicAction(state, move, deck)
    const drawOrder = state.cardOrder + 1
    const nextSeat = state.nextPlayerIndex(actor)
    games = games.map((game, seat) => {
      globals.cache.clear()
      let next = game.handle_action(viewEvent(action, seat, deck))
      if (next.state.strikes >= 3 || next.state.endgameTurns === 0 || next.state.score === next.state.maxScore) return next
      if (action.type !== "clue" && drawOrder < deck.length) {
        const draw = { type: "draw", playerIndex: actor, order: drawOrder }
        next = next.handle_action(viewEvent(draw, seat, deck))
      }
      return next.handle_action({ type: "turn", num: state.turn_count, currentPlayerIndex: nextSeat })
    })
  }
}
