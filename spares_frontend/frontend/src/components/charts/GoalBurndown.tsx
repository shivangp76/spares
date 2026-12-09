import { useLayoutEffect, useMemo, useRef, useState } from "react";

import { burndownPoints, daysFrom, type BurndownPoint } from "../../goals";
import type { GoalPartStatus, GoalStatus } from "../../types/spares";
import { niceMax } from "./chartData";

const AXIS_WIDTH = 40;
const LABEL_HEIGHT = 18;
/** Room above the plot for a milestone's label */
const TOP = 14;
/** The least room between the centres of two labels along the bottom */
const MIN_LABEL_GAP = 56;
const tick: React.CSSProperties = { fontSize: 10, fill: "var(--text-muted)" };
const toggle: React.CSSProperties = { padding: "2px 10px", fontSize: 12 };

/** `YYYY-MM-DD` as "Jan 7". */
function shortDay(day: string): string {
  return new Date(`${day}T00:00:00Z`).toLocaleDateString(undefined, {
    month: "short",
    day: "numeric",
    timeZone: "UTC",
  });
}

function range([low, high]: [number, number]): string {
  return low === high ? String(low) : `${low}–${high}`;
}

/** A swatch of a line for the legend: solid, dashed or thin. */
function LineSwatch({ color, dash, width }: { color: string; dash?: string; width: number }) {
  return (
    <svg
      width={18}
      height={8}
      aria-hidden
    >
      <line
        x1={1}
        x2={17}
        y1={4}
        y2={4}
        stroke={color}
        strokeWidth={width}
        strokeDasharray={dash}
        strokeLinecap="round"
      />
    </svg>
  );
}

const SO_FAR = "var(--chart-bar)";
const NEEDED = "var(--chart-line)";

/**
 * How many new cards of a goal's part are left: so far, week by week, then as the projection has
 * them at today's limits (dashed, a band where its runs differ), against what the milestones and
 * `learned_by` need (thin), with a dot at each milestone. Hovering a day shows its numbers, and
 * "Table" shows them all.
 */
