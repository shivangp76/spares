import { useCallback, useState } from "react";

import { accountKey } from "../local/copyScope";

// More than `RecentSearches` shows, so the ones it hides don't leave it short
const RECENT_MAX = 16;
const sameValue = (a: unknown, b: unknown) => a === b;

function load<T>(storageKey: string): T[] {
  try {
    const parsed: unknown = JSON.parse(localStorage.getItem(storageKey) ?? "[]");
    return Array.isArray(parsed) ? (parsed as T[]) : [];
  } catch {
    return [];
  }
}

function store<T>(storageKey: string, items: T[]): T[] {
  try {
    localStorage.setItem(storageKey, JSON.stringify(items));
  } catch {
    // Recent searches are a convenience, so a storage failure only means they aren't remembered
  }
  return items;
}

/** Whether two searches are the same, ignoring surrounding whitespace. */
export const sameQuery = (a: string, b: string) => a.trim() === b.trim();

/**
 * Recent searches remembered in `localStorage` under `storageKey` (scoped per account), most recent
 * first. `same` says whether two entries are the same search, so saving one again moves it to the
 * front.
 */
export function useRecentSearches<T = string>(
  storageKey: string,
  same: (a: T, b: T) => boolean = sameValue,
) {
  const scopedKey = accountKey(storageKey);
  const [recent, setRecent] = useState<T[]>(() => load<T>(scopedKey));

  const save = useCallback(
    (item: T) => {
      setRecent((prev) =>
        store(scopedKey, [item, ...prev.filter((r) => !same(r, item))].slice(0, RECENT_MAX)),
      );
    },
    [scopedKey, same],
  );

  const remove = useCallback(
    (item: T) => {
      setRecent((prev) =>
        store(
          scopedKey,
          prev.filter((r) => !same(r, item)),
        ),
      );
    },
    [scopedKey, same],
  );

  return { recent, save, remove };
}
