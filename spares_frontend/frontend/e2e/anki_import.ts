// End-to-end test of importing an Anki package (.apkg) on the Notes page, in headless Chromium,
// WebKit or Firefox, against a disposable host on an empty collection:
//
// 1. Import → pick a package Anki made (spares_core/tests/fixtures/anki): the dialog takes it for
//    an Anki package. Preview says what importing it would do, and imports nothing.
// 2. Import it, with a tag: its notes are in the collection, tagged, with their reviews, and the
//    Notes page finds them by the tag.
// 3. Import it again: the dialog says the notes were imported before, and adds none.
// 4. The server rendered the notes after the import: a card shows on the Review page, and the
//    image occlusion spares made of Anki's shows on its note.
//
// 5. Preview and import a whole collection (.colpkg): the preview lists the settings it would set
//    from Anki's, which the import sets.
//
// Run after building the frontend and server (see CONTRIBUTING.md):
//
//   bun e2e/anki_import.ts chromium   # or webkit, firefox
//
// With SPARES_E2E_SHOTS=<dir> it saves a screenshot of each step.
import { spawn, spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

import { chromium, firefox, webkit } from "playwright-core";

const root = mkdtempSync(join(tmpdir(), "spares-anki-import-"));
const bin =
  process.env.SPARES_SERVER_BIN ?? join(import.meta.dir, "../../../target/debug/spares_server");
const dist = process.env.SPARES_FRONTEND_DIST ?? join(import.meta.dir, "../dist");
const port = Number(process.env.SPARES_E2E_PORT ?? 18799);
const origin = `http://127.0.0.1:${port}`;
const shots = process.env.SPARES_E2E_SHOTS;
const fixture = join(
  import.meta.dir,
  "../../../spares_core/tests/fixtures/anki/everything_legacy.apkg",
);
const collection = join(
  import.meta.dir,
  "../../../spares_core/tests/fixtures/anki/settings.colpkg",
);
const env = { ...process.env, SPARES_ROOT: root };
const user = "anki";
const password = "anki-import-password";

const init = spawnSync(
  bin,
  [
    "host",
    "init",
    "--user",
    user,
    "--user-id",
    user,
    "--bind",
    `127.0.0.1:${port}`,
    "--password-stdin",
  ],
  { env, input: password + "\n", encoding: "utf8" },
);
if (init.status !== 0) throw new Error(init.stderr);
writeFileSync(
  join(root, "host.toml"),
  `bind = "127.0.0.1:${port}"\nfrontend_dir = ${JSON.stringify(dist)}\n`,
);
if (shots) mkdirSync(shots, { recursive: true });

const server = spawn(bin, [], { env, stdio: ["ignore", "ignore", "inherit"] });
let browser;
try {
  for (let i = 0; i < 100; i++) {
    if (server.exitCode !== null) throw new Error("The disposable host exited");
    if (
      await fetch(origin).then(
        (r) => r.ok,
        () => false,
      )
    )
      break;
    await Bun.sleep(100);
  }
  const engines = { chromium, firefox, webkit };
  const engine = process.argv[2] ?? "chromium";
  if (!Object.hasOwn(engines, engine)) throw new Error(`Unknown browser: ${engine}`);
  browser = await engines[engine as keyof typeof engines].launch();
  const context = await browser.newContext({
    serviceWorkers: "block",
    viewport: { width: 1200, height: 900 },
  });
  const login = await context.request.post(origin + "/api/auth/login", {
    data: { user, password },
  });
  if (!login.ok()) throw new Error(`Login failed (${login.status()})`);
  const { csrf_token, user: account } = await login.json();
  await context.addInitScript(
    (credentials) => {
      localStorage.setItem("spares_credentials", JSON.stringify(credentials));
    },
    {
      csrfToken: csrf_token,
      accountId: account.id,
      user,
      schedulerName: "fsrs",
    },
  );
  const page = await context.newPage();
  const shot = async (name: string) => {
    if (shots) await page.screenshot({ path: join(shots, `${name}.png`) });
  };
  const notes = async (query: string) => {
    const response = await context.request.post(origin + "/api/notes/search", {
      headers: { "X-CSRF-Token": csrf_token },
      data: { query, output_type: "Notes" },
    });
    if (!response.ok()) throw new Error(`Search failed (${response.status()})`);
    const body: { Notes: unknown[] } = await response.json();
    return body.Notes.length;
  };

  // 1. Preview
  await page.goto(origin + "/notes");
  await page.getByRole("button", { name: "Import", exact: true }).click();
  const dialog = page.getByRole("dialog");
  await dialog.getByLabel("Files to import").setInputFiles(fixture);
  await dialog
    .getByRole("radio", { name: /Anki package/ })
    .isChecked()
    .then((checked) => {
      if (!checked) throw new Error("The package isn't taken for one");
    });
  await dialog.getByLabel(/Add tag/).fill("from-anki");
  await shot("1-picked");
  await dialog.getByRole("button", { name: "Preview" }).click();
  await dialog
    .getByText(
      /Would import 11 note\(s\), 20 card\(s\), 6 review\(s\), and 4 media file\(s\) from everything_legacy\.apkg/,
    )
    .waitFor();
  await shot("2-preview");
  if ((await notes("")) !== 0) throw new Error("The preview imported notes");

  // 2. Import
  await dialog.getByRole("button", { name: "Import", exact: true }).click();
  await page.getByText(/Imported 11 note\(s\), 20 card\(s\), 6 review\(s\)/).waitFor();
  await shot("3-imported");
  if ((await notes("")) !== 11) throw new Error("Not 11 notes");
  if ((await notes("tag=from-anki")) !== 11) throw new Error("Not 11 notes tagged from-anki");
  await page.goto(origin + "/notes?q=" + encodeURIComponent("tag=from-anki"));
  await page
    .getByText(/What organelle is this/)
    .first()
    .waitFor();
  await shot("4-notes");

  // 3. Again
  await page.getByRole("button", { name: "Import", exact: true }).click();
  await dialog.getByLabel("Files to import").setInputFiles(fixture);
  await dialog.getByRole("button", { name: "Preview" }).click();
  await dialog.getByText(/Would leave out 11 note\(s\) imported from it before/).waitFor();
  await shot("5-again");
  await dialog.getByRole("button", { name: "Import", exact: true }).click();
  await page.getByText(/Imported 0 note\(s\)/).waitFor();
  if ((await notes("")) !== 11) throw new Error("Importing again added notes");

  // 4. The server renders the notes after the import, so their cards can be reviewed and the
  // image occlusion shows on its note
  const failed = page.getByText(/Error loading card/);
  let rendered = false;
  for (let i = 0; i < 60 && !rendered; i++) {
    await page.goto(origin + "/review?q=" + encodeURIComponent("tag=from-anki") + "&start");
    await page.getByRole("button", { name: /Show Answer/ }).waitFor();
    await Bun.sleep(500);
    rendered = !(await failed.first().isVisible());
    if (!rendered) await Bun.sleep(1000);
  }
  if (!rendered) throw new Error("The imported cards weren't rendered");
  await shot("6-review");
  // The image occlusion's note: its only row, whose text starts with an HTML comment the
  // table doesn't show
  let occlusion = false;
  for (let i = 0; i < 60 && !occlusion; i++) {
    await page.goto(origin + "/notes?q=" + encodeURIComponent("tag=anatomy"));
    await page.getByRole("row").nth(1).click();
    await page
      .getByText(/image occlusion start/)
      .first()
      .waitFor();
    await Bun.sleep(1500);
    occlusion = !(await failed.first().isVisible());
  }
  await page.getByText("Compiled", { exact: false }).last().scrollIntoViewIfNeeded();
  await shot("7-occlusion");
  if (!occlusion) throw new Error("The image occlusion's card wasn't rendered");
  if (shots) {
    // Its shapes in the image occlusion editor, where Anki's fractions are pixels
    await page.getByRole("button", { name: /Edit image occlusion 1/ }).click();
    await Bun.sleep(3000);
    await shot("8-occlusion-editor");
  }

  // 5. A whole collection, with its settings
  const setting = async (key: string) => {
    const response = await context.request.get(origin + "/api/settings");
    if (!response.ok()) throw new Error(`Settings failed (${response.status()})`);
    const body: { values: Record<string, unknown> } = await response.json();
    return body.values[key];
  };
  await page.goto(origin + "/notes");
  await page.getByRole("button", { name: "Import", exact: true }).click();
  await dialog.getByLabel("Files to import").setInputFiles(collection);
  await dialog.getByRole("button", { name: "Preview" }).click();
  await dialog.getByText(/Would import 7 note\(s\).* from settings\.colpkg/).waitFor();
  const settings = dialog.getByText(/Settings it would set from Anki's \(\d+\)/);
  await settings.click();
  await dialog.getByText("day_starts_at = 5").waitFor();
  await settings.scrollIntoViewIfNeeded();
  await shot("9-collection");
  if ((await setting("day_starts_at")) !== 4) throw new Error("The preview changed the settings");
  await dialog.getByRole("button", { name: "Import", exact: true }).click();
  await page.getByText(/Imported 7 note\(s\).*Set \d+ setting\(s\) from Anki's/).waitFor();
  await shot("10-collection-imported");
  if ((await setting("day_starts_at")) !== 5) throw new Error("The settings weren't imported");
  console.log(`anki_import: ok in ${engine}`);
} finally {
  await browser?.close();
  server.kill();
  rmSync(root, { recursive: true, force: true });
}
