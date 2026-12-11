import { useMemo, useSyncExternalStore } from "react";

export const CHANGE_EVENT = "spares-preferences-change";

/** A preference that every browser shares, kept in the collection's settings under `[web]` (see
    `spares_core::config::SparesExternalConfig::web`) as well as in this browser. This browser's
    copy is what the app reads, so the first paint has it; `webPreferences.ts` writes changes up
    and the settings' values down. Values are moved as the `localStorage` strings. */
export interface RoamingPreference {
  /** The `localStorage` key */
  key: string;
  /** Where it is in `[web]` */
  path(): string[];
  /** The `localStorage` string for a value from the settings, or `undefined` for one this app
      doesn't offer (a hand edit, say), which then takes this browser's default */
  fromWeb(value: unknown): string | undefined;
  /** The settings' value for a `localStorage` string */
  toWeb(stored: string): unknown;
}

/** Every roaming preference, by `localStorage` key. */
export const roamingPreferences = new Map<string, RoamingPreference>();

let roamingChanged: (preference: RoamingPreference, stored: string) => void = () => {};

/** Called with each roaming preference this browser changes (by `webPreferences.ts`). */
export function onRoamingChange(
  handler: (preference: RoamingPreference, stored: string) => void,
): void {
  roamingChanged = handler;
}

/** Whether this browser has a mouse or a touchscreen, for preferences kept apart for each, such as
    Vim keys, which a phone's keyboard can't use. */
export function pointerKind(): "fine" | "coarse" {
  return window.matchMedia("(pointer: coarse)").matches ? "coarse" : "fine";
}

/** Where a preference roams: `path` in `[web]`, with `perPointer` the pointer kind after it. */
interface Roams {
  path: string[];
  perPointer?: boolean;
}

function roamingPath(roams: Roams): () => string[] {
  return () => (roams.perPointer ? [...roams.path, pointerKind()] : roams.path);
}

function register(preference: RoamingPreference): RoamingPreference {
  roamingPreferences.set(preference.key, preference);
  return preference;
}

/** Writes `stored` to `localStorage` for `key`, telling `webPreferences.ts` if it roams. */
function store(key: string, stored: string): void {
  try {
    localStorage.setItem(key, stored);
  } catch {
    // Without storage the preference can't be changed, so the default stays
  }
  const roaming = roamingPreferences.get(key);
  if (roaming) roamingChanged(roaming, stored);
  window.dispatchEvent(new Event(CHANGE_EVENT));
}

/** A setting kept in this browser, falling back to `defaultValue` when unset or without storage.
    With `roams`, every browser shares it. */
function booleanPreference(key: string, defaultValue: () => boolean, roams?: Roams) {
  if (roams)
    register({
      key,
      path: roamingPath(roams),
      fromWeb: (value) => (typeof value === "boolean" ? String(value) : undefined),
      toWeb: (stored) => stored === "true",
    });
  function get(): boolean {
    try {
      const stored = localStorage.getItem(key);
      return stored === null ? defaultValue() : stored === "true";
    } catch {
      // Without storage the preference can't be remembered, so the default is used
      return defaultValue();
    }
  }

  function set(value: boolean): void {
    store(key, String(value));
  }

  function use(): boolean {
    return useSyncExternalStore(subscribe, get);
  }

  return { get, set, use };
}

/** A setting kept in this browser that is one of `values`, falling back to `defaultValue`. With
    `roams`, every browser shares it, and with `roams.numeric` it is a number in the settings. */
function choicePreference<T extends string>(
  key: string,
  values: readonly T[],
  defaultValue: T,
  roams?: Roams & { numeric?: boolean },
) {
  if (roams)
    register({
      key,
      path: roamingPath(roams),
      fromWeb: (value) => {
        const text = roams.numeric
          ? typeof value === "number"
            ? String(value)
            : undefined
          : value;
        return values.find((v) => v === text);
      },
      toWeb: (stored) => (roams.numeric ? Number(stored) : stored),
    });
  function get(): T {
    try {
      const stored = localStorage.getItem(key);
      return values.find((v) => v === stored) ?? defaultValue;
    } catch {
      return defaultValue;
    }
  }

  function set(value: T): void {
    store(key, value);
  }

  function use(): T {
    return useSyncExternalStore(subscribe, get);
  }

  return { get, set, use };
}

/** A setting kept in this browser that is some of `values`, kept in their order, falling back to
    `defaultValue` when unset or unreadable. Values no longer known are dropped. With `roams`,
    every browser shares it. */
