// pandoc.wasm converts a card as the server renders it (`render_web_file` in spares_core's Markdown
// parser), when both are the same version. Needs pandoc.wasm downloaded by a build, and the
// `pandoc` of the server's version (`PANDOC_VERSION` in scripts/setup_vps.sh), or it is skipped.
import { expect, test } from "bun:test";
import { spawnSync } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

import { cachedPandocWasm, pandocVersion } from "../../pandoc-wasm";
import { CARDS, serverHtml, WEB_DEFAULTS, WEB_DEFAULTS_YAML } from "./pandocCards.test";
import { cardOptions, startPandoc } from "./pandocWasm";

const version = pandocVersion();
const wasmPath = cachedPandocWasm(version);
const cliVersion = spawnSync("pandoc", ["--version"], {
  encoding: "utf8",
}).stdout?.split("\n")[0];
const runnable = existsSync(wasmPath) && cliVersion === `pandoc ${version}`;

test.skipIf(!runnable)(
  "pandoc.wasm converts cards as the server renders them",
  async () => {
    const pandoc = await startPandoc(await WebAssembly.compile(readFileSync(wasmPath)));
    expect(pandoc.version()).toBe(version);
    const dir = mkdtempSync(join(tmpdir(), "spares-pandoc-"));
    try {
      for (const source of CARDS) {
        const html = pandoc.convert(cardOptions(null), source).stdout;
        expect(html).toBe(serverHtml(dir, source, null));
        expect(pandoc.convert(cardOptions(WEB_DEFAULTS), source).stdout).toBe(
          serverHtml(dir, source, WEB_DEFAULTS_YAML),
        );
      }
      const first = pandoc.convert(cardOptions(null), CARDS[0]).stdout;
      expect(first).toContain('<math display="block"');
      expect(first).toContain("<mark>characteristic polynomial</mark>");
    } finally {
      rmSync(dir, { recursive: true, force: true });
    }
  },
  60_000,
);

test("options naming files are left out of the web defaults", () => {
  const options = cardOptions({
    filters: ["a.lua"],
    css: ["a.css"],
    toc: true,
    metadata: { lang: "de" },
  });
  expect(options).not.toHaveProperty("filters");
  expect(options).not.toHaveProperty("css");
  expect(options).toMatchObject({
    toc: true,
    to: "html5",
    metadata: { lang: "de", "document-css": false, pagetitle: "card" },
  });
});
