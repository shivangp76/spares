// Weavon's module converts cards as the server's pandoc renders them, but for the version in the
// generator tag. Runs only with `SPARES_WEAVON_WASM` (the module, see pandoc-wasm.ts), and
// compares with `SPARES_WEAVON_PANDOC`, or `pandoc`: best the pandoc version Weavon follows (3.13),
// which `scripts/weavon_eval/setup.sh` downloads.
import { expect, test } from "bun:test";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

import { CARDS, serverHtml } from "./pandocCards.test";
import { cardOptions } from "./pandocWasm";
import { startWeavon } from "./weavonWasm";

const wasmPath = process.env.SPARES_WEAVON_WASM;
const pandoc = process.env.SPARES_WEAVON_PANDOC ?? "pandoc";
const withoutGenerator = (html: string) => html.replace(/\s*<meta name="generator"[^>]*>/, "");

test.skipIf(!wasmPath)(
  "Weavon's module converts cards as the server renders them",
  async () => {
    const weavon = await startWeavon(await WebAssembly.compile(readFileSync(wasmPath!)));
    expect(weavon.version()).toMatch(/^\d+\.\d+\.\d+ \(pandoc \d/);
    const metadata = cardOptions(null).metadata as Record<string, unknown>;
    const dir = mkdtempSync(join(tmpdir(), "spares-weavon-"));
    try {
      for (const source of CARDS)
        expect(withoutGenerator(weavon.convert(source, metadata))).toBe(
          withoutGenerator(serverHtml(dir, source, null, pandoc)),
        );
      // The metadata overrides the card's own, as `--metadata` does
      const html = weavon.convert("---\npagetitle: mine\n---\n\nHi\n", {
        pagetitle: "card",
      });
      expect(html).toContain("<title>card</title>");
    } finally {
      rmSync(dir, { recursive: true, force: true });
    }
  },
  60_000,
);

test.skipIf(!wasmPath)("Weavon's errors are thrown", async () => {
  const weavon = await startWeavon(await WebAssembly.compile(readFileSync(wasmPath!)));
  // Over the module's limit on input
  expect(() => weavon.convert("a".repeat(40 * 1024 * 1024), {})).toThrow(/Weavon/);
});
