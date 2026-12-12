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

import { Table, seededDeck } from "../oracle/table.mjs"

const requests = [
  ["base", "HGroup", 2, 5],
  ["white6", "HGroup", 6, 3],
  ["prism5", "RefSieve", 3, 5],
  ["pink5", "PlayfulSieve", 2, 5],
].map(([variant, convention, players, handSize]) => {
  const table = new Table(variant, 1, players, handSize, seededDeck(variant, 81001))
  return { op: "analyze", observation: { ...table.observe(), convention }, endgameBudgetMs: 0 }
})
const native = execFileSync(process.env.WILL_BOT_BIN ?? "target/release/will-bot", [], {
  input: requests.map(q => JSON.stringify(q)).join("\n") + "\n", encoding: "utf8",
}).trim().split("\n").map(line => JSON.parse(line))
assert.equal(native.length, requests.length)
for (const reply of native) assert.ok(Number.isInteger(reply.action?.type) &&
  typeof reply.reason === "string" && Array.isArray(reply.beliefs), "incomplete native decision")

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
  const actual = []
  for (const input of ${JSON.stringify(requests)}) actual.push(await request(input))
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
  console.log(JSON.stringify({ browser: report.browser, matched: requests.map(({observation: o}, i) =>
    ({ variant:o.variant, convention:o.convention, players:o.playerCount, action:native[i].action, reason:native[i].reason })) }))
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
