// SPDX-License-Identifier: GPL-3.0-only
import { observation, firstSeed } from "./deals.mjs"

const output = document.querySelector("pre")
const version = await (await fetch("./wasm/version.json")).json()
const report = { version, browser: navigator.userAgent, hardwareConcurrency: navigator.hardwareConcurrency,
  level: observation.level, variant: observation.variant, playerCount: observation.playerCount, firstSeed,
  position: firstSeed === null ? "last-round" : "opening", windowMs: 10000, trials: [] }

function measure(engine, task) {
  return new Promise((resolve, reject) => {
    const start = performance.now()
    const worker = new Worker("./worker.mjs", { type: "module" })
    let timer, firstMs, samples = 0
    const scores = []
    function finish(error, result) {
      worker.terminate()
      clearTimeout(timer)
      clearTimeout(watchdog)
      if (error) reject(error)
      else resolve(result)
    }
    const watchdog = setTimeout(() => finish(new Error(engine + " exceeded 120 s")), 120000)
    if (task === "forecast") {
      timer = setTimeout(() => {
        if (firstMs !== undefined) finish(null, { engine, task, firstMs, samples, firstScores: scores })
      }, report.windowMs)
    }
    worker.onmessage = ({ data }) => {
      const elapsed = performance.now() - start
      if (data.error) return finish(new Error(engine + " " + task + ": " + data.error))
      if (task === "decision") return finish(null, { engine, task, latencyMs: elapsed, decision: data })
      firstMs ??= elapsed
      if (elapsed < report.windowMs) {
        samples++
        if (scores.length < 5) scores.push(data.score)
      } else finish(null, { engine, task, firstMs, samples, firstScores: scores })
    }
    worker.onerror = event => finish(new Error(event.message))
    worker.postMessage({ engine, task })
  })
}

try {
  const selected = new URLSearchParams(location.search).get("engine")
  for (const task of ["decision", "forecast"]) {
    // Paired trials in reverse order reduce one-sided effects of browser caches or thermal load.
    const order = task === "decision" ? ["js", "wasm", "wasm", "js", "js", "wasm"] : ["js", "wasm", "wasm", "js"]
    for (const engine of order.filter(name => !selected || name === selected)) {
      output.textContent = JSON.stringify(report, null, 2) + "\nRunning " + engine + " " + task
      report.trials.push(await measure(engine, task))
    }
  }
} catch (error) { report.error = String(error) }
output.textContent = JSON.stringify(report, null, 2)
await fetch("./report", { method: "POST", body: JSON.stringify(report) })
