import { useState } from "react";
import { simulateWorkload } from "../api/client";
import { useAuth } from "../hooks/useAuth";
import type {
  SimulateWorkloadResponse,
  WorkloadScenario,
} from "../types/spares";
import { errorMessage } from "../utils";

type Metric = "reviews_per_day" | "minutes_per_day" | "cards_known";

const SERIES_COLORS = [
  "var(--tone-blue-fg)",
  "var(--tone-green-fg)",
  "var(--tone-orange-fg)",
  "var(--tone-purple-fg)",
  "var(--tone-teal-fg)",
  "var(--tone-red-fg)",
];

const th: React.CSSProperties = {
  textAlign: "left",
  padding: "4px 10px 4px 0",
  borderBottom: "1px solid var(--border)",
  fontWeight: 600,
  whiteSpace: "nowrap",
};

const td: React.CSSProperties = {
  padding: "4px 10px 4px 0",
  borderBottom: "1px solid var(--border-subtle)",
  whiteSpace: "nowrap",
};

const numeric: React.CSSProperties = {
  ...td,
  textAlign: "right",
  fontVariantNumeric: "tabular-nums",
};

function parseRetentions(raw: string): number[] | null {
  const parts = raw
    .split(/[,\s]+/)
    .map((s) => s.trim())
    .filter(Boolean);
  if (parts.length === 0) return null;
  const values: number[] = [];
  for (const part of parts) {
    const cleaned = part.endsWith("%") ? part.slice(0, -1) : part;
    const n = Number(cleaned);
    if (!Number.isFinite(n)) return null;
    const r = part.endsWith("%") || n > 1 ? n / 100 : n;
    if (r < 0.7 || r > 0.99) return null;
    values.push(Math.round(r * 1000) / 1000);
  }
  return values;
}

function metricValue(
  scenario: WorkloadScenario,
  index: number,
  metric: Metric,
): number {
  const point = scenario.series[index];
  if (!point) return 0;
  return point[metric];
}

function metricLabel(metric: Metric): string {
  switch (metric) {
    case "reviews_per_day":
      return "Reviews / day";
    case "minutes_per_day":
      return "Minutes / day";
    case "cards_known":
      return "Cards known";
  }
}

