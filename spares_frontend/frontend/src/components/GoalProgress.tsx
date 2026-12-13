import { Fragment, useEffect, useState } from "react";
import { Link } from "react-router-dom";

import { getGoalStatus } from "../api/client";
import { renderGoalNotes } from "../goals";
import type { GoalMilestoneStatus, GoalStatus } from "../types/spares";
import GoalBurndown from "./charts/GoalBurndown";

/** Whether the panel is folded away on this device, as the user last left it. */
const HIDDEN_KEY = "spares_goal_progress_hidden";

/** `YYYY-MM-DD` as "Jan 7". */
function shortDay(day: string): string {
  return new Date(`${day}T00:00:00Z`).toLocaleDateString(undefined, {
    month: "short",
    day: "numeric",
    timeZone: "UTC",
  });
}

/** How close a milestone is when its note, what to do on the day, shows here */
const NOTE_DAYS = 7;

const muted: React.CSSProperties = {
  color: "var(--text-secondary)",
  fontSize: 13,
  margin: 0,
};

/**
 * How the goals of the settings still to come are going, under the Review page's heatmap: the new
 * cards left, today's, the pace and the cards stuck in learning as labelled numbers, a table of the
 * milestones and the date to learn all by with the pace each needs, and the burndown of new cards
 * left. It loads after the page, since working it out takes a moment, and shows nothing if it can't.
 */
export default function GoalProgress() {
  const [goals, setGoals] = useState<GoalStatus[] | null>(null);
  const [hidden, setHidden] = useState(() => localStorage.getItem(HIDDEN_KEY) === "true");

  useEffect(() => {
    let cancelled = false;
    getGoalStatus()
      .then((statuses) => {
        if (!cancelled) setGoals(statuses.filter((goal) => goal.days_to_date > 0));
      })
      .catch(() => {
        if (!cancelled) setGoals([]);
      });
    return () => {
      cancelled = true;
    };
  }, []);

  if (!goals || goals.length === 0) return null;
  const toggle = () => {
    setHidden((h) => {
      localStorage.setItem(HIDDEN_KEY, String(!h));
      return !h;
    });
  };
  return (
    <section
      aria-label="Goals"
      className="goal-progress"
    >
      <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
        <h2 style={{ fontSize: 14, fontWeight: 600, margin: 0 }}>Goals</h2>
        <Link
          to="/statistics"
          style={{ fontSize: 12, color: "var(--text-secondary)" }}
        >
          Details
        </Link>
        <button
          onClick={toggle}
          aria-expanded={!hidden}
          style={{ marginLeft: "auto", padding: "2px 10px", fontSize: 12 }}
          title={hidden ? "Show how the goals are going" : "Fold the goals away on this device"}
        >
          {hidden ? "Show" : "Hide"}
        </button>
      </div>
      {hidden ? (
        <p style={{ ...muted, marginTop: 4 }}>
          {goals.map((goal) => `${goal.name}: ${goal.parts[0]?.new ?? 0} new left`).join(" · ")}
        </p>
      ) : (
        goals.map((goal) => (
          <GoalCard
            key={goal.name}
            goal={goal}
          />
        ))
      )}
    </section>
  );
}