export function listPreference<T extends string>(
  key: string,
  values: readonly T[],
  defaultValue: readonly T[],
  roams?: Roams,
) {
  if (roams)
    register({
      key,
      path: roamingPath(roams),
      fromWeb: (value) =>
        Array.isArray(value) && value.every((v) => typeof v === "string")
          ? JSON.stringify(values.filter((v) => value.includes(v)))
          : undefined,
      toWeb: (stored) => parse(stored),
    });
  function stored(): string | null {
    try {
      return localStorage.getItem(key);
    } catch {
      return null;
    }
  }

  function parse(raw: string | null): T[] {
    if (raw === null) return [...defaultValue];
    try {
      const list: unknown = JSON.parse(raw);
      if (!Array.isArray(list)) return [...defaultValue];
      return values.filter((v) => list.includes(v));
    } catch {
      return [...defaultValue];
    }
  }

  function get(): T[] {
    return parse(stored());
  }

  function set(value: readonly T[]): void {
    store(key, JSON.stringify(value));
  }

  function use(): T[] {
    // The stored string is compared, as a parsed list would be new on each read
    const raw = useSyncExternalStore(subscribe, stored);
    return useMemo(() => parse(raw), [raw]);
  }

  return { get, set, use };
}

function subscribe(onChange: () => void): () => void {
  window.addEventListener(CHANGE_EVENT, onChange);
  return () => window.removeEventListener(CHANGE_EVENT, onChange);
}

/** Whether the review page shows the running recall and rate timers. Shown unless turned off. */
const showReviewTimer = booleanPreference("spares_show_review_timer", () => true, {
  path: ["show_review_timer"],
});
export const setShowReviewTimer = showReviewTimer.set;
export const useShowReviewTimer = showReviewTimer.use;

/** Whether the review page reads cards' text aloud (see `spares_core/src/parsers/tts.rs`). Audio
    clips are played either way. On unless turned off. */
const readAloud = booleanPreference("spares_read_aloud", () => true, {
  path: ["read_aloud"],
});
export const setReadAloud = readAloud.set;
export const useReadAloud = readAloud.use;

/** Whether a card can be rated by swiping it once flipped: left for Again, right for Good, up for
    Easy (see `swipe.ts`). On by default on touchscreens, where it is a phone's quickest way. */
const swipeToRate = booleanPreference(
  "spares_swipe_to_rate",
  () => window.matchMedia("(pointer: coarse)").matches,
);
export const setSwipeToRate = swipeToRate.set;
export const useSwipeToRate = swipeToRate.use;

/** Whether a note's local graph, of the notes it links to and that link to it, is shown open. */
const localGraphOpen = booleanPreference("spares_local_graph_open", () => false);
export const setLocalGraphOpen = localGraphOpen.set;
export const useLocalGraphOpen = localGraphOpen.use;

/** Whether note editors use Vim keybindings. Off by default on touchscreens, where a phone
    keyboard can't leave Vim's normal mode to type, and shared apart by browsers with a mouse and
    those with a touchscreen, so turning it on at a laptop leaves a phone's alone. */
const vimKeybindings = booleanPreference("spares_vim_keybindings", () => pointerKind() === "fine", {
  path: ["editor", "vim_keybindings"],
  perPointer: true,
});
export const setVimKeybindings = vimKeybindings.set;
export const useVimKeybindings = vimKeybindings.use;

export const TABLE_IMPORT_PARSERS = ["markdown", "typst", "latex-note"] as const;
export type TableImportParser = (typeof TABLE_IMPORT_PARSERS)[number];
/** The markup a table of cards was last imported as, which the next import starts from. Markdown
    the first time. */
const tableImportParser = choicePreference<TableImportParser>(
  "spares_table_import_parser",
  TABLE_IMPORT_PARSERS,
  "markdown",
);
export const setTableImportParser = tableImportParser.set;
export const useTableImportParser = tableImportParser.use;

export const EDITOR_FONT_SIZES = ["12", "13", "14", "16", "18", "20"] as const;
export type EditorFontSize = (typeof EDITOR_FONT_SIZES)[number];
/** How large the note editors' text is, in pixels. The typed answer box keeps its own size. */
const editorFontSize = choicePreference<EditorFontSize>(
  "spares_editor_font_size",
  EDITOR_FONT_SIZES,
  "13",
  {
    path: ["editor", "font_size"],
    numeric: true,
  },
);
export const setEditorFontSize = editorFontSize.set;
export const useEditorFontSize = editorFontSize.use;

export const EDITOR_FONTS = ["monospace", "interface"] as const;
export type EditorFont = (typeof EDITOR_FONTS)[number];
export const EDITOR_FONT_LABELS: Record<EditorFont, string> = {
  monospace: "Monospace",
  interface: "Same as Interface",
};
/** Which font the note editors use, as notes of prose can be easier to read in the interface's. */
const editorFont = choicePreference<EditorFont>("spares_editor_font", EDITOR_FONTS, "monospace", {
  path: ["editor", "font"],
});
export const setEditorFont = editorFont.set;
export const useEditorFont = editorFont.use;

