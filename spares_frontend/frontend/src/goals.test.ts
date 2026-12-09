import { describe, expect, test } from "bun:test";

import { addDays, burndownPoints, formatMinutes, renderGoalNotes, reviewQueryPath } from "./goals";
import type { GoalPartStatus, GoalStatus } from "./types/spares";

describe("formatMinutes", () => {
  test("reads as hours and minutes", () => {
    expect(formatMinutes(0.2)).toBe("0 min");
    expect(formatMinutes(25.4)).toBe("25 min");
    expect(formatMinutes(120)).toBe("2 h");
    expect(formatMinutes(130)).toBe("2 h 10 min");
  });
});

describe("reviewQueryPath", () => {
  test("escapes the query and starts the review", () => {
    const query = '(tag="probability:grad" or tag=spdes) (tag="spdes:reading-course:chapter-3")';
    const path = reviewQueryPath(query);
    expect(path.endsWith("&start")).toBe(true);
    const params = new URL(path, "http://app.test").searchParams;
    expect(params.get("query")).toBe(query);
    expect(params.has("start")).toBe(true);
    expect(reviewQueryPath("a & b=c")).toBe("/review?query=a%20%26%20b%3Dc&start");
  });
});

describe("renderGoalNotes", () => {
  test("renders Markdown, but HTML in it as text, and links only to the web", () => {
    const html = renderGoalNotes(
      "**Daily:** the exam first\n\n<script>alert(1)</script>\n\n[ok](https://a.test) [bad](javascript:alert(1))",
    );
    expect(html).toContain("<strong>Daily:</strong>");
    expect(html).not.toContain("<script>");
    expect(html).toContain("&lt;script&gt;");
    expect(html).toContain('<a href="https://a.test"');
    expect(html).not.toContain("javascript:");
  });
});

describe("burndownPoints", () => {
  const week = (start: string, newLeft: number) => ({
    start,
    learned: 0,
    reviews: 0,
    minutes: 0,
    new_left: newLeft,
  });
  const part = {
    name: "exam",
    new: 100,
    weeks: [week("2026-11-26", 120), week("2026-12-03", 100)],
    projected_weeks: [
      { date: "2026-12-10", new_left: [100, 100] },
      { date: "2026-12-17", new_left: [60, 70] },
      { date: "2026-12-30", new_left: [0, 0] },
    ],
    milestones: [
      {
        date: "2026-12-20",
        new_left: 50,
        days_left: 10,
        new_per_day_needed: 5,
        on_track: false,
        new_on_day: null,
        met: null,
        projected_new_left: [40, 45],
        note: "Re-optimize",
      },
    ],
  } as unknown as GoalPartStatus;
  const goal = { learned_by: "2026-12-30", parts: [part] } as unknown as GoalStatus;

  test("so far, then projected, against what the milestones need", () => {
    const points = burndownPoints(goal, part);
    expect(points.map((p) => p.date)).toEqual([
      "2026-12-03",
      "2026-12-10",
      "2026-12-17",
      "2026-12-20",
      "2026-12-30",
    ]);
    expect(points.map((p) => p.soFar)).toEqual([120, 100, null, null, null]);
    expect(points.map((p) => p.projected)).toEqual([null, [100, 100], [60, 70], [40, 45], [0, 0]]);
    // From 100 now to 50 on Dec 20 (10 days), then to 0 on Dec 30
    expect(points.map((p) => p.needed)).toEqual([null, 100, 65, 50, 0]);
    expect(points[3].milestone).toEqual({ newLeft: 50, note: "Re-optimize" });
  });

  test("dates step by days across months", () => {
    expect(addDays("2026-12-28", 7)).toBe("2027-01-04");
  });
});
