// SPDX-License-Identifier: GPL-3.0-only
import init, { decideJson, engineVersion } from "./will_bot_rs.js"

/** Load once per worker. Pass WASM bytes when the host does not support URL fetch. */
export async function loadEngine(bytes) {
  await init(bytes === undefined ? undefined : { module_or_path: bytes })
  return {
    version: engineVersion(),
    decide(observation) {
      return JSON.parse(decideJson(JSON.stringify(observation)))
    },
  }
}