export const REVIEW_TAG_TARGETS = ["card", "note"] as const;
export type ReviewTagTarget = (typeof REVIEW_TAG_TARGETS)[number];
/** What the review page's T key tags: the card shown, as one cloze of a note can be made
    read-only (`read_only` on a preset whose query finds a tag), or its whole note. */
const reviewTagTarget = choicePreference<ReviewTagTarget>(
  "spares_review_tag_target",
  REVIEW_TAG_TARGETS,
  "card",
  { path: ["review_tag_target"] },
);
export const setReviewTagTarget = reviewTagTarget.set;
export const useReviewTagTarget = reviewTagTarget.use;

/** Whether the note editor shows line numbers beside the note's text. Never on phones, which need
    the width for the text. */
const editorLineNumbers = booleanPreference("spares_editor_line_numbers", () => true, {
  path: ["editor", "line_numbers"],
});
export const setEditorLineNumbers = editorLineNumbers.set;
export const useEditorLineNumbers = editorLineNumbers.use;

/** Whether the browser marks misspelled words in the note's text. Off unless turned on, as notes of
    code or Typst markup would be full of marks. */
const editorSpellcheck = booleanPreference("spares_editor_spellcheck", () => false, {
  path: ["editor", "spellcheck"],
});
export const setEditorSpellcheck = editorSpellcheck.set;
export const useEditorSpellcheck = editorSpellcheck.use;

/** Whether the note editors type the closing bracket or quote along with the opening one. */
const closeBrackets = booleanPreference("spares_editor_close_brackets", () => true, {
  path: ["editor", "close_brackets"],
});
export const setCloseBrackets = closeBrackets.set;
export const useCloseBrackets = closeBrackets.use;

export const PAGE_WIDTHS = ["normal", "wide", "full"] as const;
export type PageWidth = (typeof PAGE_WIDTHS)[number];
export const PAGE_WIDTH_LABELS: Record<PageWidth, string> = {
  normal: "Normal",
  wide: "Wide",
  full: "Full Screen",
};
/** How wide pages of a single column, such as the review page, are on large screens. Pages with
    a list beside a detail panel already use the full width. Phones use their full width whatever
    it is. Also read by the inline script in index.html, which applies it before the first paint. */
const pageWidth = choicePreference<PageWidth>("spares_page_width", PAGE_WIDTHS, "normal");
export const usePageWidth = pageWidth.use;

/** Sets `data-page-width` on the root element, which index.css uses to pick `--page-max-width`. */
export function setPageWidth(width: PageWidth): void {
  pageWidth.set(width);
  document.documentElement.dataset.pageWidth = width;
}

export const CARD_ZOOMS = ["100", "125", "150", "175", "200"] as const;
export type CardZoom = (typeof CARD_ZOOMS)[number];
/** How large cards' text is, in percent, for reading from further away on large screens. */
const cardZoom = choicePreference<CardZoom>("spares_card_zoom", CARD_ZOOMS, "100");
export const setCardZoom = cardZoom.set;
export const useCardZoom = cardZoom.use;

export const PAGES_PER_ROW = ["1", "2", "auto"] as const;
export type PagesPerRow = (typeof PAGES_PER_ROW)[number];
export const PAGES_PER_ROW_LABELS: Record<PagesPerRow, string> = {
  1: "One",
  2: "Two",
  auto: "Two When Wide",
};
/** How many pages of a multi-page Typst card are shown side by side, wherever cards are shown. */
const pagesPerRow = choicePreference<PagesPerRow>("spares_pages_per_row", PAGES_PER_ROW, "auto");
export const setPagesPerRow = pagesPerRow.set;
export const usePagesPerRow = pagesPerRow.use;

export const PAGE_SIZES = ["10", "20", "50", "100", "200"] as const;
export type PageSize = (typeof PAGE_SIZES)[number];
/** How many notes the notes page lists on each page. */
const notesPageSize = choicePreference<PageSize>("spares_notes_page_size", PAGE_SIZES, "20");
export const setNotesPageSize = notesPageSize.set;
export const useNotesPageSize = notesPageSize.use;

/** How many cards the cards page lists on each page. */
const cardsPageSize = choicePreference<PageSize>("spares_cards_page_size", PAGE_SIZES, "20");
export const setCardsPageSize = cardsPageSize.set;
export const useCardsPageSize = cardsPageSize.use;

/** How many tags the tags page lists on each page. */
const tagsPageSize = choicePreference<PageSize>("spares_tags_page_size", PAGE_SIZES, "50");
export const setTagsPageSize = tagsPageSize.set;
export const useTagsPageSize = tagsPageSize.use;

