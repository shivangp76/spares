import {
  useEffect,
  useId,
  useImperativeHandle,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from "react";

import {
  DEFAULT_DISPLAY,
  DEFAULT_FORCES,
  RELATION_COLORS,
  STUDY_COLORS,
  bounds,
  forceSimulationOf,
  labelOpacity,
  lineage,
  nodeLabel,
  nodeRadius,
  studyState,
  tagColor,
  type ForceNode,
  type ForceSimulation,
  type GraphDisplay,
  type GraphForces,
  type LayoutRequest,
  type LayoutResponse,
  type Point,
} from "../graphLayout";
import type { GraphEdge, GraphNode } from "../types/spares";
import { formatNoteId } from "../utils";

export type GraphLayout = "force" | "layered";
export type GraphColor = "scope" | "study" | "tag";

const MIN_ZOOM = 0.05;
const MAX_ZOOM = 6;
/** The most a few notes are zoomed in to fit them. */
const MAX_FIT_ZOOM = 1.5;
/** How much the zoom buttons and keys zoom by. */
const ZOOM_STEP = 1.4;
/** How far the pointer can move and still click rather than drag. */
const CLICK_SLOP = 4;

function nodeColor(node: GraphNode, colorBy: GraphColor, groupColors: string[]): string {
  if (node.relation === "unmatched") return RELATION_COLORS.unmatched.color;
  // Groups are colored over the rest, as in Obsidian
  if (node.group !== null && groupColors[node.group]) return groupColors[node.group];
  switch (colorBy) {
    case "scope":
      return RELATION_COLORS[node.relation].color;
    case "study":
      return STUDY_COLORS[studyState(node.cards)].color;
    case "tag":
      return tagColor(node.tags[0]);
  }
}

/** What a note's tooltip says about why it is shown. */
function relationText({ relation, depth }: GraphNode): string {
  const links = `${depth} link${depth === 1 ? "" : "s"}`;
  switch (relation) {
    case "found":
      return "Found by the query";
    case "prerequisite":
      return `Built on by a note found, ${links} down`;
    case "dependent":
      return `Builds on a note found, ${links} up`;
    case "unmatched":
      return "No note has this keyword yet";
  }
}

/** What an edge's tooltip says: which note has the link, and which way it points. */
function edgeTitle(edge: GraphEdge): string {
  if (edge.to < 0)
    return `${formatNoteId(edge.from)} links to "${edge.keyword}", which no note has`;
  const score = edge.score === null ? "" : ` (score ${edge.score})`;
  const [from, to] = [formatNoteId(edge.from), formatNoteId(edge.to)];
  switch (edge.relation) {
    case "dependent":
      return `${to} links to ${from} by "${edge.keyword}" as a note that builds on it${score}`;
    case "related":
      return `${from} links to ${to} by "${edge.keyword}" as a related note${score}`;
    default:
      return `${from} links to ${to} by "${edge.keyword}"${score}`;
  }
}

/** How many links each note has, either way. */
function linkCounts(edges: GraphEdge[]): Map<number, number> {
  const counts = new Map<number, number>();
  for (const { from, to } of edges) {
    counts.set(from, (counts.get(from) ?? 0) + 1);
    counts.set(to, (counts.get(to) ?? 0) + 1);
  }
  return counts;
}

interface Transform {
  x: number;
  y: number;
  k: number;
}

/** What a page's keys do to the graph. */
export interface NoteGraphHandle {
  zoomIn: () => void;
  zoomOut: () => void;
  /** Moves the view by `dx` and `dy` pixels, so a positive `dx` shows more to the right. */
  pan: (dx: number, dy: number) => void;
  fit: () => void;
}

/** A graph as laid out, kept shown while the next one is. */
interface Placed {
  nodes: GraphNode[];
  edges: GraphEdge[];
  layout: GraphLayout;
  at: Map<number, Point>;
  /** Moves the notes when one is dragged, in the force layout. */
  simulation: ForceSimulation | null;
}

interface Props {
  nodes: GraphNode[];
  edges: GraphEdge[];
  layout: GraphLayout;
  colorBy: GraphColor;
  /** The color of each group, by its index, over `colorBy`. */
  groupColors: string[];
  selected: number | null;
  onSelect: (id: number | null) => void;
  /** Notes to ring, such as those a search in the graph finds. */
  marked: Set<number>;
  /** Moves the view to this note when it changes. */
  centerOn: number | null;
  height: number | string;
  display?: GraphDisplay;
  forces?: GraphForces;
  ref?: React.Ref<NoteGraphHandle>;
}

/**
 * Notes as circles, with an arrow from each note to the notes that build on it. Drag the
 * background to pan, the wheel to zoom, and in the force layout, drag a note to move it.
 * Pointing at a note shows the notes it builds on and those that build on it.
 */
export default function NoteGraph({
  nodes,
  edges,
  layout,
  colorBy,
  groupColors,
  selected,
  onSelect,
  marked,
  centerOn,
  height,
  display = DEFAULT_DISPLAY,
  forces = DEFAULT_FORCES,
  ref,
}: Props) {
  const svg = useRef<SVGSVGElement>(null);
  // Each graph's own, as a page can have two
  const arrowId = `graph-arrow${useId().replace(/:/g, "")}`;
  const [size, setSize] = useState({ width: 800, height: 600 });
  const [view, setView] = useState<Transform>({ x: 400, y: 300, k: 1 });
  const [hovered, setHovered] = useState<number | null>(null);
  // Bumped on each tick of a drag in the force layout, to redraw the notes it moved
  const [, setTicks] = useState(0);
  const drag = useRef<{
    kind: "pan" | "node";
    id?: number;
    startX: number;
    startY: number;
    moved: boolean;
    view: Transform;
  } | null>(null);

  const [placed, setPlaced] = useState<Placed>({
    nodes: [],
    edges: [],
    layout,
    at: new Map(),
    simulation: null,
  });
  const [layoutError, setLayoutError] = useState<string | null>(null);
  const laidOut = placed.nodes === nodes && placed.edges === edges && placed.layout === layout;
  // Read by the layout for where notes are, without laying out again each time they move
  const placedNow = useRef(placed);
  useEffect(() => {
    placedNow.current = placed;
  });
  // Strings, so that only a change of them lays out again
  const forcesKey = layout === "force" ? JSON.stringify(forces) : "";
  const sizeKey = `${display.sizeBy} ${display.nodeSize}`;

  // Laid out in a worker, so the page can still be used meanwhile
  useEffect(() => {
    const worker = new Worker(new URL("../graphLayout.worker.ts", import.meta.url), {
      type: "module",
    });
    const [sizeBy, nodeSize] = sizeKey.split(" ");
    const sizing = {
      ...DEFAULT_DISPLAY,
      sizeBy: sizeBy as GraphDisplay["sizeBy"],
      nodeSize: Number(nodeSize),
    };
    const forceSettings = forcesKey ? (JSON.parse(forcesKey) as GraphForces) : DEFAULT_FORCES;
    const links = linkCounts(edges);
    // New forces or sizes move the notes from where they are, rather than starting over
    const previous = placedNow.current;
    const warm = layout === "force" && previous.layout === "force" && previous.nodes === nodes;
    const radii = nodes.map((n) => ({
      id: n.id,
      radius: nodeRadius(n, links.get(n.id) ?? 0, sizing),
      ...(warm ? previous.at.get(n.id) : undefined),
    }));
    worker.onmessage = (e: MessageEvent<LayoutResponse>) => {
      worker.terminate();
      const positions = new Map(e.data.map(([id, x, y]) => [id, { x, y }]));
      let at = new Map<number, Point>(positions);
      let simulation: ForceSimulation | null = null;
      if (layout === "force") {
        // Starts where the worker left it, settled, until a note is dragged
        const forceNodes: ForceNode[] = radii.map((n) => ({ ...n, ...positions.get(n.id) }));
        simulation = forceSimulationOf(forceNodes, edges, forceSettings).alpha(0);
        at = new Map(forceNodes.map((n) => [n.id, n as Point]));
      }
      setLayoutError(null);
      setPlaced({ nodes, edges, layout, at, simulation });
    };
    worker.onerror = (e) => {
      worker.terminate();
      setLayoutError(`Couldn't lay out the graph: ${e.message}`);
    };
    // Only a note's id and place, not the simulation's other fields
    const request: LayoutRequest = {
      layout,
      nodes: radii.map(({ id, radius, x, y }) => ({ id, radius, x, y })),
      edges,
      forces: forceSettings,
    };
    worker.postMessage(request);
    // A layout no longer wanted stops, rather than finishing to be thrown away
    return () => worker.terminate();
  }, [nodes, edges, layout, forcesKey, sizeKey]);
  useEffect(
    () => () => {
      placed.simulation?.stop();
    },
    [placed],
  );

  useLayoutEffect(() => {
    const el = svg.current;
    if (!el) return;
    const observer = new ResizeObserver(() =>
      setSize({ width: el.clientWidth, height: el.clientHeight }),
    );
    observer.observe(el);
    return () => observer.disconnect();
  }, []);

  /** Fits every note in view. */
  const fit = () => {
    const box = bounds(placed.at.values());
    const k = Math.min(
      MAX_FIT_ZOOM,
      Math.max(MIN_ZOOM, Math.min(size.width / box.width, size.height / box.height)),
    );
    setView({
      k,
      x: size.width / 2 - (box.x + box.width / 2) * k,
      y: size.height / 2 - (box.y + box.height / 2) * k,
    });
  };
  // Refit only for new notes, layout or size, not after panning or changing forces
  // eslint-disable-next-line react-hooks/set-state-in-effect, react-hooks/exhaustive-deps -- fits the view to the notes laid out
  useEffect(() => fit(), [placed.nodes, placed.edges, placed.layout, size.width, size.height]);

  useEffect(() => {
    const at = centerOn === null ? undefined : placed.at.get(centerOn);
    if (!at) return;
    // eslint-disable-next-line react-hooks/set-state-in-effect -- moves the view when asked to
    setView((v) => {
      const k = Math.max(v.k, 1);
      return { k, x: size.width / 2 - at.x * k, y: size.height / 2 - at.y * k };
    });
  }, [centerOn, placed, size.width, size.height]);

  // Not `onWheel`, which React makes passive, so the page would scroll too
  useEffect(() => {
    const el = svg.current;
    if (!el) return;
    const onWheel = (e: WheelEvent) => {
      e.preventDefault();
      const rect = el.getBoundingClientRect();
      const px = e.clientX - rect.left,
        py = e.clientY - rect.top;
      setView((v) => {
        const k = Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, v.k * Math.exp(-e.deltaY * 0.002)));
        return { k, x: px - (px - v.x) * (k / v.k), y: py - (py - v.y) * (k / v.k) };
      });
    };
    el.addEventListener("wheel", onWheel, { passive: false });
    return () => el.removeEventListener("wheel", onWheel);
  }, []);

  const zoomBy = (factor: number) =>
    setView((v) => {
      const k = Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, v.k * factor));
      const cx = size.width / 2,
        cy = size.height / 2;
      return { k, x: cx - (cx - v.x) * (k / v.k), y: cy - (cy - v.y) * (k / v.k) };
    });
  useImperativeHandle(ref, () => ({
    zoomIn: () => zoomBy(ZOOM_STEP),
    zoomOut: () => zoomBy(1 / ZOOM_STEP),
    pan: (dx, dy) => setView((v) => ({ ...v, x: v.x - dx, y: v.y - dy })),
    fit,
  }));

  function onPointerDown(e: React.PointerEvent, id?: number) {
    if (e.button !== 0) return;
    e.stopPropagation();
    (e.currentTarget as Element).setPointerCapture(e.pointerId);
    drag.current = {
      kind: id === undefined ? "pan" : "node",
      id,
      startX: e.clientX,
      startY: e.clientY,
      moved: false,
      view,
    };
    if (id !== undefined && placed.simulation) {
      placed.simulation
        .on("tick", () => setTicks((t) => t + 1))
        .alphaTarget(0.3)
        .restart();
    }
  }

  function onPointerMove(e: React.PointerEvent) {
    const d = drag.current;
    if (!d) return;
    const dx = e.clientX - d.startX,
      dy = e.clientY - d.startY;
    if (!d.moved && Math.hypot(dx, dy) < CLICK_SLOP) return;
    d.moved = true;
    // Notes stay in their layers, so dragging one pans instead
    if (d.kind === "pan" || !placed.simulation) {
      setView({ ...d.view, x: d.view.x + dx, y: d.view.y + dy });
    } else if (placed.simulation && d.id !== undefined) {
      const node = placed.at.get(d.id) as ForceNode;
      const rect = svg.current!.getBoundingClientRect();
      node.fx = (e.clientX - rect.left - view.x) / view.k;
      node.fy = (e.clientY - rect.top - view.y) / view.k;
    }
  }

  function onPointerUp() {
    const d = drag.current;
    drag.current = null;
    if (!d) return;
    if (d.kind === "node" && placed.simulation) {
      const node = placed.at.get(d.id!) as ForceNode;
      node.fx = null;
      node.fy = null;
      placed.simulation.alphaTarget(0);
    }
    if (!d.moved) onSelect(d.kind === "node" && d.id !== selected ? d.id! : null);
  }

  const byId = useMemo(() => new Map(placed.nodes.map((n) => [n.id, n])), [placed.nodes]);
  const links = useMemo(() => linkCounts(placed.edges), [placed.edges]);
  const radius = (node: GraphNode) => nodeRadius(node, links.get(node.id) ?? 0, display);
  const focus = hovered ?? selected;
  const family = useMemo(() => {
    if (focus === null) return null;
    const { ancestors, descendants } = lineage(focus, placed.edges);
    return new Set([focus, ...ancestors, ...descendants]);
  }, [focus, placed.edges]);
  const labelFade = labelOpacity(view.k, display.labelZoom);
  const inFamily = (id: number) => family === null || family.has(id);

  return (
    <div style={{ position: "relative", height }}>
      <svg
        ref={svg}
        width="100%"
        height="100%"
        role="img"
        aria-label={`Graph of ${placed.nodes.length} notes and ${placed.edges.length} links`}
        aria-busy={!laidOut}
        style={{
          display: "block",
          touchAction: "none",
          cursor: "grab",
          border: "1px solid var(--border-subtle)",
          borderRadius: 4,
          background: "var(--surface)",
        }}
        onPointerDown={(e) => onPointerDown(e)}
        onPointerMove={onPointerMove}
        onPointerUp={onPointerUp}
        onPointerCancel={onPointerUp}
      >
        <defs>
          <marker
            id={arrowId}
            viewBox="0 0 10 10"
            refX="10"
            refY="5"
            markerWidth="6"
            markerHeight="6"
            orient="auto-start-reverse"
          >
            <path
              d="M 0 0 L 10 5 L 0 10 z"
              fill="context-stroke"
            />
          </marker>
        </defs>
        {/* The last graph laid out, faded while the next one is */}
        <g
          transform={`translate(${view.x},${view.y}) scale(${view.k})`}
          opacity={laidOut ? 1 : 0.4}
        >
          {placed.edges.map((edge) => {
            const from = placed.at.get(edge.to),
              to = placed.at.get(edge.from),
              dependent = byId.get(edge.from);
            if (!from || !to || !dependent) return null;
            // Stops at the edge of the note the arrow points to
            const length = Math.hypot(to.x - from.x, to.y - from.y) || 1;
            const cut = (radius(dependent) + 2) / length;
            const lit = family !== null && family.has(edge.from) && family.has(edge.to);
            return (
              <line
                key={`${edge.from}-${edge.to}`}
                x1={from.x}
                y1={from.y}
                x2={to.x - (to.x - from.x) * cut}
                y2={to.y - (to.y - from.y) * cut}
                stroke={lit ? "var(--accent)" : "var(--border-strong)"}
                strokeWidth={(lit ? 1.5 : 1) * display.linkWidth}
                opacity={family === null || lit ? 1 : 0.15}
                strokeDasharray={
                  edge.to < 0 ? "3 3" : edge.relation === "related" ? "1 3" : undefined
                }
                strokeLinecap={edge.relation === "related" ? "round" : undefined}
                // A related link says neither note builds on the other, so it has no direction
                markerEnd={
                  display.arrows && edge.relation !== "related" ? `url(#${arrowId})` : undefined
                }
              >
                <title>{edgeTitle(edge)}</title>
              </line>
            );
          })}
          {placed.nodes.map((node) => {
            const at = placed.at.get(node.id);
            if (!at) return null;
            const r = radius(node);
            const color = nodeColor(node, colorBy, groupColors);
            const isSelected = node.id === selected;
            // Named in full when in focus, and otherwise fading in with the zoom
            const inFocus =
              isSelected
              || node.id === hovered
              || marked.has(node.id)
              || (family !== null && family.has(node.id));
            const labelShown = inFocus ? 1 : inFamily(node.id) ? labelFade : 0;
            const { new: n, learning, review, suspended } = node.cards;
            return (
              <g
                key={node.id}
                transform={`translate(${at.x},${at.y})`}
                opacity={inFamily(node.id) ? 1 : 0.15}
                style={{ cursor: "pointer" }}
                onPointerDown={(e) => onPointerDown(e, node.id)}
                onPointerEnter={() => setHovered(node.id)}
                onPointerLeave={() => setHovered((h) => (h === node.id ? null : h))}
              >
                <title>
                  {[
                    node.relation === "unmatched"
                      ? `"${node.keywords[0]}"`
                      : `${node.keywords.join(", ") || "(no keywords)"} · ${formatNoteId(node.id)}`,
                    relationText(node),
                    node.tags.length > 0 ? `Tags: ${node.tags.join(", ")}` : null,
                    node.relation === "unmatched"
                      ? null
                      : `Cards: ${n} new, ${learning} learning, ${review} review${suspended ? `, ${suspended} suspended` : ""}`,
                  ]
                    .filter(Boolean)
                    .join("\n")}
                </title>
                {marked.has(node.id) && (
                  <circle
                    r={r + 4}
                    fill="none"
                    stroke="var(--warning)"
                    strokeWidth={2}
                  />
                )}
                <circle
                  r={r}
                  fill={color}
                  // Notes the query didn't find are hollow, whatever they are colored by
                  fillOpacity={
                    node.relation === "found" ? 1 : node.relation === "unmatched" ? 0 : 0.25
                  }
                  stroke={isSelected ? "var(--text)" : color}
                  strokeWidth={isSelected ? 2.5 : 1.5}
                  strokeDasharray={node.relation === "unmatched" ? "2 2" : undefined}
                />
                {labelShown > 0 && (
                  <text
                    opacity={labelShown}
                    y={r + 4 + 10 / view.k}
                    textAnchor="middle"
                    fontSize={11 / view.k}
                    fill="var(--text-secondary)"
                    style={{ pointerEvents: "none", userSelect: "none" }}
                  >
                    {nodeLabel(node, formatNoteId)}
                  </text>
                )}
              </g>
            );
          })}
        </g>
      </svg>
      {(!laidOut || layoutError) && (
        <div
          style={{
            position: "absolute",
            top: 8,
            left: 8,
            fontSize: 13,
            color: layoutError ? "var(--error)" : "var(--text-secondary)",
            pointerEvents: "none",
          }}
        >
          {layoutError ?? `Laying out ${nodes.length} note${nodes.length === 1 ? "" : "s"}…`}
        </div>
      )}
      <div style={{ position: "absolute", top: 8, right: 8, display: "flex", gap: 4 }}>
        <button
          onClick={() => zoomBy(ZOOM_STEP)}
          className="touch-target-small"
          aria-label="Zoom in"
        >
          +
        </button>
        <button
          onClick={() => zoomBy(1 / ZOOM_STEP)}
          className="touch-target-small"
          aria-label="Zoom out"
        >
          −
        </button>
        <button
          onClick={fit}
          className="touch-target-small"
          title="Fit every note in view"
        >
          Fit
        </button>
      </div>
    </div>
  );
}
