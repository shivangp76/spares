// Times pandoc.wasm against Weavon's module as the web app runs them (src/local/pandocWasm.ts and
// weavonWasm.ts), in Bun, whose JavaScriptCore is also Safari's engine, and writes wasm-bench.json
// for the review page. Needs pandoc.wasm of the server's version, which a build of the web app
// downloads (see pandoc-wasm.ts), and setup.sh's versions.json. Run it from the web app's directory,
// whose node_modules it uses:
//
//   cd spares_frontend/frontend && bun ../../scripts/weavon_eval/bench-wasm.ts
import { readFileSync, readdirSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";
import { brotliCompressSync, constants } from "node:zlib";
import { cachedPandocWasm } from "../../spares_frontend/frontend/pandoc-wasm.ts";
import { cardOptions, startPandoc } from "../../spares_frontend/frontend/src/local/pandocWasm.ts";
import { startWeavon } from "../../spares_frontend/frontend/src/local/weavonWasm.ts";

const EVAL = process.env.WEAVON_EVAL_DIR ?? join(homedir(), ".cache/weavon-eval");
const versions = JSON.parse(readFileSync(join(EVAL, "versions.json"), "utf8"));
const inputs: { name: string; text: string }[] = [];
for (const dir of ["notes", "features"])
  for (const f of readdirSync(join(EVAL, "corpus", dir)).filter((f) => f.endsWith(".md")))
    inputs.push({
      name: `${dir}/${f}`,
      text: readFileSync(join(EVAL, "corpus", dir, f), "utf8"),
    });
// A math-heavy card: 20 expressions of the corpus
const batch = readFileSync(join(EVAL, "corpus/math/batch-0000.md"), "utf8");
inputs.push({
  name: "math/20-expressions",
  text: batch.split("\n").slice(0, 80).join("\n"),
});

const ms = (t: number) => Math.round((performance.now() - t) * 10) / 10;
const brotli = (bytes: Uint8Array) =>
  brotliCompressSync(bytes, {
    params: { [constants.BROTLI_PARAM_QUALITY]: 9 },
  }).length;
const options = cardOptions(null);

async function bench(
  bytes: Uint8Array,
  start: (module: WebAssembly.Module) => Promise<(text: string) => unknown>,
) {
  let t = performance.now();
  const module = await WebAssembly.compile(bytes);
  const compile = ms(t);
  t = performance.now();
  const convert = await start(module);
  const started = ms(t);
  const first: Record<string, number> = {};
  for (const { name, text } of inputs) {
    t = performance.now();
    convert(text);
    first[name] = ms(t);
  }
  t = performance.now();
  for (const { text } of inputs) convert(text);
  return {
    wasmBytes: bytes.length,
    brotliBytes: brotli(bytes),
    compile,
    start: started,
    first,
    warmMean: ms(t) / inputs.length,
  };
}

const result = {
  pandoc: await bench(readFileSync(cachedPandocWasm(versions.server)), async (module) => {
    const pandoc = await startPandoc(module);
    return (text) => pandoc.convert(options, text);
  }),
  weavon: await bench(readFileSync(versions.wasm), async (module) => {
    const weavon = await startWeavon(module);
    const metadata = options.metadata as Record<string, unknown>;
    return (text) => weavon.convert(text, metadata);
  }),
};
writeFileSync(join(EVAL, "wasm-bench.json"), JSON.stringify(result, null, 1));
console.log(JSON.stringify(result, null, 1));
