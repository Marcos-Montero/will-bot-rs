// SPDX-License-Identifier: GPL-3.0-only
// Run from the checkout root after cargo build --release and scripts/build-wasm.sh.
// --serve exposes the same check to a manually opened browser on loopback.
import assert from "node:assert/strict"
import { execFileSync, spawn } from "node:child_process"
import { randomUUID } from "node:crypto"
import { mkdtemp, readFile, rm } from "node:fs/promises"
import { createServer } from "node:http"
import { tmpdir } from "node:os"
import { join } from "node:path"
import { setTimeout as delay } from "node:timers/promises"

const events = Array.from({ length: 10 }, (_, order) => ({
  type: "draw", playerIndex: order < 5 ? 0 : 1, order,
  suitIndex: order < 5 ? -1 : order % 5, rank: order < 5 ? -1 : order % 5 + 1,
}))
const observation = { variant: "base", level: 1, playerCount: 2, handSize: 5, seat: 0, events }
const native = JSON.parse(execFileSync(process.env.WILL_BOT_BIN ?? "target/release/will-bot", [], {
  input: JSON.stringify(observation) + "\n", encoding: "utf8",
}))
assert.ok(Number.isInteger(native.action?.type) && typeof native.reason === "string",
  "native decision must include an action and reason")

const reportPath = "/" + randomUUID()
const page = `<!doctype html><meta charset="utf-8"><title>Will-Bot WASM worker check</title>
<pre id="result">Starting module worker…</pre><script type="module">
const output = document.getElementById("result")
const worker = new Worker("/worker.mjs", { type: "module" })
function request(input) {
  return new Promise((resolve, reject) => {
    worker.onerror = event => reject(new Error(event.message))
    worker.onmessage = ({ data }) => resolve(data)
    worker.postMessage(input)
  })
}
try {
  const invalid = await request({})
  if (typeof invalid.error !== "string") throw new Error("Missing invalid observation error")
  const actual = await request(${JSON.stringify(observation)})
  const report = { actual, browser: navigator.userAgent }
  const response = await fetch("${reportPath}", { method: "POST", body: JSON.stringify(report) })
  output.textContent = response.ok ? JSON.stringify(report, null, 2) : "FAIL: " + await response.text()
} catch (error) {
  output.textContent = "FAIL: " + error
  await fetch("${reportPath}", { method: "POST", body: JSON.stringify({ error: String(error) }) })
} finally { worker.terminate() }
</script>`
const types = {
  "/loader.mjs": "text/javascript", "/worker.mjs": "text/javascript",
  "/will_bot_rs.js": "text/javascript", "/will_bot_rs_bg.wasm": "application/wasm",
}
const completion = Promise.withResolvers()
const server = createServer(async (req, res) => {
  try {
    if (req.url === "/" && req.method === "GET") {
      res.writeHead(200, { "content-type": "text/html; charset=utf-8" }).end(page)
    } else if (Object.hasOwn(types, req.url) && req.method === "GET") {
      const file = await readFile(join("dist", req.url.slice(1)))
      res.writeHead(200, { "content-type": types[req.url] }).end(file)
    } else if (req.url === reportPath && req.method === "POST") {
      const chunks = []
      for await (const chunk of req) chunks.push(chunk)
      const report = JSON.parse(Buffer.concat(chunks).toString())
      assert.ifError(report.error)
      assert.deepEqual(report.actual, native)
      res.writeHead(200).end("ok", () => completion.resolve(report))
    } else res.writeHead(404).end()
  } catch (error) {
    res.writeHead(500).end(String(error))
    completion.reject(error)
  }
})
await new Promise(resolve => server.listen(0, "127.0.0.1", resolve))
const url = `http://127.0.0.1:${server.address().port}/`
const manual = process.argv.includes("--serve")
const timer = new AbortController()
let browser, profile
try {
  if (manual) {
    console.log("Open " + url + " in a browser")
  } else {
    profile = await mkdtemp(join(tmpdir(), "will-bot-smoke-"))
    const chrome = process.env.CHROME_BIN ?? (process.platform === "darwin" ?
      "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome" : "google-chrome")
    browser = spawn(chrome, ["--headless", "--no-first-run", "--disable-dev-shm-usage",
      `--user-data-dir=${profile}`, url], { stdio: "ignore" })
    browser.once("error", completion.reject)
    browser.once("exit", (code, signal) =>
      completion.reject(new Error("Chrome exited before the worker replied: " + (signal ?? code))))
  }
  const report = await Promise.race([
    completion.promise,
    delay(manual ? 180000 : 60000, null, { signal: timer.signal })
      .then(() => { throw new Error("Timed out waiting for the browser worker") }),
  ])
  console.log(JSON.stringify(report))
} finally {
  timer.abort()
  server.close()
  server.closeAllConnections()
  if (browser && browser.exitCode === null && browser.signalCode === null && browser.pid) {
    const exited = new Promise(resolve => browser.once("exit", resolve))
    browser.kill()
    await exited
  }
  if (profile) await rm(profile, { recursive: true, force: true, maxRetries: 5 })
}
