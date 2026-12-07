// Weavon's module (the build's, see pandoc-wasm.ts: the `weavon` package's, or
// `SPARES_WEAVON_WASM`'s) converts cards as the server's pandoc renders them, but for the version
// in the generator tag. Compares with `SPARES_WEAVON_PANDOC`, or `pandoc`, and only if that is the
// pandoc version Weavon follows (3.14 for Weavon 0.3.0), or it is skipped.
// `scripts/weavon_eval/setup.sh` downloads that version.
import { expect, test } from "bun:test";
import { spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

import { weavonWasm } from "../../pandoc-wasm";
import { CARDS, serverHtml, WEB_DEFAULTS, WEB_DEFAULTS_YAML } from "./pandocCards.test";
import { cardOptions } from "./pandocWasm";
import { startWeavon, unsupported } from "./weavonWasm";

const module = await WebAssembly.compile(readFileSync(weavonWasm().path));
const pandoc = process.env.SPARES_WEAVON_PANDOC ?? "pandoc";
const follows = (await startWeavon(module)).version().pandoc;
const cliVersion = spawnSync(pandoc, ["--version"], { encoding: "utf8" }).stdout?.split("\n")[0];
const withoutGenerator = (html: string) => html.replace(/\s*<meta name="generator"[^>]*>/, "");

test.skipIf(cliVersion !== `pandoc ${follows}`)(
  "Weavon's module converts cards as the server renders them",
  async () => {
    const weavon = await startWeavon(module);
    const dir = mkdtempSync(join(tmpdir(), "spares-weavon-"));
    try {
      for (const source of CARDS) {
        expect(withoutGenerator(weavon.convert(cardOptions(null), source))).toBe(
          withoutGenerator(serverHtml(dir, source, null, pandoc)),
        );
        expect(withoutGenerator(weavon.convert(cardOptions(WEB_DEFAULTS), source))).toBe(
          withoutGenerator(serverHtml(dir, source, WEB_DEFAULTS_YAML, pandoc)),
        );
      }
      // The metadata overrides the card's own, as `--metadata` does
      const html = weavon.convert(cardOptions(null), "---\npagetitle: mine\n---\n\nHi\n");
      expect(html).toContain("<title>card</title>");
      // A web defaults file's options apply, but those Weavon has no field for
      const webDefaults = {
        "number-sections": true,
        variables: { lang: "de" },
        metadata: { title: "Mine" },
        "html-math-method": { method: "mathml" },
        filters: ["mine.lua"],
        "lua-filter": "x.lua",
      };
      const options = cardOptions(webDefaults);
      expect(unsupported(options)).toEqual(["lua-filter"]);
      const source = "# One\n\n$x^2$\n";
      expect(withoutGenerator(weavon.convert(options, source))).toBe(
        withoutGenerator(
          serverHtml(
            dir,
            source,
            "number-sections: true\nvariables:\n  lang: de\nmetadata:\n  title: Mine\n",
            pandoc,
          ),
        ),
      );
    } finally {
      rmSync(dir, { recursive: true, force: true });
    }
  },
  60_000,
);

test("Weavon's version and errors", async () => {
  const weavon = await startWeavon(module);
  expect(weavon.version()).toEqual({
    weavon: expect.stringMatching(/^\d+\.\d+\.\d+$/),
    pandoc: expect.stringMatching(/^\d+\.\d+/),
  });
  // Over the module's limit on input
  expect(() => weavon.convert(cardOptions(null), "a".repeat(40 * 1024 * 1024))).toThrow(/Weavon/);
});