export default function GoalBurndown({
  goal,
  part = goal.parts[0],
  height = 140,
  compact = false,
  background = "var(--bg)",
}: {
  goal: GoalStatus;
  part?: GoalPartStatus;
  height?: number;
  /** Short legend labels, for a small panel */
  compact?: boolean;
  /** The colour behind the chart, which labels are outlined in so lines don't run through them */
  background?: string;
}) {
  const containerRef = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(0);
  const [active, setActive] = useState<number | null>(null);
  const [asTable, setAsTable] = useState(false);
  const points = useMemo(() => (part ? burndownPoints(goal, part) : []), [goal, part]);

  useLayoutEffect(() => {
    const el = containerRef.current;
    if (!el) return;
    const observer = new ResizeObserver(() => setWidth(el.clientWidth));
    observer.observe(el);
    setWidth(el.clientWidth);
    return () => observer.disconnect();
  }, [asTable]);

  const title = `${part?.name ?? goal.name}: new cards left`;
  const header = (
    <div
      style={{
        display: "flex",
        justifyContent: "space-between",
        alignItems: "center",
        gap: 8,
        flexWrap: compact ? "nowrap" : "wrap",
        marginBottom: 6,
      }}
    >
      <div
        style={{
          display: "flex",
          gap: 12,
          flexWrap: "wrap",
          fontSize: 12,
          color: "var(--text-secondary)",
        }}
      >
        <span style={{ display: "inline-flex", alignItems: "center", gap: 4 }}>
          <LineSwatch
            color={SO_FAR}
            width={2}
          />
          {compact ? "So far" : "New left so far"}
        </span>
        <span style={{ display: "inline-flex", alignItems: "center", gap: 4 }}>
          <LineSwatch
            color={SO_FAR}
            width={2}
            dash="4 3"
          />
          {compact ? "Projected" : "Projected at today's limits"}
        </span>
        <span style={{ display: "inline-flex", alignItems: "center", gap: 4 }}>
          <LineSwatch
            color={NEEDED}
            width={1.5}
          />
          {compact ? "Needed" : "Needed to stay on target"}
        </span>
      </div>
      <button
        onClick={() => setAsTable((t) => !t)}
        style={toggle}
        aria-pressed={asTable}
        title={asTable ? "Show as a chart" : "Show as a table"}
      >
        {asTable ? "Chart" : "Table"}
      </button>
    </div>
  );

  if (points.length === 0) return null;

  if (asTable) {
    return (
      <div>
        {header}
        <div
          className="table-scroll"
          style={{ maxHeight: 320, overflowY: "auto" }}
        >
          <table
            style={{
              width: "100%",
              borderCollapse: "collapse",
              fontSize: 13,
              fontVariantNumeric: "tabular-nums",
            }}
          >
            <caption style={{ position: "absolute", left: -9999 }}>{title}</caption>
            <thead>
              <tr>
                <th style={cellHead}>Day</th>
                <th style={{ ...cellHead, textAlign: "right" }}>So far</th>
                <th style={{ ...cellHead, textAlign: "right" }}>Projected</th>
                <th style={{ ...cellHead, textAlign: "right" }}>Needed</th>
                <th style={cellHead}>Milestone</th>
              </tr>
            </thead>
            <tbody>
              {points.map((point) => (
                <tr key={point.date}>
                  <td style={cell}>{shortDay(point.date)}</td>
                  <td style={{ ...cell, textAlign: "right" }}>{point.soFar ?? "–"}</td>
                  <td style={{ ...cell, textAlign: "right" }}>
                    {point.projected ? range(point.projected) : "–"}
                  </td>
                  <td style={{ ...cell, textAlign: "right" }}>{point.needed ?? "–"}</td>
                  <td style={cell}>
                    {point.milestone
                      ? `at most ${point.milestone.newLeft}${point.milestone.note ? ` · ${point.milestone.note}` : ""}`
                      : ""}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </div>
    );
  }

  const first = points[0].date;
  const span = Math.max(1, daysFrom(first, points[points.length - 1].date));
  const plotWidth = Math.max(0, width - AXIS_WIDTH - 8);
  const max = niceMax(
    Math.max(
      1,
      ...points.flatMap((p) => [p.soFar ?? 0, p.projected?.[1] ?? 0, p.needed ?? 0]),
      ...points.map((p) => p.milestone?.newLeft ?? 0),
    ),
  );
  const x = (date: string) => AXIS_WIDTH + (daysFrom(first, date) / span) * plotWidth;
  const y = (value: number) => TOP + height - (value / max) * height;
  const path = (values: [string, number][]) =>
    values.map(([date, value], i) => `${i === 0 ? "M" : "L"}${x(date)},${y(value)}`).join(" ");

  const soFar = points
    .filter((p) => p.soFar !== null)
    .map((p) => [p.date, p.soFar] as [string, number]);
  const projected = points.filter((p) => p.projected !== null);
  // The projection starts where the weeks so far end.
  const projectedLine = projected.map(
    (p) => [p.date, (p.projected![0] + p.projected![1]) / 2] as [string, number],
  );
  const band =
    projected.length > 1 && projected.some((p) => p.projected![0] !== p.projected![1])
      ? `${projected.map((p, i) => `${i === 0 ? "M" : "L"}${x(p.date)},${y(p.projected![1])}`).join(" ")} ${[
          ...projected,
        ]
          .reverse()
          .map((p) => `L${x(p.date)},${y(p.projected![0])}`)
          .join(" ")} Z`
      : null;
  const needed = points
    .filter((p) => p.needed !== null)
    .map((p) => [p.date, p.needed] as [string, number]);
  const now = soFar.length > 0 ? soFar[soFar.length - 1][0] : null;
  const milestones = points.filter((p) => p.milestone !== null);
  // At most three dates along the bottom: the first, now and the last, so they never collide
  const last = points[points.length - 1].date;
  // "Now" only where it has room between the ends' labels
  const nowFits =
    now !== null && x(now) - x(first) > MIN_LABEL_GAP && x(last) - x(now) > MIN_LABEL_GAP;
  const xLabels = [...new Set([first, nowFits ? now : null, last])].filter(
    (d): d is string => d !== null,
  );
  const activePoint: BurndownPoint | null = active === null ? null : (points[active] ?? null);
  const tooltipLeft =
    activePoint === null
      ? 0
      : Math.min(Math.max(x(activePoint.date) - 90, 0), Math.max(0, width - 180));
  const svgHeight = TOP + height + LABEL_HEIGHT;

  return (
    <div>
      {header}
      <div
        ref={containerRef}
        style={{ position: "relative", width: "100%" }}
        onMouseLeave={() => setActive(null)}
      >
        {width > 0 && (
          <svg
            width={width}
            height={svgHeight}
            role="img"
            aria-label={title}
            style={{ display: "block", overflow: "visible" }}
          >
            {[0, max / 2, max].map((value) => (
              <g key={value}>
                <line
                  x1={AXIS_WIDTH}
                  x2={width}
                  y1={y(value)}
                  y2={y(value)}
                  stroke="var(--border-subtle)"
                  strokeWidth={1}
                />
                <text
                  x={AXIS_WIDTH - 6}
                  y={y(value) + 3}
                  textAnchor="end"
                  style={tick}
                >
                  {Math.round(value)}
                </text>
              </g>
            ))}
            {now && (
              <g>
                <line
                  x1={x(now)}
                  x2={x(now)}
                  y1={TOP}
                  y2={TOP + height}
                  stroke="var(--border-strong)"
                  strokeDasharray="2 3"
                />
              </g>
            )}
            {band && (
              <path
                d={band}
                fill={SO_FAR}
                opacity={0.12}
              />
            )}
            {needed.length > 1 && (
              <path
                d={path(needed)}
                fill="none"
                stroke={NEEDED}
                strokeWidth={1.5}
                strokeLinejoin="round"
              />
            )}
            {projectedLine.length > 1 && (
              <path
                d={path(projectedLine)}
                fill="none"
                stroke={SO_FAR}
                strokeWidth={2}
                strokeDasharray="5 4"
                strokeLinejoin="round"
              />
            )}
            {soFar.length > 1 && (
              <path
                d={path(soFar)}
                fill="none"
                stroke={SO_FAR}
                strokeWidth={2}
                strokeLinejoin="round"
                strokeLinecap="round"
              />
            )}
            {milestones.map((p) => (
              <g key={p.date}>
                <circle
                  cx={x(p.date)}
                  cy={y(p.milestone!.newLeft)}
                  r={4}
                  fill="var(--bg)"
                  stroke="var(--text)"
                  strokeWidth={2}
                />
                <text
                  x={x(p.date)}
                  y={y(p.milestone!.newLeft) - 8}
                  textAnchor="middle"
                  stroke={background}
                  strokeWidth={4}
                  strokeLinejoin="round"
                  paintOrder="stroke"
                  style={{ fontSize: 10, fill: "var(--text-secondary)" }}
                >
                  {shortDay(p.date)}: ≤{p.milestone!.newLeft}
                </text>
              </g>
            ))}
            {activePoint && (
              <g>
                <line
                  x1={x(activePoint.date)}
                  x2={x(activePoint.date)}
                  y1={TOP}
                  y2={TOP + height}
                  stroke="var(--border-strong)"
                />
                {activePoint.soFar !== null && (
                  <circle
                    cx={x(activePoint.date)}
                    cy={y(activePoint.soFar)}
                    r={4}
                    fill={SO_FAR}
                    stroke="var(--bg)"
                    strokeWidth={2}
                  />
                )}
                {activePoint.projected && activePoint.soFar === null && (
                  <circle
                    cx={x(activePoint.date)}
                    cy={y((activePoint.projected[0] + activePoint.projected[1]) / 2)}
                    r={4}
                    fill={SO_FAR}
                    stroke="var(--bg)"
                    strokeWidth={2}
                  />
                )}
              </g>
            )}
            {xLabels.map((date, i) => (
              <text
                key={date}
                x={x(date)}
                y={svgHeight - 4}
                textAnchor={i === 0 ? "start" : i === xLabels.length - 1 ? "end" : "middle"}
                style={tick}
              >
                {date === now ? "Now" : shortDay(date)}
              </text>
            ))}
            {/* Hit targets: each day's share of the width, halfway to its neighbours */}
            {points.map((p, i) => {
              const left = i === 0 ? AXIS_WIDTH : (x(points[i - 1].date) + x(p.date)) / 2;
              const right =
                i === points.length - 1 ? width : (x(p.date) + x(points[i + 1].date)) / 2;
              return (
                <rect
                  key={p.date}
                  x={left}
                  y={0}
                  width={Math.max(0, right - left)}
                  height={svgHeight}
                  fill="transparent"
                  onMouseEnter={() => setActive(i)}
                  onClick={() => setActive((a) => (a === i ? null : i))}
                />
              );
            })}
          </svg>
        )}
        {activePoint && (
          <div
            role="status"
            style={{
              position: "absolute",
              top: 0,
              left: tooltipLeft,
              width: 180,
              boxSizing: "border-box",
              pointerEvents: "none",
              background: "var(--bg)",
              border: "1px solid var(--border-strong)",
              borderRadius: 6,
              padding: "6px 8px",
              fontSize: 12,
              boxShadow: "var(--shadow-popover)",
              fontVariantNumeric: "tabular-nums",
            }}
          >
            <div style={{ fontWeight: 600, marginBottom: 4 }}>
              {activePoint.date === now
                ? `Now (${shortDay(activePoint.date)})`
                : shortDay(activePoint.date)}
            </div>
            {activePoint.soFar !== null && (
              <TooltipRow
                label="New left"
                value={activePoint.soFar}
              />
            )}
            {activePoint.projected && activePoint.date !== now && (
              <TooltipRow
                label="Projected"
                value={range(activePoint.projected)}
              />
            )}
            {activePoint.needed !== null && activePoint.date !== now && (
              <TooltipRow
                label="Needed"
                value={activePoint.needed}
              />
            )}
            {activePoint.milestone && (
              <div style={{ color: "var(--text-secondary)", marginTop: 4 }}>
                Milestone: at most {activePoint.milestone.newLeft}
                {activePoint.milestone.note && ` · ${activePoint.milestone.note}`}
              </div>
            )}
          </div>
        )}
      </div>
    </div>
  );
}

function TooltipRow({ label, value }: { label: string; value: number | string }) {
  return (
    <div
      style={{ display: "flex", justifyContent: "space-between", color: "var(--text-secondary)" }}
    >
      <span>{label}</span>
      <span style={{ color: "var(--text)" }}>{value}</span>
    </div>
  );
}

const cellHead: React.CSSProperties = {
  textAlign: "left",
  padding: "4px 8px",
  borderBottom: "1px solid var(--border-strong)",
  position: "sticky",
  top: 0,
  background: "var(--bg)",
};
const cell: React.CSSProperties = {
  padding: "4px 8px",
  borderBottom: "1px solid var(--border-subtle)",
};