function WorkloadChart({
  scenarios,
  days,
  metric,
}: {
  scenarios: WorkloadScenario[];
  days: number;
  metric: Metric;
}) {
  const [hoverIdx, setHoverIdx] = useState<number | null>(null);
  const firstSeries = scenarios[0]?.series ?? [];
  if (firstSeries.length === 0) return null;

  const width = 640;
  const height = 210;
  const padLeft = 48;
  const padRight = 14;
  const padTop = 14;
  const padBottom = 28;
  const plotW = width - padLeft - padRight;
  const plotH = height - padTop - padBottom;

  let maxVal = 0;
  for (const s of scenarios) {
    for (const p of s.series) {
      if (p[metric] > maxVal) maxVal = p[metric];
    }
  }
  const yMax = maxVal > 0 ? maxVal * 1.1 : 1;
  const xFor = (day: number) => padLeft + (days > 0 ? (day / days) * plotW : 0);
  const yFor = (val: number) => padTop + plotH - (val / yMax) * plotH;

  const yTicks = [0, 0.5, 1].map((f) => ({
    val: yMax * f,
    y: yFor(yMax * f),
  }));
  const xTicks = [0, 0.25, 0.5, 0.75, 1].map((f) => Math.round(days * f));

  const formatY = (v: number) =>
    metric === "cards_known"
      ? Math.round(v).toLocaleString()
      : v >= 10
        ? Math.round(v).toString()
        : v.toFixed(1);

  return (
    <div style={{ marginTop: 12 }}>
      <div
        style={{
          display: "flex",
          gap: 12,
          flexWrap: "wrap",
          fontSize: 12,
          marginBottom: 4,
          color: "var(--text-secondary)",
        }}
      >
        {scenarios.map((s, idx) => (
          <span
            key={s.desired_retention}
            style={{ display: "inline-flex", alignItems: "center", gap: 5 }}
          >
            <span
              style={{
                width: 12,
                height: 3,
                borderRadius: 2,
                background: SERIES_COLORS[idx % SERIES_COLORS.length],
                display: "inline-block",
              }}
            />
            {Math.round(s.desired_retention * 100)}%
          </span>
        ))}
        {hoverIdx !== null && firstSeries[hoverIdx] && (
          <span style={{ marginLeft: "auto" }}>
            Day {firstSeries[hoverIdx].day}:{" "}
            {scenarios
              .map(
                (s) =>
                  `${Math.round(s.desired_retention * 100)}%: ${formatY(metricValue(s, hoverIdx, metric))}`,
              )
              .join(" · ")}
          </span>
        )}
      </div>
      <svg
        viewBox={`0 0 ${width} ${height}`}
        role="img"
        aria-label={`Simulated ${metricLabel(metric)} over ${days} days`}
        style={{
          width: "100%",
          maxWidth: width,
          height: "auto",
          display: "block",
        }}
        onMouseLeave={() => setHoverIdx(null)}
        onMouseMove={(e) => {
          const rect = e.currentTarget.getBoundingClientRect();
          const relX = ((e.clientX - rect.left) / rect.width) * width;
          const frac = Math.min(1, Math.max(0, (relX - padLeft) / plotW));
          const idx = Math.min(
            firstSeries.length - 1,
            Math.max(0, Math.round(frac * (firstSeries.length - 1))),
          );
          setHoverIdx(idx);
        }}
      >
        {yTicks.map((t, i) => (
          <g key={i}>
            <line
              x1={padLeft}
              x2={width - padRight}
              y1={t.y}
              y2={t.y}
              stroke="var(--border-subtle)"
              strokeDasharray={i === 0 ? undefined : "3 3"}
            />
            <text
              x={padLeft - 6}
              y={t.y + 4}
              textAnchor="end"
              fontSize={11}
              fill="var(--text-muted)"
            >
              {formatY(t.val)}
            </text>
          </g>
        ))}
        {xTicks.map((d, i) => (
          <text
            key={i}
            x={xFor(d)}
            y={height - 6}
            textAnchor="middle"
            fontSize={11}
            fill="var(--text-muted)"
          >
            {d === 0 ? "Today" : `Day ${d}`}
          </text>
        ))}
        {scenarios.map((s, idx) => {
          const points = s.series
            .map(
              (p) => `${xFor(p.day).toFixed(1)},${yFor(p[metric]).toFixed(1)}`,
            )
            .join(" ");
          return (
            <polyline
              key={s.desired_retention}
              fill="none"
              stroke={SERIES_COLORS[idx % SERIES_COLORS.length]}
              strokeWidth={2}
              points={points}
            />
          );
        })}
        {hoverIdx !== null && firstSeries[hoverIdx] && (
          <line
            x1={xFor(firstSeries[hoverIdx].day)}
            x2={xFor(firstSeries[hoverIdx].day)}
            y1={padTop}
            y2={padTop + plotH}
            stroke="var(--text-muted)"
            strokeWidth={1}
            strokeDasharray="2 2"
          />
        )}
      </svg>
    </div>
  );
}

