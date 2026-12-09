/**
 * Goals of the settings (`[goals.<name>]`): links to review one or one of its parts, its notes, and
 * the points of its burndown chart.
 */

import { Marked } from "marked";

import type { GoalPartStatus, GoalStatus } from "./types/spares";

/** `minutes` as "2 h 10 min" or "25 min". */
export function formatMinutes(minutes: number): string {
  const total = Math.round(Math.max(0, minutes));
  const hours = Math.floor(total / 60);
  const rest = total % 60;
  if (hours === 0) return `${rest} min`;
  return rest === 0 ? `${hours} h` : `${hours} h ${rest} min`;
}

/** The Review page path that starts a review of the cards due today that `query` finds. */
export function reviewQueryPath(query: string): string {
  return `/review?query=${encodeURIComponent(query)}&start`;
}

const escapeHtml = (text: string) =>
  text.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");

/** Markdown of the settings, which sync: HTML in it shows as text, and links go only to the web. */
const notesMarked = new Marked({
  renderer: {
    html({ text }) {
      return escapeHtml(text);
    },
    link({ href, title, tokens }) {
      const text = this.parser.parseInline(tokens);
      if (!/^(https?:|mailto:)/i.test(href)) return text;
      return (
        `<a href="${escapeHtml(href)}"${title ? ` title="${escapeHtml(title)}"` : ""}`
        + ` target="_blank" rel="noreferrer">${text}</a>`
      );
    },
    image({ text }) {
      return escapeHtml(text);
    },
  },
});

/** A goal's `notes`, Markdown, as HTML safe to show. */
export function renderGoalNotes(markdown: string): string {
  return notesMarked.parse(markdown, { async: false });
}

/** `YYYY-MM-DD` `days` later. */
export function addDays(day: string, days: number): string {
  const date = new Date(`${day}T00:00:00Z`);
  date.setUTCDate(date.getUTCDate() + days);
  return date.toISOString().slice(0, 10);
}

/** Days from `from` to `to`, both `YYYY-MM-DD`. */
export function daysFrom(from: string, to: string): number {
  return Math.round((Date.parse(`${to}T00:00:00Z`) - Date.parse(`${from}T00:00:00Z`)) / 86_400_000);
}

/** One day of a goal's burndown: the new cards left when it starts. */
export interface BurndownPoint {
  /** `YYYY-MM-DD` */
  date: string;
  /** So far, at the end of a past week (the last one ends now) */
  soFar: number | null;
  /** As the projection has it at today's limits: fewest and most of its runs */
  projected: [number, number] | null;
  /** What the milestones and `learned_by` ask for, straight from now to each in turn */
  needed: number | null;
  /** The milestone due that day, if one is */
  milestone: { newLeft: number; note: string | null } | null;
}

/**
 * The burndown of `part` of `goal`: new cards left so far, week by week, then projected from now
 * to `learned_by`, against a line from now through each milestone still to come to none left.
 */
export function burndownPoints(goal: GoalStatus, part: GoalPartStatus): BurndownPoint[] {
  const points = new Map<string, BurndownPoint>();
  const at = (date: string) => {
    let point = points.get(date);
    if (!point) {
      point = { date, soFar: null, projected: null, needed: null, milestone: null };
      points.set(date, point);
    }
    return point;
  };
  for (const week of part.weeks) at(addDays(week.start, 7)).soFar = week.new_left;
  for (const week of part.projected_weeks) at(week.date).projected = week.new_left;
  // The last week ends now, when the projection and the needed line start.
  const now = part.weeks.length > 0 ? addDays(part.weeks[part.weeks.length - 1].start, 7) : null;
  const targets: [string, number][] = now ? [[now, part.new]] : [];
  for (const milestone of part.milestones) {
    if (milestone.new_on_day !== null) {
      at(milestone.date).milestone = { newLeft: milestone.new_left, note: milestone.note };
      continue;
    }
    const point = at(milestone.date);
    point.milestone = { newLeft: milestone.new_left, note: milestone.note };
    point.projected ??= milestone.projected_new_left;
    targets.push([milestone.date, Math.min(milestone.new_left, part.new)]);
  }
  if (now && goal.learned_by > now) {
    targets.push([goal.learned_by, 0]);
    at(goal.learned_by);
  }
  const sorted = [...points.values()].sort((a, b) => (a.date < b.date ? -1 : 1));
  for (const point of sorted) {
    for (let i = 1; i < targets.length; i++) {
      const [fromDate, fromValue] = targets[i - 1];
      const [toDate, toValue] = targets[i];
      if (point.date < fromDate || point.date > toDate) continue;
      const span = daysFrom(fromDate, toDate);
      const share = span === 0 ? 1 : daysFrom(fromDate, point.date) / span;
      point.needed = Math.round(fromValue + (toValue - fromValue) * share);
      break;
    }
  }
  return sorted;
}
