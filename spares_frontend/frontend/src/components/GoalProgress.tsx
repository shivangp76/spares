import { useEffect, useState } from "react";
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

const muted: React.CSSProperties = { color: "var(--text-secondary)", fontSize: 13, margin: 0 };

/**
 * How the goals of the settings still to come are going, under the Review page's heatmap: today's
 * new cards, the next milestone and the pace it needs, and the burndown of new cards left. It
 * loads after the page, since working it out takes a moment, and shows nothing if it can't.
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
  const next: GoalMilestoneStatus | undefined = whole.milestones.find((m) => m.new_on_day === null);
  const limit = goal.presets.reduce((sum, preset) => sum + preset.new_limit, 0);
  const pace = whole.learned_recently / 14;
  const projected = next?.projected_new_left;
  // The steady pace that meets every milestone still to come and learns the rest by `learned_by`
  const rates = [
    whole.new_per_day_needed,
    ...whole.milestones.map((m) => m.new_per_day_needed),
  ].filter((rate): rate is number => rate !== null);
  const needed = rates.length > 0 ? Math.max(...rates) : null;
  return (
    <div className="goal-card">
      <div className="goal-card-text">
        <p style={{ margin: 0, fontSize: 14 }}>
          <strong>{goal.name}</strong>{" "}
          <span style={{ color: "var(--text-secondary)" }}>
            · {shortDay(goal.date)} ({goal.days_to_date} days) · {whole.new} new left
            {(whole.read_only ?? 0) > 0 && (
              <span title="Cards of a read-only preset: seen now and then, not learned, so left out of the new cards and the pace">
                {" "}
                (+ {whole.read_only} read-only)
              </span>
            )}
          </span>
        </p>
        <p style={muted}>
          Today: <strong style={{ color: "var(--text)" }}>{whole.learned_today}</strong> new learned
          {limit > 0 && ` of up to ${limit}`}
          {whole.stale_learning > 0 && (
            <span title="Cards left in their learning steps for a week or more. They fade fastest, and hold back the notes that build on theirs: clear them first.">
              {" "}
              · {whole.stale_learning} stuck in learning
            </span>
          )}
        </p>
        {next ? (
          <p style={muted}>
            {shortDay(next.date)} ({next.days_left} days): at most {next.new_left} new · need{" "}
            {(next.new_per_day_needed ?? 0).toFixed(1)}/day, last 14 days {pace.toFixed(1)}/day
            {next.on_track === false && <span style={{ color: "var(--error)" }}> · behind</span>}
            {projected && (
              <>
                {" "}
                · projected{" "}
                {projected[0] === projected[1] ? projected[0] : `${projected[0]}–${projected[1]}`}
              </>
            )}
            {next.note && next.days_left <= NOTE_DAYS && <> · then: {next.note}</>}
          </p>
        ) : null}
        {needed !== null && (
          <p style={muted}>
            {next ? "Every milestone and all" : "All"} learned by {shortDay(goal.learned_by)}: need{" "}
            <strong style={{ color: "var(--text)" }}>{needed.toFixed(1)}</strong>/day
            {limit > 0 && (
              <span style={needed > limit ? { color: "var(--error)" } : undefined}>
                {" "}
                · today's limits {limit}/day
              </span>
            )}
            {!next && <>, last 14 days {pace.toFixed(1)}/day</>}
          </p>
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

/** A goal's plan, its `notes`, folded until opened. */
export function GoalNotes({ notes }: { notes: string }) {
  return (
    <details style={{ marginTop: 6 }}>
      <summary style={{ cursor: "pointer", fontSize: 13, color: "var(--text-secondary)" }}>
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
