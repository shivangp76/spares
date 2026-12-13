import { useEffect, useState } from "react";

import { getCredentials, getSchedulerStates } from "../api/client";
import type { CardState, StateRole } from "../types/spares";

/** The scheduler that rates read-only cards (`read_only` on a preset), with its one rating,
    Seen, whatever the session's scheduler is. */
export const READ_SCHEDULER = "read";

/** The name and role of a card state, as the scheduler logged in with lists it (with FSRS, state
    2 is `Review`), or else as the read scheduler does (its `Read`, of read-only cards, which any
    session can have). Schedulers that share a state id give it the same role, so these do for
    cards of any scheduler. Until the states are fetched, a state is named by its id and has no
    role. */
export function useCardStates(): {
  stateName: (id: number) => string;
  stateRole: (id: number) => StateRole | undefined;
} {
  const own = useSchedulerStates(schedulerName());
  const read = useSchedulerStates(READ_SCHEDULER);
  // The logged-in scheduler's first, so a state both share is found as its
  const states = [...own, ...read];
  const find = (id: number) => states.find((s) => s.id === id);
  return {
    stateName: (id) => find(id)?.name ?? String(id),
    stateRole: (id) => find(id)?.role,
  };
}

/** The states of `name`, or none until they are fetched or if there is no scheduler. */
export function useSchedulerStates(name: string | null): CardState[] {
  const [states, setStates] = useState<CardState[]>([]);
  useEffect(() => {
    if (!name) return;
    let cancelled = false;
    // Without them, states are shown by id
    getSchedulerStates(name).then((s) => {
      if (!cancelled) setStates(s);
    }, console.error);
    return () => {
      cancelled = true;
    };
  }, [name]);
  return states;
}

function schedulerName(): string | null {
  try {
    return getCredentials().schedulerName;
  } catch {
    return null;
  }
}
