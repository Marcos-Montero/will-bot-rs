// SPDX-License-Identifier: GPL-3.0-only
import { loadEngine } from "./loader.mjs"

let engine
self.onmessage = async ({ data }) => {
  try {
    engine ??= loadEngine()
    const { decide } = await engine
    self.postMessage(decide(data))
  } catch (error) {
    self.postMessage({ error: error instanceof Error ? error.message : String(error) })
  }
}
