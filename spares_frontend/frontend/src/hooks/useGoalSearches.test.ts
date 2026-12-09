import { describe, expect, test } from "bun:test";

import type { GoalSearch } from "../types/spares";
import { goalNameOf } from "./useGoalSearches";

const goals: GoalSearch[] = [
  {
    name: "analysis",
    query: "tag:analysis",
    parts: [["week1", "tag:analysis tag:week1"]],
  },
];

describe("goalNameOf", () => {
  test("names a goal's search", () => {
    expect(goalNameOf(goals, "tag:analysis")).toBe("analysis");
    expect(goalNameOf(goals, "  tag:analysis ")).toBe("analysis");
  });

  test("names a part's search after its goal", () => {
    expect(goalNameOf(goals, "tag:analysis tag:week1")).toBe("analysis / week1");
  });

  test("leaves other searches unnamed", () => {
    expect(goalNameOf(goals, "tag:analysis tag:week2")).toBeUndefined();
    expect(goalNameOf(goals, "")).toBeUndefined();
  });
});
