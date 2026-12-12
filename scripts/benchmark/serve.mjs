// SPDX-License-Identifier: GPL-3.0-only
// node scripts/benchmark/serve.mjs [port] -- run after scripts/build-wasm.sh.
import { execFileSync } from "node:child_process"
import { mkdir, readFile } from "node:fs/promises"
import { join } from "node:path"
import { createServer } from "node:http"

await mkdir("target/browser-bench", { recursive: true })
execFileSync("npx", ["--yes", "esbuild@0.28.2", "scripts/benchmark/reference-entry.mjs",
  "--bundle", "--minify", "--platform=browser", "--target=es2022", "--format=esm",
  "--outfile=target/browser-bench/reference.js"], { stdio: "inherit" })
const dist = process.env.WILL_BOT_DIST ?? "dist"
await readFile(join(dist, "will_bot_rs_bg.wasm"))
let finalRoundDeals
if (process.argv.includes("--last-round")) {
  const { lastRound } = await import("../../oracle/cases.mjs")
  const table = lastRound()
  // Fixed synthetic, fully dealt final round. The deck is a referee input.
  finalRoundDeals = `export const observation = ${JSON.stringify(table.observe())}
export const firstSeed = null
const deck = ${JSON.stringify(table.deck)}
export const compatibleDeal = () => deck`
}
const files = {
  "/page.mjs": "scripts/benchmark/page.mjs", "/worker.mjs": "scripts/benchmark/worker.mjs",
  "/deals.mjs": "scripts/benchmark/deals.mjs", "/reference.js": "target/browser-bench/reference.js",
}
for (const name of ["loader.mjs", "will_bot_rs.js", "will_bot_rs_bg.wasm", "version.json"]) {
  files["/wasm/" + name] = join(dist, name)
}
const server = createServer(async (req, res) => {
  const { pathname } = new URL(req.url, "http://localhost")
  try {
    if (pathname === "/" && req.method === "GET") {
      res.writeHead(200, { "content-type": "text/html; charset=utf-8" })
      res.end('<!doctype html><meta name="viewport" content="width=device-width, initial-scale=1"><title>Will-Bot benchmark</title><pre></pre><script type="module" src="./page.mjs"></script>')
    } else if (Object.hasOwn(files, pathname) && req.method === "GET") {
      const contents = pathname === "/deals.mjs" && finalRoundDeals ? finalRoundDeals : await readFile(files[pathname])
      const mime = pathname.endsWith(".wasm") ? "application/wasm" : pathname.endsWith(".json") ?
        "application/json" : "text/javascript"
      res.writeHead(200, { "content-type": mime }).end(contents)
    } else if (pathname === "/report" && req.method === "POST") {
      const chunks = []
      for await (const chunk of req) chunks.push(chunk)
      console.log(JSON.stringify(JSON.parse(Buffer.concat(chunks).toString())))
      res.writeHead(204).end()
    } else res.writeHead(404).end()
  } catch (error) { res.writeHead(500).end(String(error)) }
})
server.listen(Number(process.argv.slice(2).find(arg => !arg.startsWith("--")) ?? 0), "127.0.0.1", () => {
  console.log("Open http://127.0.0.1:" + server.address().port + "/ and keep the tab active.")
})
