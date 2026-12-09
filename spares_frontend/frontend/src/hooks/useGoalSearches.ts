import { useCallback, useEffect, useState } from "react";

import { getGoals } from "../api/client";
import type { GoalSearch } from "../types/spares";

/** The goals of the settings (`[goals.<name>]`) and their parts' searches, to review them with. */
export function useGoalSearches(): GoalSearch[] {
  const [goals, setGoals] = useState<GoalSearch[]>([]);
  useEffect(() => {
    // Offline, or on a server without goals, there are just none to show
    getGoals()
      .then(setGoals)
      .catch(() => {});
  }, []);
  return goals;
}

/**
 * The name of the goal, or `goal / part` of its part, whose search is exactly `query` (ignoring
 * surrounding whitespace), if any.
 */
export function goalNameOf(goals: GoalSearch[], query: string): string | undefined {
  const q = query.trim();
  if (!q) return undefined;
  const goal = goals.find((g) => g.query.trim() === q);
  if (goal) return goal.name;
  for (const g of goals) {
    const part = g.parts.find(([, partQuery]) => partQuery.trim() === q);
    if (part) return `${g.name} / ${part[0]}`;
  }
  return undefined;
}

/** `goalNameOf` for the goals of the settings, to name the recent searches that are a goal's. */
export function useGoalName(): (query: string) => string | undefined {
  const goals = useGoalSearches();
  return useCallback((query: string) => goalNameOf(goals, query), [goals]);
}
