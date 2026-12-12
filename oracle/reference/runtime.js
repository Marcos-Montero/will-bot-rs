// Will-Bot browser adaptation, finesse.cards. GPL-3.0.
import HGroup from "./src/conventions/h-group.js"
import RefSieve from "./src/conventions/ref-sieve.js"
import PlayfulSieve from "./src/conventions/playful-sieve.js"
import { HAND_SIZE } from "./src/constants.js"
import { State } from "./src/basics/State.js"
import { globalModify } from "./src/tools/util.js"
import logger from "./src/tools/logger.js"
import { resolveVariant } from "./finesse-variants.js"

export function createWillGame(observation, seat = observation.seat) {
  const { playerCount, handSize, level = 1 } = observation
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