/** How many rows the keywords page lists on each page of a tab. */
const keywordsPageSize = choicePreference<PageSize>("spares_keywords_page_size", PAGE_SIZES, "50");
export const setKeywordsPageSize = keywordsPageSize.set;
export const useKeywordsPageSize = keywordsPageSize.use;

export const CARD_COLUMNS = [
  "id",
  "note",
  "text",
  "tags",
  "card_tags",
  "order",
  "state",
  "due",
  "queue",
  "retention",
  "special",
  "flag",
  "stability",
  "difficulty",
  "retrievability",
  "interval",
  "reps",
  "lapses",
  "leech",
  "reviewed",
  "created",
  "updated",
] as const;
export type CardColumn = (typeof CARD_COLUMNS)[number];
/** Which columns the cards page's table shows. */
const cardColumns = listPreference<CardColumn>(
  "spares_cards_columns",
  CARD_COLUMNS,
  ["id", "note", "text", "order", "state", "due", "retention", "special"],
  { path: ["cards_columns"] },
);
export const setCardColumns = cardColumns.set;
export const useCardColumns = cardColumns.use;

export const NOTE_COLUMNS = [
  "id",
  "data",
  "tags",
  "keywords",
  "cards",
  "parser",
  "reviewed",
  "created",
  "updated",
] as const;
export type NoteColumn = (typeof NOTE_COLUMNS)[number];
/** Which columns the notes page's table shows. */
const noteColumns = listPreference<NoteColumn>(
  "spares_notes_columns",
  NOTE_COLUMNS,
  ["id", "data", "tags", "keywords", "cards"],
  {
    path: ["notes_columns"],
  },
);
export const setNoteColumns = noteColumns.set;
export const useNoteColumns = noteColumns.use;

const GRAPH_SETTINGS_KEY = "spares_graph_settings";
register({
  key: GRAPH_SETTINGS_KEY,
  path: () => ["graph"],
  // `GraphPage.tsx` keeps the values it knows, of the types it knows
  fromWeb: (value) =>
    typeof value === "object" && value !== null && !Array.isArray(value)
      ? JSON.stringify(value)
      : undefined,
  toWeb: (stored) => {
    try {
      return JSON.parse(stored) as unknown;
    } catch {
      return null;
    }
  },
});

/** How the graph page draws the graph, as JSON, or `null` for the defaults. */
export function readGraphSettings(): string | null {
  try {
    return localStorage.getItem(GRAPH_SETTINGS_KEY);
  } catch {
    return null;
  }
}

export function storeGraphSettings(json: string): void {
  store(GRAPH_SETTINGS_KEY, json);
}

const COLUMN_WIDTHS_KEY = "spares_column_widths";

/** The widths, in pixels, that tables' columns were dragged to, by table and then column. */
type ColumnWidths = Record<string, Record<string, number>>;

function storedColumnWidths(): string | null {
  try {
    return localStorage.getItem(COLUMN_WIDTHS_KEY);
  } catch {
    return null;
  }
}

/** The column widths in `raw`, leaving out any that aren't a positive number. */
function parseColumnWidths(raw: string | null): ColumnWidths {
  if (raw === null) return {};
  try {
    const stored: unknown = JSON.parse(raw);
    if (typeof stored !== "object" || stored === null) return {};
    const widths: ColumnWidths = {};
    for (const [table, columns] of Object.entries(stored)) {
      if (typeof columns !== "object" || columns === null) continue;
      widths[table] = Object.fromEntries(
        Object.entries(columns).filter(
          (c): c is [string, number] => typeof c[1] === "number" && c[1] > 0,
        ),
      );
    }
    return widths;
  } catch {
    return {};
  }
}

/** Keeps `column` of `table` at `width` pixels, or, if null, as wide as its contents make it. */
export function setColumnWidth(table: string, column: string, width: number | null): void {
  const widths = parseColumnWidths(storedColumnWidths());
  const columns = { ...widths[table] };
  if (width === null) delete columns[column];
  else columns[column] = Math.round(width);
  widths[table] = columns;
  try {
    localStorage.setItem(COLUMN_WIDTHS_KEY, JSON.stringify(widths));
  } catch {
    // Without storage the width can't be remembered, so the column fits its contents
  }
  window.dispatchEvent(new Event(CHANGE_EVENT));
}

/** The widths `table`'s columns were dragged to, by column. Those not in it fit their contents. */
export function useColumnWidths(table: string): Record<string, number> {
  // The stored string is compared, as parsed widths would be new on each read
  const raw = useSyncExternalStore(subscribe, storedColumnWidths);
  return useMemo(() => parseColumnWidths(raw)[table] ?? {}, [raw, table]);
}
