// SPDX-License-Identifier: GPL-3.0-only
// Bundle the pinned reference once so cold timing resembles the deployed JS worker.
import { createWillGame } from "../../oracle/reference/runtime.js"
import { playWillForecast } from "../../oracle/reference/forecast-game.js"

export async function decide(observation) {
  let game = createWillGame(observation)
  for (const event of structuredClone(observation.events)) game = game.handle_action(event)
  let reason
  const action = await game.take_action(selected => { reason = selected })
  return { action, reason }
}
export { playWillForecast as simulate }
