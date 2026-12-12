// Will-Bot browser adaptation, finesse.cards. GPL-3.0.
import HGroup from "./src/conventions/h-group.js"
import { State } from "./src/basics/State.js"
import { globalModify } from "./src/tools/util.js"
import logger from "./src/tools/logger.js"
import { variants } from "./finesse-variants.js"

export function createWillGame(observation, seat = observation.seat) {
  const { playerCount, handSize, level } = observation
  const variant = variants[observation.variant]
  const playerNames = Array.from({ length: playerCount }, (_, index) => `Seat ${index + 1}`)
  globalModify({ variant, playerNames, cache: new Map() })
  logger.setLevel(logger.LEVELS.ERROR)
  const options = { oneLessCard: playerCount === 3 && handSize === 4 }
  const game = new HGroup(new State(playerNames, seat, variant, options), false, undefined, level)
  game.catchup = true
  return game
}
