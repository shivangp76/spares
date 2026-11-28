import type { SearchField } from "./types/spares";

/** A suggestion for the search box: `insert` replaces the text from `from` to `to`. */
export interface Completion {
  label: string;
  insert: string;
  detail?: string;
}

export interface Completions {
  from: number;
  to: number;
  items: Completion[];
}

const KEYWORDS = ["and", "or", "not"];
const OPERATOR = /^([\p{L}\p{N}_.[\]]+?)\s*(!=|<=|>=|=|~|<|>)\s*(.*)$/su;

/** The names a field can hold, like the card states of `c.state`, which is also written `card.state`. */
function valuesOf(field: string, fields: SearchField[]): string[] {
  const name = field.replace(/^card\./, "c.");
  return fields.find((f) => f.name === name)?.values ?? [];
}

/** Whether `c` is a straight or curly double quote. */
const isQuote = (c: string) => c === '"' || c === "\u201C" || c === "\u201D";

/** Whether `c` ends a term, outside quotes. */
const endsTerm = (c: string) => /[\s()"“”]/.test(c);

/**
 * Finds the start index of an unclosed quote before `caret` (handling straight quotes, curly
 * quotes, `\\` / `\"` escapes, and raw `#"..."#` strings), or `null` if the caret is outside
 * quotes.
 */
function findOpenQuote(before: string): { start: number; raw: boolean } | null {
  let i = 0;
  let open: { start: number; ch: string; raw: boolean } | null = null;
  while (i < before.length) {
    const c = before[i];
    if (open === null) {
      if (c === "#" && i + 1 < before.length && isQuote(before[i + 1])) {
        open = { start: i, ch: before[i + 1], raw: true };
        i += 2;
        continue;
      }
      if (isQuote(c)) {
        open = { start: i, ch: c, raw: false };
      }
    } else if (!open.raw && c === "\\") {
      i += 2;
      continue;
    } else if (c === '"' || (open.ch !== '"' && isQuote(c))) {
      if (!open.raw) {
        open = null;
      } else if (before[i + 1] === "#") {
        open = null;
        i += 2;
        continue;
      }
    }
    i++;
  }
  return open ? { start: open.start, raw: open.raw } : null;
}

/** Whether a value has to be quoted to be written as a search value, as `tag="spanish:verbs"` does. */
export function needsQuotes(value: string): boolean {
  if (KEYWORDS.includes(value.toLowerCase())) return true;
  return !/^[\p{L}\p{N}._+][\p{L}\p{N}._+-]*$/u.test(value);
}

/** Escapes `value` inside a quoted search string (escaping `\`, `"`, `“`, `”`). */
export function quoteSearchString(value: string): string {
  return `"${value.replace(/[\\"“”]/g, "\\$&")}"`;
}

/** `value` as written in a search query, quoted and escaped if it has to be. */
export function quoteSearchValue(value: string): string {
  return needsQuotes(value) ? quoteSearchString(value) : value;
}

/**
 * The suggestions for the term the caret is at in `query`: field names while a field is typed,
 * and after `tag=`, a field of a few values like `c.state=` or `link_relation=`, or a sort, the
 * tags, values or sortable fields. Null when there are none.
 */
export function searchCompletions(
  query: string,
  caret: number,
  fields: SearchField[],
  tags: string[],
  max = 8,
): Completions | null {
  const before = query.slice(0, caret);
  const open = findOpenQuote(before);
  const openQuote = open?.start ?? null;

  // Locate the start of the current term; if an operator precedes the caret with spaces around it
  // (e.g. `tag = ma|`), walk back past the operator and field name too.
  let start = openQuote ?? caret;
  while (start > 0 && !endsTerm(query[start - 1])) start--;
  // Check whether the current slice lacks an operator because spaces surround the operator, as in
  // `tag = ma|` or `tag = |`.
  let prefixStart = start;
  const spacedOp = before
    .slice(0, start)
    .match(/([\p{L}\p{N}_.[\]]+)\s*(!=|<=|>=|=|~|<|>)\s*$/u);
  if (spacedOp && !OPERATOR.test(query.slice(start, openQuote ?? caret))) {
    const candidateStart = start - spacedOp[0].length;
    if (
      candidateStart === 0 ||
      endsTerm(query[candidateStart - 1]) ||
      query[candidateStart - 1] === "-"
    ) {
      prefixStart = candidateStart;
    }
  }
  start = prefixStart;
  if (query[start] === "-") start++;
  let term = query.slice(start, openQuote ?? caret);
  let end = caret;
  if (open !== null) {
    // Advance to closing quote (or `"` + `#` for raw strings)
    let i = caret;
    while (i < query.length) {
      if (!open.raw && query[i] === "\\") {
        i += 2;
        continue;
      }
      if (isQuote(query[i])) {
        if (!open.raw) {
          i++;
          break;
        }
        if (query[i + 1] === "#") {
          i += 2;
          break;
        }
      }
      i++;
    }
    end = i;
  } else {
    while (end < query.length && !endsTerm(query[end])) end++;
  }

  const match = OPERATOR.exec(term);
  if (!match) {
    // A field being typed, which can't be in quotes
    if (
      openQuote !== null ||
      term.length === 0 ||
      KEYWORDS.includes(term.toLowerCase())
    )
      return null;
    term = term.toLowerCase();
    const items = fields
      .filter(
        (f) =>
          f.name !== term &&
          (f.name.startsWith(term) ||
            (f.name.startsWith("c.") && f.name.slice(2).startsWith(term))),
      )
      .slice(0, max)
      .map((f) => ({ label: f.name, insert: f.name, detail: f.about }));
    return items.length > 0 ? { from: start, to: end, items } : null;
  }

  const [, field, op, rest] = match;
  const valueStart = openQuote ?? start + term.length - rest.length;
  const quotePrefixLen = open ? (open.raw ? 2 : 1) : 0;
  const typed =
    openQuote !== null ? before.slice(openQuote + quotePrefixLen) : rest;
  const startsWith = (candidate: string, prefix: string) =>
    candidate.toLowerCase().startsWith(prefix.toLowerCase());
  const matchesField = (name: string, prefix: string) =>
    startsWith(name, prefix) ||
    (name.startsWith("c.") && startsWith(name.slice(2), prefix));
  let from = valueStart;
  let candidates: Completion[] = [];
  if (field === "tag" && ["=", "!=", "~"].includes(op)) {
    const contains = (tag: string) =>
      op === "~"
        ? tag.toLowerCase().includes(typed.toLowerCase())
        : startsWith(tag, typed);
    candidates = tags
      .filter((t) => t !== typed && contains(t))
      .map((t) => ({ label: t, insert: quoteSearchValue(t) }));
  } else if (valuesOf(field, fields).length > 0 && ["=", "!="].includes(op)) {
    candidates = valuesOf(field, fields)
      .filter((s) => s !== typed && startsWith(s, typed))
      .map((s) => ({ label: s, insert: s }));
  } else if (
    (field === "sort_by_asc" || field === "sort_by_desc") &&
    op === "=" &&
    openQuote === null
  ) {
    // A sort lists fields separated by `,`, and the last one is being typed
    const last = typed.slice(typed.lastIndexOf(",") + 1);
    from = caret - last.length;
    end = caret;
    while (end < query.length && !endsTerm(query[end]) && query[end] !== ",")
      end++;
    candidates = fields
      .filter(
        (f) => f.sortable && f.name !== last && matchesField(f.name, last),
      )
      .map((f) => ({ label: f.name, insert: f.name, detail: f.about }));
  }
  const items = candidates.slice(0, max);
  return items.length > 0 ? { from, to: end, items } : null;
}

/** `query` with `completion` applied, and where the caret goes after it. */
export function applyCompletion(
  query: string,
  completions: Completions,
  completion: Completion,
): { query: string; caret: number } {
  return {
    query:
      query.slice(0, completions.from) +
      completion.insert +
      query.slice(completions.to),
    caret: completions.from + completion.insert.length,
  };
}
