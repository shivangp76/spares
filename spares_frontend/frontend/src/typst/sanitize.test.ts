import { expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import {
  createTypstCompiler,
  createTypstRenderer,
  loadFonts,
} from "@myriaddreamin/typst.ts";
import { chromium, type Browser } from "playwright-core";

const frontendDir = resolve(import.meta.dir, "../..");

test(
  "sanitizeTypstSvg keeps compiled Typst SVGs renderable while stripping XSS vectors",
  async () => {
    let browser: Browser;
    try {
      browser = await chromium.launch({ headless: true });
    } catch (e) {
      if (String(e).includes("Executable doesn't exist")) return;
      throw e;
    }
    try {
      const built = await Bun.build({
        entrypoints: [
          resolve(import.meta.dir, "sanitize.ts"),
          resolve(import.meta.dir, "pages.ts"),
        ],
        format: "esm",
        target: "browser",
      });
      expect(built.success).toBe(true);
      const [sanitizeCode, pagesCode] = await Promise.all(
        built.outputs.map((out) => out.text()),
      );

      const compilerWasm = readFileSync(
        resolve(
          frontendDir,
          "node_modules/@myriaddreamin/typst-ts-web-compiler/pkg/typst_ts_web_compiler_bg.wasm",
        ),
      );
      const rendererWasm = readFileSync(
        resolve(
          frontendDir,
          "node_modules/@myriaddreamin/typst-ts-renderer/pkg/typst_ts_renderer_bg.wasm",
        ),
      );
      const font = readFileSync(
        resolve(import.meta.dir, "fonts/texgyreheros-regular.otf"),
      );

      const compiler = createTypstCompiler();
      await compiler.init({
        getModule: () => compilerWasm,
        beforeBuild: [loadFonts([new Uint8Array(font)], { assets: false })],
      });
      const renderer = createTypstRenderer();
      await renderer.init({ getModule: () => rendererWasm });

      const embeddedSvg =
        '<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><script>window.__xss=99</script><rect width="10" height="10" onload="window.__xss=98"/></svg>';
      compiler.mapShadow("/sample.svg", new TextEncoder().encode(embeddedSvg));

      const source = String.raw`
= Heading <sec>
Hello \& \<img src=x onerror=alert(1)\>
#text(fill: rgb(0, 0, 0, 0))[card-1]
#link("https://example.com")[web]
#link("javascript:alert(1)")[js]
#link("@typst:alert(2)")[typst]
#link("/media/audio/clip.mp3")[audio]
#link(<sec>)[internal]
#link("/n/typst/abc.typ")[note]
#image("/sample.svg", width: 20pt)
#pagebreak()
Page 2
`;
      compiler.addSource("/main.typ", source);
      const artifact = await compiler.compile({ mainFilePath: "/main.typ" });
      expect(artifact.result).toBeDefined();
      const rawSvg = await renderer.renderSvg({
        artifactContent: artifact.result!,
      });

      const page = await browser.newPage();
      await page.setContent(
        '<!doctype html><html><body><div id="host"></div></body></html>',
      );
      const res = await page.evaluate(
        async ({ sanitizeCode, pagesCode, rawSvg }) => {
          const sanitizeUrl = URL.createObjectURL(
            new Blob([sanitizeCode], { type: "text/javascript" }),
          );
          const pagesUrl = URL.createObjectURL(
            new Blob([pagesCode], { type: "text/javascript" }),
          );
          const { sanitizeTypstSvg } = await import(sanitizeUrl);
          const { splitPages } = await import(pagesUrl);

          const clean: string = sanitizeTypstSvg(rawSvg);
          const host = document.getElementById("host")!;
          host.innerHTML = clean;

          const svgEl = host.querySelector("svg");
          const rect = svgEl?.getBoundingClientRect();
          const tsels = [...host.querySelectorAll(".tsel")].map(
            (el) => el.textContent ?? "",
          );
          const links = [...host.querySelectorAll("a")].map((a) => ({
            href: a.getAttribute("href"),
            xlinkHref: a.getAttributeNS("http://www.w3.org/1999/xlink", "href"),
            onclick: a.getAttribute("onclick"),
          }));
          const pages = splitPages(clean);

          const w = window as unknown as { __xss: number };
          w.__xss = 0;
          const payloads = [
            '<svg onload="window.__xss=1"><script>window.__xss=2</script><rect width="10" height="10"/></svg>',
            '<svg><foreignObject><img src=x onerror="window.__xss=3"></foreignObject></svg>',
            '<svg><foreignObject><div class="tsel"><img src=x onerror="window.__xss=4"></div></foreignObject></svg>',
            '<svg><foreignObject onclick="window.__xss=5"><div class="tsel" onclick="window.__xss=6" style="background:url(x)">ok</div></foreignObject></svg>',
            '<svg><style>&lt;/style&gt;&lt;img src=x onerror="window.__xss=7"&gt;</style></svg>',
            '<svg><a xlink:href="javascript:window.__xss=8"><rect width="10" height="10"/></a></svg>',
            '<svg><a href="data:text/html,<script>alert(1)</script>"><rect width="10" height="10"/></a></svg>',
            '<svg><animate attributeName="href" to="javascript:alert(1)"/></svg>',
            '<svg><use xlink:href="https://evil.example/x.svg#y"/></svg>',
            '<svg><image xlink:href="https://evil.example/pixel.png"/></svg>',
            '<img src=x onerror="window.__xss=9"><svg><rect width="10" height="10"/></svg>',
          ];
          const sanitizedPayloads = payloads.map((p) => sanitizeTypstSvg(p));
          const box = document.createElement("div");
          document.body.appendChild(box);
          box.innerHTML = sanitizedPayloads.join("");
          await new Promise((r) => setTimeout(r, 50));

          return {
            hasSvg: svgEl !== null,
            width: rect?.width ?? 0,
            height: rect?.height ?? 0,
            uses: host.querySelectorAll("use").length,
            scripts: host.querySelectorAll("script").length,
            images: host.querySelectorAll("image").length,
            tsels,
            links,
            pageCount: pages?.length ?? 0,
            xss: w.__xss,
            sanitizedPayloads,
          };
        },
        { sanitizeCode, pagesCode, rawSvg },
      );

      expect(res.hasSvg).toBe(true);
      expect(res.width).toBeGreaterThan(0);
      expect(res.height).toBeGreaterThan(0);
      expect(res.uses).toBeGreaterThan(0);
      expect(res.scripts).toBe(0);
      expect(res.images).toBe(1);
      expect(res.pageCount).toBe(2);
      expect(res.tsels.some((t) => /^card-\d+$/.test(t.trim()))).toBe(true);
      expect(res.tsels.some((t) => t.includes("Heading"))).toBe(true);
      expect(res.tsels.some((t) => t.includes("Page 2"))).toBe(true);

      // Safe links kept, unsafe hrefs and all onclick handlers stripped
      expect(res.links.every((l) => l.onclick === null)).toBe(true);
      const hrefs = res.links
        .map((l) => l.href ?? l.xlinkHref)
        .filter((h): h is string => h !== null);
      expect(hrefs).toContain("https://example.com");
      expect(hrefs).toContain("/media/audio/clip.mp3");
      expect(hrefs).toContain("/n/typst/abc.typ");
      expect(hrefs.some((h) => h.startsWith("javascript:"))).toBe(false);

      // Adversarial payloads never execute and strip active content
      expect(res.xss).toBe(0);
      expect(res.sanitizedPayloads[0]).not.toContain("onload");
      expect(res.sanitizedPayloads[0]).not.toContain("<script");
      expect(res.sanitizedPayloads[1]).not.toContain("foreignObject");
      expect(res.sanitizedPayloads[2]).not.toContain("foreignObject");
      expect(res.sanitizedPayloads[3]).toBe(
        '<svg><foreignObject><div class="tsel">ok</div></foreignObject></svg>',
      );
      expect(res.sanitizedPayloads[4]).not.toContain("<style");
      expect(res.sanitizedPayloads[5]).not.toContain("javascript:");
      expect(res.sanitizedPayloads[6]).not.toContain("data:");
      expect(res.sanitizedPayloads[7]).not.toContain("<animate");
      expect(res.sanitizedPayloads[8]).not.toContain("evil.example");
      expect(res.sanitizedPayloads[9]).not.toContain("evil.example");
      expect(res.sanitizedPayloads[10]).not.toContain("<img");
    } finally {
      await browser.close();
    }
  },
  20_000,
);
