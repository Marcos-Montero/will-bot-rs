// SPDX-License-Identifier: GPL-3.0-only
import { compatibleDeal, observation } from "./deals.mjs"

self.onmessage = async ({ data: { engine, task } }) => {
  try {
    let decide, simulate
    if (engine === "js") {
      ;({ decide, simulate } = await import("./reference.js"))
    } else {
      const loaded = await (await import("./wasm/loader.mjs")).loadEngine()
      decide = loaded.decide
      simulate = (observation, deck) => loaded.decide({ op: "simulate", observation, deck }).score
    }
    if (task === "decision") {
      self.postMessage(await decide(observation))
      return
    }
    let index = 0
    for (;;) {
      const score = await simulate(observation, compatibleDeal(index++))
      if (!Number.isInteger(score) || score < 0 || score > 25) throw new Error("invalid score " + score)
      self.postMessage({ score })
    }
  } catch (error) {
    self.postMessage({ error: String(error) })
  }
}
