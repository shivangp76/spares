interface RecentSearchesProps<T> {
  recent: T[];
  /** What the row is called, like "Recent". */
  heading?: string;
  label?: (item: T) => string;
  /** The tooltip of an item's button, `selectTitle` if it has none. */
  itemTitle?: (item: T) => string;
  /** A name to show in bold instead of the label, like the goal whose search the item is. */
  name?: (item: T) => string | undefined;
  onSelect: (item: T) => void;
  onRemove: (item: T) => void;
  selectTitle?: string;
  style?: React.CSSProperties;
}

/** A row of recent searches to run again, each removable. Renders nothing when there are none. */
export default function RecentSearches<T>({
  recent,
  heading = "Recent",
  label = String,
  itemTitle,
  name,
  onSelect,
  onRemove,
  selectTitle = "Search this again",
  style,
}: RecentSearchesProps<T>) {
  if (recent.length === 0) return null;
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
      {recent.map((item) => {
        const text = label(item);
        const named = name?.(item);
        const title = itemTitle?.(item) ?? selectTitle;
        return (
          <span
            key={text}
            className="search-chip"
          >
            <button
              onClick={() => onSelect(item)}
              title={named ? `${title}: ${text}` : title}
              style={named ? { fontWeight: 600 } : undefined}
            >
              {named ?? text}
            </button>
            <button
              onClick={() => onRemove(item)}
              title={`Remove from ${heading.toLowerCase()}`}
              aria-label={`Remove ${named ?? text} from ${heading.toLowerCase()}`}
              className="search-chip-remove"
            >
              ×
            </button>
          </span>
        );
      })}
    </div>
  );
}
