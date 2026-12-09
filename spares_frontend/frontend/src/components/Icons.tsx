/** Inline icons sized to the surrounding text and drawn in its color, for placing before a button label. */

const iconProps = {
  width: "1em",
  height: "1em",
  viewBox: "0 0 24 24",
  fill: "none",
  stroke: "currentColor",
  strokeWidth: 2,
  strokeLinecap: "round",
  strokeLinejoin: "round",
  "aria-hidden": true,
  style: { verticalAlign: "-0.125em", marginRight: "0.35em" },
} as const;

export function UndoIcon() {
  return (
    <svg {...iconProps}>
      <path d="M9 14 4 9l5-5" />
      <path d="M4 9h10.5a5.5 5.5 0 0 1 0 11H11" />
    </svg>
  );
}

export function RedoIcon() {
  return (
    <svg {...iconProps}>
      <path d="m15 14 5-5-5-5" />
      <path d="M20 9H9.5a5.5 5.5 0 0 0 0 11H13" />
    </svg>
  );
}

/** Shows all of a text that was cut short: arrows pointing apart. */
export function ExpandIcon() {
  return (
    <svg
      {...iconProps}
      style={{ verticalAlign: "-0.125em" }}
    >
      <path d="m7 15 5 5 5-5" />
      <path d="m7 9 5-5 5 5" />
    </svg>
  );
}

/** Cuts a text short again: arrows pointing together. */
export function CollapseIcon() {
  return (
    <svg
      {...iconProps}
      style={{ verticalAlign: "-0.125em" }}
    >
      <path d="m7 20 5-5 5 5" />
      <path d="m7 4 5 5 5-5" />
    </svg>
  );
}
