import { useEffect, useRef, useState } from "react";

import { CollapseIcon, ExpandIcon } from "./Icons";

/** How many searches the row shows at most. */
const SHOWN_MAX = 8;

interface RecentSearchesProps<T> {
  recent: T[];
  /** What the row is called, like "Recent". */
  heading?: string;
  label?: (item: T) => string;
  /** The tooltip of an item's button, `selectTitle` if it has none. */
  itemTitle?: (item: T) => string;
  /** A name to show in bold instead of the label, like the goal whose search the item is. */
  name?: (item: T) => string | undefined;
  /** Leaves out items shown elsewhere on the page, like a saved search's. */
  hide?: (item: T) => boolean;
  onSelect: (item: T) => void;
  onRemove: (item: T) => void;
  selectTitle?: string;
  style?: React.CSSProperties;
}

/**
 * A row of recent searches to run again, each removable, the most recent `SHOWN_MAX`. Renders
 * nothing when there are none. A long search is cut short; its tooltip and expand button show
 * all of it.
 */
export default function RecentSearches<T>({
  recent,
  heading = "Recent",
  label = String,
  itemTitle,
  name,
  hide,
  onSelect,
  onRemove,
  selectTitle = "Search this again",
  style,
}: RecentSearchesProps<T>) {
  const shown = (hide ? recent.filter((item) => !hide(item)) : recent).slice(0, SHOWN_MAX);
  if (shown.length === 0) return null;
  return (
    <div
      style={{
        display: "flex",
        gap: 6,
        flexWrap: "wrap",
        alignItems: "center",
        marginBottom: 8,
        fontSize: 13,
        ...style,
      }}
    >
      <span style={{ color: "var(--text-muted)" }}>{heading}:</span>
      {shown.map((item) => {
        const text = label(item);
        const named = name?.(item);
        const title = itemTitle?.(item) ?? selectTitle;
        return (
          <SearchChip
            key={text}
            text={named ?? text}
            bold={named !== undefined}
            // The whole search, which a name or a long search's ellipsis hides
            title={itemTitle ? title : `${title}: ${text}`}
            onSelect={() => onSelect(item)}
            onRemove={() => onRemove(item)}
            heading={heading}
          />
        );
      })}
    </div>
  );
}

/**
 * One search of the row: its button, then, when the text is cut short, a button that shows all of
 * it (and cuts it short again), then its ×.
 */
function SearchChip({
  text,
  bold,
  title,
  onSelect,
  onRemove,
  heading,
}: {
  text: string;
  bold: boolean;
  title: string;
  onSelect: () => void;
  onRemove: () => void;
  heading: string;
}) {
  const textRef = useRef<HTMLSpanElement>(null);
  const [cut, setCut] = useState(false);
  const [expanded, setExpanded] = useState(false);

  // Whether the ellipsis cuts the text, again whenever its width changes (a font loading, a resize)
  useEffect(() => {
    const el = textRef.current;
    if (!el || expanded) return;
    const observer = new ResizeObserver(() => setCut(el.scrollWidth > el.clientWidth));
    observer.observe(el);
    return () => observer.disconnect();
  }, [expanded, text]);

  return (
    <span className="search-chip">
      <button
        onClick={onSelect}
        title={title}
        style={bold ? { fontWeight: 600 } : undefined}
      >
        <span
          ref={textRef}
          className={expanded ? "search-chip-text search-chip-text-expanded" : "search-chip-text"}
        >
          {text}
        </span>
      </button>
      {(cut || expanded) && (
        <button
          onClick={() => setExpanded((e) => !e)}
          title={expanded ? "Cut short again" : "Show all of it"}
          aria-label={expanded ? `Cut ${text} short` : `Show all of ${text}`}
          aria-expanded={expanded}
          className="search-chip-expand"
        >
          {expanded ? <CollapseIcon /> : <ExpandIcon />}
        </button>
      )}
      <button
        onClick={onRemove}
        title={`Remove from ${heading.toLowerCase()}`}
        aria-label={`Remove ${text} from ${heading.toLowerCase()}`}
        className="search-chip-remove"
      >
        ×
      </button>
    </span>
  );
}
