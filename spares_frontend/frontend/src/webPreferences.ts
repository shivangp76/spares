/** Moves the roaming preferences (`RoamingPreference` in `preferences.ts`) between this browser
    and the collection's settings, where every browser finds them, under `[web]`.

    - A change here is written to `localStorage` at once, and queued to be written up (`PATCH
      /api/settings/web`, a second later, so a slider's drag is one write). The queue is kept in
      `localStorage`, so a change made offline is written up later rather than lost.
    - When the app starts, and when its tab is shown again, the queue is written up and the
      settings read: each roaming preference takes the settings' value in `localStorage`, so the
      next first paint has it. One the settings don't have was removed (`spares config unset`, say),
      so it goes back to this browser's default, and one the app doesn't offer (a hand edit) takes
      the default without being rewritten.
    - The first time, the preferences this browser set before they roamed, and the settings don't
      have, are written up instead (the move-in). */
import { getSettings, updateWebSettings } from "./api/client";
import { valueAt } from "./collectionSettings";
import { accountKey } from "./local/copyScope";
import {
  CHANGE_EVENT,
  onRoamingChange,
  roamingPreferences,
} from "./preferences";

const PENDING_KEY = "spares_web_preferences_pending";
const MOVED_IN_KEY = "spares_web_preferences_moved_in";
const FLUSH_AFTER_MS = 1000;

const pendingKey = () => accountKey(PENDING_KEY);
const movedInKey = () => accountKey(MOVED_IN_KEY);

/** A value to write at `key` in `[web]`; `null` removes it. */
export interface WebValue {
  key: string[];
  value: unknown;
}

/** How the preferences reach the collection's settings: the host's API, or a test's stand-in. */
export interface WebPreferencesApi {
  /** The `[web]` table */
  read(): Promise<Record<string, unknown>>;
  write(values: WebValue[]): Promise<void>;
}

export const hostApi: WebPreferencesApi = {
  async read() {
    const web = (await getSettings()).values.web;
    return typeof web === "object" && web !== null
      ? (web as Record<string, unknown>)
      : {};
  },
  write: updateWebSettings,
};

const samePath = (a: string[], b: string[]) =>
  a.length === b.length && a.every((part, i) => part === b[i]);

function readPending(): WebValue[] {
  try {
    const value: unknown = JSON.parse(
      localStorage.getItem(pendingKey()) ?? "[]",
    );
    return Array.isArray(value)
      ? value.filter(
          (v): v is WebValue =>
            Array.isArray(v?.key) &&
            v.key.every((k: unknown) => typeof k === "string"),
        )
      : [];
  } catch {
    return [];
  }
}

function writePending(pending: WebValue[]): void {
  const key = pendingKey();
  try {
    if (pending.length === 0) localStorage.removeItem(key);
    else localStorage.setItem(key, JSON.stringify(pending));
  } catch {
    // Without storage, nothing is remembered to write up
  }
}

/** Queues `values` to be written up, each replacing one queued at the same path. */
export function queue(values: WebValue[]): void {
  const pending = readPending().filter(
    (p) => !values.some((v) => samePath(v.key, p.key)),
  );
  writePending([...pending, ...values]);
}

/** Writes the queue up, removing what was written unless it was changed again meanwhile. */
export async function flush(api: WebPreferencesApi): Promise<void> {
  const sent = readPending();
  if (sent.length === 0) return;
  await api.write(sent);
  const sentJson = new Map(
    sent.map((v) => [JSON.stringify(v.key), JSON.stringify(v.value)]),
  );
  writePending(
    readPending().filter(
      (p) => sentJson.get(JSON.stringify(p.key)) !== JSON.stringify(p.value),
    ),
  );
}

function movedIn(): boolean {
  try {
    return localStorage.getItem(movedInKey()) !== null;
  } catch {
    return true;
  }
}

/** Writes the queue up, then takes the settings' values (see the module docs). */
export async function sync(api: WebPreferencesApi): Promise<void> {
  try {
    await flush(api);
  } catch {
    // Kept for next time; what is still queued isn't overwritten below
  }
  const web = await api.read();
  const pending = readPending();
  const firstTime = !movedIn();
  const moveIn: WebValue[] = [];
  let changed = false;
  for (const preference of roamingPreferences.values()) {
    const path = preference.path();
    if (pending.some((p) => samePath(p.key, path))) continue;
    const value = valueAt(web, path);
    let stored: string | null;
    try {
      stored = localStorage.getItem(preference.key);
    } catch {
      return;
    }
    const wanted =
      value === undefined ? null : (preference.fromWeb(value) ?? null);
    if (value === undefined && firstTime) {
      if (stored !== null)
        moveIn.push({ key: path, value: preference.toWeb(stored) });
      continue;
    }
    if (wanted === stored) continue;
    if (wanted === null) localStorage.removeItem(preference.key);
    else localStorage.setItem(preference.key, wanted);
    changed = true;
  }
  if (firstTime) {
    queue(moveIn);
    localStorage.setItem(movedInKey(), "true");
    await flush(api).catch(() => {});
  }
  if (changed) window.dispatchEvent(new Event(CHANGE_EVENT));
}

let timer: ReturnType<typeof setTimeout> | undefined;

/** Queues each roaming preference changed here, and writes the queue up a second later. */
export function install(api: WebPreferencesApi): void {
  onRoamingChange((preference, stored) => {
    queue([{ key: preference.path(), value: preference.toWeb(stored) }]);
    clearTimeout(timer);
    timer = setTimeout(() => flush(api).catch(() => {}), FLUSH_AFTER_MS);
  });
}

/** Keeps the roaming preferences in step with the host's settings while logged in: now, and each
    time the tab is shown again. Returns what stops it. Errors are ignored: this browser's values
    stay, and the queue waits for next time. */
export function startWebPreferences(
  api: WebPreferencesApi = hostApi,
): () => void {
  install(api);
  const run = () => {
    sync(api).catch(() => {});
  };
  run();
  const onVisible = () => {
    if (document.visibilityState === "visible") run();
  };
  document.addEventListener("visibilitychange", onVisible);
  return () => {
    document.removeEventListener("visibilitychange", onVisible);
    onRoamingChange(() => {});
    clearTimeout(timer);
  };
}