function GoalCard({ goal }: { goal: GoalStatus }) {
  const whole = goal.parts[0];
  if (!whole) return null;
  const limit = goal.presets.reduce((sum, preset) => sum + preset.new_limit, 0);
  const pace = whole.learned_recently / 14;
  const targets = goalTargets(goal, whole.milestones);
  // The steady pace that meets every target still to come
  const rates = targets.map((t) => t.needed).filter((rate): rate is number => rate !== null);
  const needed = rates.length > 0 ? Math.max(...rates) : null;
  const readOnly = whole.read_only ?? 0;
  return (
    <div className="goal-card">
      <div className="goal-card-text">
        <div className="goal-card-title">
          <strong>{goal.name}</strong>
          <span title={`${goal.days_to_date} days to go`}>
            {shortDay(goal.date)} · {goal.days_to_date}d
          </span>
        </div>
        <div className="goal-tiles">
          <GoalTile
            label="New left"
            title="New cards still to learn"
          >
            {whole.new}
            {readOnly > 0 && (
              <small title="Cards of a read-only preset: seen now and then, not learned, so left out of the new cards and the pace">
                {" "}
                +{readOnly} read
              </small>
            )}
          </GoalTile>
          <GoalTile
            label="Today"
            title={
              limit > 0 ? "New cards learned today / today's new limits" : "New cards learned today"
            }
          >
            {whole.learned_today}
            {limit > 0 && <small> / {limit}</small>}
          </GoalTile>
          <GoalTile
            label="Pace"
            title={
              needed === null
                ? "New cards learned a day, over the last 14 days"
                : `New cards learned a day, over the last 14 days; every target needs ${needed.toFixed(1)}/day`
            }
            bad={needed !== null && pace < needed}
          >
            {pace.toFixed(1)}
            <small>/day</small>
          </GoalTile>
          {whole.stale_learning > 0 && (
            <GoalTile
              label="Stuck"
              title="Cards left in their learning steps for a week or more. They fade fastest, and hold back the notes that build on theirs: clear them first."
            >
              {whole.stale_learning}
            </GoalTile>
          )}
        </div>
        {targets.length > 0 && (
          <table className="goal-targets">
            <thead>
              <tr>
                <th>Target</th>
                <th>Days</th>
                <th title="The most cards that should still be new then">New left</th>
                <th title="New cards a day that reach it in time; red when the last 14 days' pace doesn't">
                  Need/day
                </th>
                <th title="New cards left then with today's settings">Projected</th>
              </tr>
            </thead>
            <tbody>
              {targets.map((t) => (
                <Fragment key={t.label}>
                  <tr>
                    <td>{t.label}</td>
                    <td>{t.days}</td>
                    <td>{t.newLeft === 0 ? 0 : `≤ ${t.newLeft}`}</td>
                    <td
                      className={t.behind ? "goal-behind" : undefined}
                      title={
                        t.behind
                          ? "Behind: the last 14 days' pace doesn't reach it in time"
                          : undefined
                      }
                    >
                      {t.needed === null ? "–" : t.needed.toFixed(1)}
                    </td>
                    <td>{t.projected ?? "–"}</td>
                  </tr>
                  {t.note && (
                    <tr className="goal-target-note">
                      <td colSpan={5}>then: {t.note}</td>
                    </tr>
                  )}
                </Fragment>
              ))}
            </tbody>
          </table>
        )}
        {goal.notes && <GoalNotes notes={goal.notes} />}
      </div>
      {whole.new > 0 && (
        <div className="goal-card-chart">
          <GoalBurndown
            goal={goal}
            height={70}
            compact
            background="var(--surface)"
          />
        </div>
      )}
    </div>
  );
}

/** A labelled number of a goal card, red when `bad`. */
function GoalTile({
  label,
  title,
  bad,
  children,
}: {
  label: string;
  title: string;
  bad?: boolean;
  children: React.ReactNode;
}) {
  return (
    <div
      className="goal-tile"
      title={title}
    >
      <span className="goal-tile-label">{label}</span>
      <span className={bad ? "goal-tile-value goal-behind" : "goal-tile-value"}>{children}</span>
    </div>
  );
}

/** A row of a goal card's table: a milestone still to come, or learning the rest by `learned_by` */
interface GoalTarget {
  label: string;
  days: number;
  newLeft: number;
  needed: number | null;
  /** The new cards left then with today's settings, as "986" or "950–1020" */
  projected: string | null;
  behind: boolean;
  /** What to do on the day, once it is near */
  note: string | null;
}

/** `[low, high]` as "low" or "low–high". */
function range([low, high]: [number, number]): string {
  return low === high ? String(low) : `${low}–${high}`;
}

/** A goal's milestones still to come and its `learned_by`, as the rows of its card's table. */
function goalTargets(goal: GoalStatus, milestones: GoalMilestoneStatus[]): GoalTarget[] {
  const whole = goal.parts[0];
  const targets: GoalTarget[] = milestones
    .filter((m) => m.new_on_day === null)
    .map((m) => ({
      label: shortDay(m.date),
      days: m.days_left,
      newLeft: m.new_left,
      needed: m.new_per_day_needed,
      projected: m.projected_new_left ? range(m.projected_new_left) : null,
      behind: m.on_track === false,
      note: m.note && m.days_left <= NOTE_DAYS ? m.note : null,
    }));
  if (whole && whole.new_per_day_needed !== null) {
    const atLearnedBy = whole.projected_weeks.find((week) => week.date === goal.learned_by);
    targets.push({
      label: `All by ${shortDay(goal.learned_by)}`,
      days: goal.days_to_learned_by,
      newLeft: 0,
      needed: whole.new_per_day_needed,
      projected: atLearnedBy ? range(atLearnedBy.new_left) : null,
      behind:
        whole.new > 0
        && (whole.projected_learned_by === null || whole.projected_learned_by > goal.learned_by),
      note: null,
    });
  }
  return targets;
}

/** A goal's plan, its `notes`, folded until opened. */
export function GoalNotes({ notes }: { notes: string }) {
  return (
    <details style={{ marginTop: 6 }}>
      <summary
        style={{
          cursor: "pointer",
          fontSize: 13,
          color: "var(--text-secondary)",
        }}
      >
        Plan
      </summary>
      <div
        className="goal-notes"
        // Rendered with its HTML escaped and links only to the web (see `renderGoalNotes`)
        dangerouslySetInnerHTML={{ __html: renderGoalNotes(notes) }}
      />
    </details>
  );
}
