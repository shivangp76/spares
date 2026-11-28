import { expect, test } from "bun:test";
import {
  OLD_DISMISSED_KEY,
  forgetOldDismissal,
  oldDismissal,
  sinceOptimized,
} from "./optimizeNudge";
import type { OptimizeStatusResponse } from "./types/spares";

const status = (
  more: Partial<OptimizeStatusResponse>,
): OptimizeStatusResponse => ({
  optimizable: true,
  review_count: 2000,
  fitted_at: "2026-10-01",
  reviews_since: 512,
  days_since: 10,
  suggested: true,
  after_reviews: 500,
  after_days: 30,
  auto_optimize: false,
  optimizing: false,
  proposal: null,
  ...more,
});

test("says what has passed since optimizing", () => {
  expect(sinceOptimized(status({}))).toBe(
    "512 reviews since you last optimized",
  );
  expect(sinceOptimized(status({ reviews_since: 40, days_since: 35 }))).toBe(
    "35 days and 40 reviews since you last optimized",
  );
  expect(
    sinceOptimized(
      status({ fitted_at: null, days_since: null, reviews_since: 600 }),
    ),
  ).toBe("600 reviews and never optimized");
});

test("a dismissal this browser kept is read once, for the host", () => {
  const entries = new Map<string, string>();
  const original = Object.getOwnPropertyDescriptor(globalThis, "localStorage");
  Object.defineProperty(globalThis, "localStorage", {
    configurable: true,
    value: {
      getItem: (key: string) => entries.get(key) ?? null,
      setItem: (key: string, value: string) => entries.set(key, value),
      removeItem: (key: string) => entries.delete(key),
    },
  });
  try {
    expect(oldDismissal()).toBeNull();
    entries.set(
      OLD_DISMISSED_KEY,
      JSON.stringify({ reviewCount: 2000, day: "2026-11-01" }),
    );
    expect(oldDismissal()).toEqual({ date: "2026-11-01", review_count: 2000 });
    forgetOldDismissal();
    expect(oldDismissal()).toBeNull();
    for (const bad of [
      '{"reviewCount": "2000", "day": "2026-11-01"}',
      '{"reviewCount": 1, "day": "soon"}',
      "not json",
    ]) {
      entries.set(OLD_DISMISSED_KEY, bad);
      expect(oldDismissal()).toBeNull();
    }
  } finally {
    if (original) Object.defineProperty(globalThis, "localStorage", original);
    else Reflect.deleteProperty(globalThis, "localStorage");
  }
});
