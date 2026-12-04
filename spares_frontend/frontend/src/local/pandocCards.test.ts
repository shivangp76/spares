// Cards and the server's HTML for them, which the tests of the browser's converters (pandoc.wasm,
// and Weavon's module in a build that ships it) compare with. Named as a test so that only tests
// build it; it has no tests of its own.
import { expect } from "bun:test";
import { spawnSync } from "node:child_process";
import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";

import { parse } from "yaml";

export const CARDS = [
  // As the template has it, with a cloze, math, a table and raw blocks
  `---
geometry: margin=1in
output: pdf_document
documentclass: extarticle
fontsize: 14pt
---
## Eigenvalues

For a square matrix $A$, a scalar $\\lambda$ is an eigenvalue if
$$\\det(A - \\lambda I) = 0.$$

The [characteristic polynomial]{.mark} of $A$ has degree $n$.

| Matrix | Eigenvalues |
|--------|-------------|
| $I$    | $1$         |

\`\`\`{=latex}
\\vspace{1em}
\`\`\`

\`\`\`{=html}
<hr>
\`\`\`
`,
  '[See [the note][li1] and *this*]{.mark}.\n\n[li1]: /cache/markdown/raw/notes/abc.md\n\n```python\nprint("hi")\n```\n',
  'Footnote[^1] and smart "quotes" -- dashes.\n\n[^1]: The note.\n\n::: {.columns}\nA div\n:::\n',
];

// A web defaults file, parsed for the device as pandoc.worker.ts does
export const WEB_DEFAULTS_YAML =
  "number-sections: true\nmetadata:\n  lang: fr\n  document-css: true\n";
export const WEB_DEFAULTS = parse(WEB_DEFAULTS_YAML) as Record<string, unknown>;

/**
 * What the server writes for `source`, with its arguments but `--embed-resources`, which the device
 * leaves off (it also minifies pandoc's styles and writes some characters as entities), with the
 * `pandoc` program.
 */
export function serverHtml(
  dir: string,
  source: string,
  webDefaults: string | null,
  pandoc = "pandoc",
): string {
  const input = join(dir, "card.md");
  const output = join(dir, "card.html");
  writeFileSync(input, source);
  const args = [
    input,
    "-o",
    output,
    "-t",
    "html5",
    "--standalone",
    "--math-method=mathml",
    "--metadata=document-css=false",
    "--metadata",
    "pagetitle=card",
  ];
  if (webDefaults !== null) {
    writeFileSync(join(dir, "web-defaults.yaml"), webDefaults);
    args.push("--defaults", join(dir, "web-defaults.yaml"));
  }
  const result = spawnSync(pandoc, args, { encoding: "utf8" });
  expect(result.status, result.stderr).toBe(0);
  return readFileSync(output, "utf8");
}
