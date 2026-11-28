/** When to suggest optimizing the scheduler's parameters, for `components/OptimizeNudge.tsx`. */
import type { OptimizeStatusResponse } from "./types/spares";

/** Where the web app kept a dismissal before the host did. Read once, sent to the host, and
    removed (`oldDismissal`). */
export const OLD_DISMISSED_KEY = "spares_optimize_nudge_dismissed";

/** A dismissal this browser kept before the host did, as the host's dismiss takes it, if there is
    one. The host keeps the later of it and its own, and applies its rule to it, so an expired one
    changes nothing. */
export function oldDismissal(): { date: string; review_count: number } | null {
  try {
    const value: unknown = JSON.parse(
      localStorage.getItem(OLD_DISMISSED_KEY) ?? "null",
    );
    if (typeof value !== "object" || value === null) return null;
    const { reviewCount, day } = value as {
      reviewCount?: unknown;
      day?: unknown;
    };
    return typeof reviewCount === "number" &&
      typeof day === "string" &&
      /^\d{4}-\d{2}-\d{2}$/.test(day)
      ? { date: day, review_count: reviewCount }
      : null;
  } catch {
    return null;
  }
}

export function forgetOldDismissal() {
  try {
    localStorage.removeItem(OLD_DISMISSED_KEY);
  } catch {
    // Read again next time
  }
}

/** What has passed since the parameters were fitted, e.g. "512 reviews since you last optimized". */
export function sinceOptimized(status: OptimizeStatusResponse): string {
  const reviews = `${status.reviews_since.toLocaleString()} review${status.reviews_since === 1 ? "" : "s"}`;
  if (status.fitted_at === null) return `${reviews} and never optimized`;
  if (
    status.reviews_since >= status.after_reviews ||
    status.days_since === null
  )
    return `${reviews} since you last optimized`;
  return `${status.days_since} days and ${reviews} since you last optimized`;
}