export default function WorkloadSimulator({ enabled }: { enabled: boolean }) {
  const { credentials } = useAuth();
  const [retentionsText, setRetentionsText] = useState("0.85, 0.90, 0.95");
  const [days, setDays] = useState(365);
  const [preset, setPreset] = useState("");
  const [perPreset, setPerPreset] = useState(false);
  const [newPerDay, setNewPerDay] = useState("0");
  const [plainFsrs, setPlainFsrs] = useState(false);
  const [metric, setMetric] = useState<Metric>("reviews_per_day");
  const [running, setRunning] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [result, setResult] = useState<SimulateWorkloadResponse | null>(null);

  if (credentials && credentials.schedulerName !== "fsrs") return null;

  async function runSimulation(e: React.FormEvent) {
    e.preventDefault();
    if (!credentials) return;
    const retentions = parseRetentions(retentionsText);
    if (!retentions) {
      setError(
        "Enter comma-separated retentions between 0.70 and 0.99 (e.g. 0.85, 0.90, 0.95).",
      );
      return;
    }
    const parsedNew = Number(newPerDay.trim() || "0");
    if (!Number.isInteger(parsedNew) || parsedNew < 0 || parsedNew > 1000) {
      setError("New cards per day must be an integer between 0 and 1000.");
      return;
    }
    setRunning(true);
    setError(null);
    try {
      const tz = Intl.DateTimeFormat().resolvedOptions().timeZone;
      const res = await simulateWorkload(credentials.schedulerName, {
        retentions,
        days,
        preset: preset || null,
        per_preset: perPreset,
        new_cards_per_day: parsedNew > 0 ? parsedNew : null,
        include_plain_fsrs: plainFsrs,
        tz,
      });
      setResult(res);
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setRunning(false);
    }
  }

  return (
    <div
      style={{
        marginTop: 18,
        paddingTop: 14,
        borderTop: "1px solid var(--border-subtle)",
      }}
    >
      <h4 style={{ margin: "0 0 6px" }}>Workload simulator</h4>
      <p
        style={{ margin: "0 0 10px", fontSize: 13, color: "var(--text-muted)" }}
      >
        Simulate your collection forward using your FSRS parameters, daily
        limits, load balancing, linked-note gating, and empirical review
        durations.
      </p>
      <form
        onSubmit={runSimulation}
        style={{
          display: "flex",
          flexWrap: "wrap",
          gap: "8px 12px",
          alignItems: "flex-end",
          fontSize: 13,
        }}
      >
        <label style={{ display: "flex", flexDirection: "column", gap: 3 }}>
          <span>Retentions</span>
          <input
            type="text"
            value={retentionsText}
            onChange={(e) => setRetentionsText(e.target.value)}
            style={{ width: 150 }}
            disabled={!enabled || running}
          />
        </label>
        <label style={{ display: "flex", flexDirection: "column", gap: 3 }}>
          <span>Horizon</span>
          <select
            value={days}
            onChange={(e) => setDays(Number(e.target.value))}
            disabled={!enabled || running}
          >
            <option value={90}>90 days</option>
            <option value={180}>180 days</option>
            <option value={365}>1 year</option>
            <option value={730}>2 years</option>
          </select>
        </label>
        <label style={{ display: "flex", flexDirection: "column", gap: 3 }}>
          <span>Added / day</span>
          <input
            type="number"
            min={0}
            max={1000}
            value={newPerDay}
            onChange={(e) => setNewPerDay(e.target.value)}
            style={{ width: 76 }}
            disabled={!enabled || running}
            title="Extra synthetic new cards added per day on top of existing new cards"
          />
        </label>
        {result && result.presets.length > 0 && (
          <label style={{ display: "flex", flexDirection: "column", gap: 3 }}>
            <span>Preset</span>
            <select
              value={preset}
              onChange={(e) => setPreset(e.target.value)}
              disabled={!enabled || running}
            >
              <option value="">All cards</option>
              {result.presets.map((p) => (
                <option key={p} value={p}>
                  {p}
                </option>
              ))}
            </select>
          </label>
        )}
        <label
          style={{
            display: "inline-flex",
            alignItems: "center",
            gap: 4,
            paddingBottom: 6,
          }}
        >
          <input
            type="checkbox"
            checked={perPreset}
            onChange={(e) => setPerPreset(e.target.checked)}
            disabled={!enabled || running}
          />
          Per preset
        </label>
        <label
          style={{
            display: "inline-flex",
            alignItems: "center",
            gap: 4,
            paddingBottom: 6,
          }}
        >
          <input
            type="checkbox"
            checked={plainFsrs}
            onChange={(e) => setPlainFsrs(e.target.checked)}
            disabled={!enabled || running}
          />
          Compare plain FSRS
        </label>
        <button
          type="submit"
          disabled={!enabled || running}
          className="touch-target-small"
        >
          {running ? "Simulating…" : "Run simulation"}
        </button>
      </form>

      {error && (
        <p
          role="alert"
          style={{ color: "var(--error)", fontSize: 13, marginTop: 8 }}
        >
          {error}
        </p>
      )}

      {result && (
        <div style={{ marginTop: 12 }}>
          <p
            style={{
              margin: "0 0 8px",
              fontSize: 12,
              color: "var(--text-muted)",
            }}
          >
            Simulated {result.days} days on{" "}
            {result.existing_cards.toLocaleString()} cards (
            {result.existing_new_cards.toLocaleString()} new
            {result.new_cards_per_day > 0
              ? ` + ${result.new_cards_per_day}/day added`
              : ""}
            ).
          </p>
          <div style={{ overflowX: "auto" }}>
            <table style={{ borderCollapse: "collapse", fontSize: 13 }}>
              <thead>
                <tr>
                  <th style={th}>Retention</th>
                  <th style={th}>Reviews / day</th>
                  <th style={th}>Minutes / day</th>
                  <th style={th}>Peak / day</th>
                  <th style={th}>Cards known</th>
                  {result.scenarios.some((s) => s.plain_fsrs) && (
                    <>
                      <th style={th}>Plain FSRS rev/d</th>
                      <th style={th}>Plain FSRS known</th>
                    </>
                  )}
                </tr>
              </thead>
              <tbody>
                {result.scenarios.map((s) => (
                  <tr key={s.desired_retention}>
                    <td style={td}>{Math.round(s.desired_retention * 100)}%</td>
                    <td style={numeric}>{s.avg_reviews_per_day.toFixed(1)}</td>
                    <td style={numeric}>{s.avg_minutes_per_day.toFixed(1)}</td>
                    <td style={numeric}>
                      {s.peak_reviews_per_day.toLocaleString()}
                    </td>
                    <td style={numeric}>
                      {Math.round(s.cards_known_at_end).toLocaleString()}
                    </td>
                    {result.scenarios.some((sc) => sc.plain_fsrs) && (
                      <>
                        <td style={numeric}>
                          {s.plain_fsrs
                            ? s.plain_fsrs.avg_reviews_per_day.toFixed(1)
                            : "—"}
                        </td>
                        <td style={numeric}>
                          {s.plain_fsrs
                            ? Math.round(
                                s.plain_fsrs.cards_known_at_end,
                              ).toLocaleString()
                            : "—"}
                        </td>
                      </>
                    )}
                  </tr>
                ))}
              </tbody>
            </table>
          </div>

          {result.scenarios.some((s) => (s.by_preset?.length ?? 0) > 0) && (
            <details style={{ marginTop: 8, fontSize: 13 }}>
              <summary style={{ cursor: "pointer" }}>
                Per-preset breakdown
              </summary>
              <div style={{ overflowX: "auto", marginTop: 6 }}>
                <table style={{ borderCollapse: "collapse", fontSize: 12 }}>
                  <thead>
                    <tr>
                      <th style={th}>Retention</th>
                      <th style={th}>Preset</th>
                      <th style={th}>Reviews / day</th>
                      <th style={th}>Minutes / day</th>
                      <th style={th}>Cards known</th>
                      <th style={th}>New studied</th>
                    </tr>
                  </thead>
                  <tbody>
                    {result.scenarios.flatMap((s) =>
                      (s.by_preset ?? []).map((p) => (
                        <tr
                          key={`${s.desired_retention}-${p.preset ?? "default"}`}
                        >
                          <td style={td}>
                            {Math.round(s.desired_retention * 100)}%
                          </td>
                          <td style={td}>{p.preset ?? "(default)"}</td>
                          <td style={numeric}>
                            {p.avg_reviews_per_day.toFixed(1)}
                          </td>
                          <td style={numeric}>
                            {p.avg_minutes_per_day.toFixed(1)}
                          </td>
                          <td style={numeric}>
                            {Math.round(p.cards_known_at_end).toLocaleString()}
                          </td>
                          <td style={numeric}>
                            {p.new_cards_introduced.toLocaleString()}
                          </td>
                        </tr>
                      )),
                    )}
                  </tbody>
                </table>
              </div>
            </details>
          )}

          <div style={{ display: "flex", gap: 6, marginTop: 10 }}>
            {(
              ["reviews_per_day", "minutes_per_day", "cards_known"] as Metric[]
            ).map((m) => (
              <button
                key={m}
                type="button"
                className="button-small"
                aria-pressed={metric === m}
                onClick={() => setMetric(m)}
                style={
                  metric === m
                    ? { fontWeight: 600, borderColor: "var(--accent)" }
                    : undefined
                }
              >
                {metricLabel(m)}
              </button>
            ))}
          </div>
          <WorkloadChart
            scenarios={result.scenarios}
            days={result.days}
            metric={metric}
          />
        </div>
      )}
    </div>
  );
}
