import { afterEach, beforeEach, expect, test } from "bun:test";
import { setEditorFontSize } from "./preferences";
import {
  install,
  sync,
  type WebPreferencesApi,
  type WebValue,
} from "./webPreferences";

let entries: Map<string, string>;
let coarse = false;
const originals = new Map<string, PropertyDescriptor | undefined>();

function stub(name: string, value: unknown) {
  originals.set(name, Object.getOwnPropertyDescriptor(globalThis, name));
  Object.defineProperty(globalThis, name, { configurable: true, value });
}

beforeEach(() => {
  entries = new Map();
  coarse = false;
  stub("localStorage", {
    getItem: (key: string) => entries.get(key) ?? null,
    setItem: (key: string, value: string) => entries.set(key, value),
    removeItem: (key: string) => entries.delete(key),
  });
  stub("window", {
    matchMedia: (query: string) => ({
      matches: query === "(pointer: coarse)" && coarse,
    }),
    dispatchEvent: () => true,
  });
});

afterEach(() => {
  for (const [name, original] of originals) {
    if (original) Object.defineProperty(globalThis, name, original);
    else Reflect.deleteProperty(globalThis, name);
  }
  originals.clear();
});

/** A host whose `[web]` table is `web`, recording what is written to it. */
function host(
  web: Record<string, unknown>,
  fail = false,
): WebPreferencesApi & { written: WebValue[][] } {
  const written: WebValue[][] = [];
  return {
    written,
    read: async () => structuredClone(web),
    write: async (values) => {
      if (fail) throw new Error("offline");
      written.push(values);
    },
  };
}

test("the first time, preferences set here and missing there are written up", async () => {
  entries.set("spares_editor_font_size", "16");
  entries.set("spares_vim_keybindings", "true");
  entries.set("spares_show_review_timer", "false");
  entries.set("spares_review_bury_until", "2026-12-01");
  const api = host({ show_review_timer: true });
  await sync(api);
  expect(api.written).toEqual([
    [
      { key: ["editor", "vim_keybindings", "fine"], value: true },
      { key: ["editor", "font_size"], value: 16 },
    ],
  ]);
  expect(entries.get("spares_show_review_timer")).toBe("true");
  expect(entries.get("spares_review_bury_until")).toBe("2026-12-01");
});

test("afterwards, the settings' values are taken, and a removed or unknown one is the default", async () => {
  await sync(host({}));
  entries.set("spares_editor_font_size", "16");
  entries.set("spares_vim_keybindings", "true");
  entries.set("spares_read_aloud", "false");
  entries.set("spares_notes_columns", '["id"]');
  const api = host({
    editor: { font_size: 14, vim_keybindings: { coarse: true } },
    read_aloud: "loud",
    notes_columns: ["tags", "gone", "id"],
  });
  await sync(api);
  expect(api.written).toEqual([]);
  expect(entries.get("spares_editor_font_size")).toBe("14");
  expect(entries.get("spares_vim_keybindings")).toBeUndefined();
  expect(entries.get("spares_read_aloud")).toBeUndefined();
  expect(entries.get("spares_notes_columns")).toBe('["id","tags"]');

  // On a touchscreen, the other pointer kind's
  coarse = true;
  await sync(api);
  expect(entries.get("spares_vim_keybindings")).toBe("true");
});

test("a change made offline is written up later, and not overwritten meanwhile", async () => {
  await sync(host({}));
  const offline = host({ editor: { font_size: 14 } }, true);
  install(offline);
  setEditorFontSize("18");
  expect(entries.get("spares_editor_font_size")).toBe("18");
  await sync(offline);
  expect(entries.get("spares_editor_font_size")).toBe("18");

  const online = host({ editor: { font_size: 14 } });
  await sync(online);
  expect(online.written).toEqual([
    [{ key: ["editor", "font_size"], value: 18 }],
  ]);
  expect(entries.get("spares_web_preferences_pending")).toBeUndefined();
});

test("pending queue and move-in flag are scoped per account", async () => {
  entries.set(
    "spares_credentials",
    JSON.stringify({
      accountId: "alice",
      csrfToken: "t",
      user: "alice",
      schedulerName: "fsrs",
    }),
  );
  await sync(host({}));
  const offline = host({}, true);
  install(offline);
  setEditorFontSize("18");
  await sync(offline);
  expect(entries.get("spares_web_preferences_pending:alice")).toBeDefined();

  // Switching to another account does not flush Alice's pending changes into Bob's settings
  entries.set(
    "spares_credentials",
    JSON.stringify({
      accountId: "bob",
      csrfToken: "t",
      user: "bob",
      schedulerName: "fsrs",
    }),
  );
  const bobHost = host({ editor: { font_size: 13 } });
  await sync(bobHost);
  expect(bobHost.written).toEqual([]);
  expect(entries.get("spares_editor_font_size")).toBe("13");
  expect(entries.get("spares_web_preferences_pending:alice")).toBeDefined();
});
