import { createHash } from "node:crypto"

const [scenario, repetitionsArg, baseline] = process.argv.slice(2)
const repetitions = Number(repetitionsArg)
if (
  (scenario !== "ascii" && scenario !== "unicode" && scenario !== "article") ||
  !Number.isSafeInteger(repetitions) ||
  repetitions < 1
)
  throw new Error("Pass ascii, unicode or article, repetitions, and optionally the baseline source")

let loaded = false
Bun.plugin({
  name: "webfetch-markdown-budget-benchmark",
  setup(build) {
    build.onLoad({ filter: /[/\\]tool[/\\]html-markdown\.ts$/ }, async ({ path }) => {
      loaded = true
      return { contents: await Bun.file(baseline ?? path).text(), loader: "ts" }
    })
  },
})
const { convertHTMLToMarkdown, MAX_MARKDOWN_BYTES } = await import("../src/tool/html-markdown")
if (!loaded) throw new Error("The comparison source was not loaded")

const fixture = (character: string) =>
  `<pre>${character.repeat(Math.floor((MAX_MARKDOWN_BYTES - 11) / Buffer.byteLength(character)))}</pre>`
const article =
  "<article><section><h2>Release notes</h2><p>A <strong>new release</strong> is available. See the " +
  '<a href="https://example.test/docs">documentation</a> for details. Revisão concluída 🧪.</p></section></article>'
const input = scenario === "article" ? article.repeat(512) : fixture(scenario === "ascii" ? "x" : "é界🧪")
const inputBytes = Buffer.byteLength(input)
if (inputBytes > MAX_MARKDOWN_BYTES) throw new Error("The fixture exceeds the HTTP body limit")

for (let index = 0; index < 5; index++) convertHTMLToMarkdown(article)
Bun.gc(true)
let output = ""
const cpu = process.cpuUsage()
const start = performance.now()
for (let index = 0; index < repetitions; index++) output = convertHTMLToMarkdown(input)
const elapsedMs = performance.now() - start
const used = process.cpuUsage(cpu)
const peakRss = process.resourceUsage().maxRSS * 1_024
const outputBytes = Buffer.byteLength(output)
if (outputBytes > MAX_MARKDOWN_BYTES || (scenario !== "article" && !output.endsWith("\n```")))
  throw new Error("Markdown exceeded the budget or was left with an unclosed code fence")
console.log(
  JSON.stringify({
    scenario,
    variant: baseline ? "baseline" : "candidate",
    inputBytes,
    outputBytes,
    repetitions,
    elapsedMs,
    cpuMs: (used.user + used.system) / 1_000,
    peakRss,
    digest: createHash("sha256").update(output).digest("hex"),
  }),
)
