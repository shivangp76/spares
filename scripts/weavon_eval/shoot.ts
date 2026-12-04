// Screenshots review.html in headless Chromium, its overview and the first entries of three tabs,
// to check the page after changing it, with the web app's playwright-core:
//
//   bun scripts/weavon_eval/shoot.ts <out dir>
import { homedir } from "node:os";
import { join } from "node:path";
import { chromium } from "../../spares_frontend/frontend/node_modules/playwright-core/index.mjs";

const EVAL = process.env.WEAVON_EVAL_DIR ?? join(homedir(), ".cache/weavon-eval");
const out = process.argv[2] ?? ".";
const b = await chromium.launch();
const p = await b.newPage({ viewport: { width: 1360, height: 1000 } });
const errors: string[] = [];
p.on("pageerror", (e) => errors.push(String(e)));
p.on("console", (m) => {
  if (m.type() === "error") errors.push(m.text());
});
await p.goto(`file://${join(EVAL, "review.html")}`);
await p.screenshot({ path: join(out, "review-1.png") });
for (const key of ["2", "3", "4"]) {
  await p.keyboard.press(key);
  await p.keyboard.press("j");
  await p.keyboard.press("j");
  if (key === "4") await p.keyboard.press("r");
  await p.waitForTimeout(600);
  await p.screenshot({ path: join(out, `review-${key}.png`) });
}
await b.close();
if (errors.length) {
  console.error(errors.join("\n"));
  process.exit(1);
}
