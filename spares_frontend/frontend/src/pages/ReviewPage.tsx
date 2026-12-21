import {
  lazy,
  Suspense,
  useCallback,
  useEffect,
  useEffectEvent,
  useId,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { Link, useNavigate, useSearchParams } from "react-router-dom";

import {
  ApiError,
  cachedReviewHistory,
  cachedTodayStatistics,
  countNotes,
  createNotes,
  createParser,
  listParsers,
  createReviewSnapshot,
  describeReverted,
  forgetCard,
  getBaseParserName,
  getCardsForNote,
  getNote,
  getReviewCardById,
  getReviewConfig,
  getReviewHistory,
  getSchedulerRatings,
  getTagByName,
  getTodayStatistics,
  isNetworkError,
  listManualTagNames,
  newActionId,
  nextReviewAvailableAt,
  postReview,
  redoEvent,
  searchNotes,
  submitAction,
  tagNote,
  undoEvent,
  updateCards,
  renderNote,
} from "../api/client";
import { withoutSpeech } from "../audio";
import AudioBar from "../components/AudioBar";
import CardInfo from "../components/CardInfo";
import CardRenderer from "../components/CardRenderer";
import CodeText from "../components/CodeText";
import GoalProgress from "../components/GoalProgress";
import { RedoIcon, UndoIcon } from "../components/Icons";
import LinkRelationMark from "../components/LinkRelationMark";
import { NavbarHelp } from "../components/Navbar";
import type { NewNoteStart } from "../components/NewNoteForm";
import type { NotePaneHandle } from "../components/NoteDetail";
import Onboarding from "../components/Onboarding";
import OptimizeNudge from "../components/OptimizeNudge";
import PageTitle from "../components/PageTitle";
import FindInQueue from "../components/QueuePositions";
import RecentSearches from "../components/RecentSearches";
import ReviewHeatmap from "../components/ReviewHeatmap";
import SearchInput, { type SearchInputError } from "../components/SearchInput";
import Skeleton from "../components/Skeleton";
import { TypedAnswerInputs, TypedAnswerResult } from "../components/TypedAnswer";
import UnmaskedImageOcclusions from "../components/UnmaskedImageOcclusions";
import { onDataChanged } from "../dataVersion";
import { TYPED_ANSWER_SHORTCUTS, type Keybinding } from "../help/shortcuts";
import { useAudioPlayer } from "../hooks/useAudioPlayer";
import { useAuth } from "../hooks/useAuth";
import {
  dayAfter,
  formatBuryUntil,
  localDateString,
  useBuryUntilDate,
} from "../hooks/useBuryUntilDate";
import { READ_SCHEDULER, useCardStates } from "../hooks/useCardStates";
import { goalNameOf, useGoalSearches } from "../hooks/useGoalSearches";
import { useMediaQuery } from "../hooks/useMediaQuery";
import { sameQuery, useRecentSearches } from "../hooks/useRecentSearches";
import { useSavedSearches } from "../hooks/useSavedSearches";
import type { LookupHandle } from "../languageTools/LookupLayer";
import { usePendingRender } from "../local/copy";
import { convertAhead } from "../local/pandoc";
import { loginPath } from "../login";
import { prepareNextCard } from "../nextCard";
import { useDraftStore } from "../noteDrafts";
import { askNotesBefore } from "../notesBefore";
import { SAMPLE_TAG, STARTERS, type StarterParser } from "../onboarding";
import {
  CARD_ZOOMS,
  PAGE_WIDTH_LABELS,
  PAGE_WIDTHS,
  PAGES_PER_ROW,
  PAGES_PER_ROW_LABELS,
  setCardZoom,
  setPageWidth,
  setPagesPerRow,
  useCardZoom,
  usePageWidth,
  usePagesPerRow,
  useReadAloud,
  useReviewTagTarget,
  useShowReviewTimer,
  useSwipeToRate,
  useVimKeybindings,
  type ReviewTagTarget,
} from "../preferences";
import { useCaptureTags } from "../quickCapture";
import { quoteSearchString } from "../searchCompletion";
import { swipeRating, useSwipeToRate as useCardSwipe, type SwipeOffset } from "../swipe";
import {
  type GetReviewCardResponse,
  type SpeechItem,
  type NoteResponse,
  type Rating,
  type ReviewConfig,
  type ReviewFilter,
  type ReviewHistoryResponse,
  type StatisticsResponse,
  type SubmitStudyActionRequest,
} from "../types/spares";
import { rememberReviewWidth } from "../typst/width";
import {
  backPath,
  backWebPath,
  errorMessage,
  formatDuration,
  formatNoteId,
  keepShown,
  noteChangedSince,
  sectionLabel,
  topicTags,
} from "../utils";

/** A wait of `ms` milliseconds, like "4m 05s". */
function formatWait(ms: number): string {
  const seconds = Math.max(0, Math.ceil(ms / 1000));
  const minutes = Math.floor(seconds / 60);
  return minutes > 0 ? `${minutes}m ${String(seconds % 60).padStart(2, "0")}s` : `${seconds}s`;
}

type Phase =
  | "landing"
  | "submitting"
  | "loading"
  | "rendering"
  | "front"
  | "back"
  | "waiting"
  // A timebox is over (`queue.timebox`), until the next one is started
  | "timebox"
  | "done"
  | "error";
type FilterMode = "query" | "tagName" | "tagId";
const filterInputStyle: React.CSSProperties = {
  padding: "8px 12px",
  fontSize: 14,
};

const FILTER_MODES: { mode: FilterMode; label: string; placeholder: string }[] = [
  {
    mode: "query",
    label: "Query",
    placeholder: "Filter cards due today, e.g. (tag=a limit=5) or tag=b…",
  },
  { mode: "tagName", label: "Tag name", placeholder: "Filtered tag name" },
  { mode: "tagId", label: "Tag id", placeholder: "Filtered tag id" },
];

// The note editor (CodeMirror) is only needed once a note is opened, so it is loaded separately
const loadNoteDetail = () => import("../components/NoteDetail");
const NoteDetail = lazy(loadNoteDetail);
const NewNoteForm = lazy(() => import("../components/NewNoteForm"));
// Dictionary lookup, only for the cards of the `markdown-language-tools` parser
const LookupLayer = lazy(() => import("../languageTools/LookupLayer"));
const LANGUAGE_TOOLS_PARSER = "markdown-language-tools";

const actionButton: React.CSSProperties = { padding: "6px 10px", fontSize: 13 };

/** Text, border and background colours for a family of buttons, so each family is recognizable at a glance. Defined in index.css. */
interface Tone {
  fg: string;
  border: string;
  bg: string;
}

const TONES = {
  red: {
    fg: "var(--tone-red-fg)",
    border: "var(--tone-red-border)",
    bg: "var(--tone-red-bg)",
  },
  orange: {
    fg: "var(--tone-orange-fg)",
    border: "var(--tone-orange-border)",
    bg: "var(--tone-orange-bg)",
  },
  green: {
    fg: "var(--tone-green-fg)",
    border: "var(--tone-green-border)",
    bg: "var(--tone-green-bg)",
  },
  blue: {
    fg: "var(--tone-blue-fg)",
    border: "var(--tone-blue-border)",
    bg: "var(--tone-blue-bg)",
  },
  purple: {
    fg: "var(--tone-purple-fg)",
    border: "var(--tone-purple-border)",
    bg: "var(--tone-purple-bg)",
  },
  teal: {
    fg: "var(--tone-teal-fg)",
    border: "var(--tone-teal-border)",
    bg: "var(--tone-teal-bg)",
  },
  gray: {
    fg: "var(--tone-gray-fg)",
    border: "var(--tone-gray-border)",
    bg: "var(--tone-gray-bg)",
  },
} satisfies Record<string, Tone>;

function toned(tone: Tone, base: React.CSSProperties = actionButton): React.CSSProperties {
  return {
    ...base,
    color: tone.fg,
    background: tone.bg,
    border: `1px solid ${tone.border}`,
    borderRadius: 4,
    cursor: "pointer",
  };
}

const RATING_TONES: Record<string, Tone> = {
  again: TONES.red,
  hard: TONES.orange,
  good: TONES.green,
  easy: TONES.blue,
  seen: TONES.teal,
};

/** The tag the review page's T box offers, the last one given, kept in this browser. */
const LAST_TAG_KEY = "spares_review_last_tag";

function lastTag(): string {
  try {
    return localStorage.getItem(LAST_TAG_KEY) ?? "";
  } catch {
    return "";
  }
}

function rememberTag(tag: string): void {
  try {
    localStorage.setItem(LAST_TAG_KEY, tag);
  } catch {
    // Without storage, the next box starts empty
  }
}

/** Colours a rating by its name, falling back to its position from worst (red) to best (blue). */
function ratingTone(rating: Rating, index: number, count: number): Tone {
  const named = RATING_TONES[rating.description.toLowerCase()];
  if (named) return named;
  const scale = [TONES.red, TONES.orange, TONES.green, TONES.blue];
  return scale[Math.round((index / Math.max(1, count - 1)) * (scale.length - 1))];
}

/** A labelled row of related actions, set apart by a coloured rule on its left. */
function ActionGroup({
  label,
  tone,
  children,
}: {
  label: string;
  tone: Tone;
  children: React.ReactNode;
}) {
  return (
    <div style={{ borderLeft: `3px solid ${tone.border}`, paddingLeft: 10 }}>
      <div style={{ ...sectionLabel, color: tone.fg, marginBottom: 4 }}>{label}</div>
      <div
        style={{
          display: "flex",
          gap: 8,
          flexWrap: "wrap",
          alignItems: "center",
        }}
      >
        {children}
      </div>
    </div>
  );
}

// A label and the controls it names, kept on one line when an action group wraps. The right
// margin spaces it from the next cluster without indenting a cluster that starts a line.
const controlCluster: React.CSSProperties = {
  display: "inline-flex",
  gap: 8,
  alignItems: "center",
  whiteSpace: "nowrap",
  marginRight: 8,
};

// Hides a rendered side without changing its width, so a Typst side compiled for the hidden
// viewer's width is not recompiled when it is shown.
const hiddenSide: React.CSSProperties = {
  height: 0,
  overflow: "hidden",
  visibility: "hidden",
};

/** The flipped card while swipes rate it: following the finger, and its `touch-action` leaving the
    browser only the gestures that don't rate (vertical scrolling, unless swiping up rates). */
function swipeStyle(
  enabled: boolean,
  canSwipeUp: boolean,
  offset: SwipeOffset,
): React.CSSProperties | undefined {
  if (!enabled) return undefined;
  const moving = offset.x !== 0 || offset.y !== 0;
  return {
    position: "relative",
    touchAction: canSwipeUp ? "pinch-zoom" : "pan-y pinch-zoom",
    transform: moving
      ? `translate(${offset.x}px, ${offset.y}px) rotate(${offset.x / 40}deg)`
      : undefined,
    // Snaps back when let go, but follows the finger without lag
    transition: moving ? "none" : "transform 150ms ease-out",
  };
}

/** The colour a card being swiped takes on, of the rating letting go would give, strongest once
    past the threshold. */
function SwipeTint({ tone, label, progress }: { tone: Tone; label: string; progress: number }) {
  const past = progress >= 1;
  return (
    <>
      <div
        aria-hidden
        style={{
          position: "absolute",
          inset: 0,
          zIndex: 1,
          pointerEvents: "none",
          borderRadius: 4,
          background: tone.bg,
          border: `2px solid ${tone.border}`,
          opacity: past ? 0.7 : progress * 0.45,
        }}
      />
      {/* Its own layer, so it is readable over the card once letting go would rate */}
      <span
        aria-hidden
        style={{
          position: "absolute",
          top: 12,
          left: "50%",
          transform: "translateX(-50%)",
          zIndex: 2,
          pointerEvents: "none",
          color: tone.fg,
          fontWeight: 600,
          fontSize: 16,
          padding: "4px 12px",
          borderRadius: 4,
          background: "var(--bg)",
          border: `1px solid ${tone.border}`,
          boxShadow: "0 1px 4px rgb(0 0 0 / 0.15)",
          opacity: past ? 1 : Math.max(0, progress - 0.3),
        }}
      >
        {label}
      </span>
    </>
  );
}

/** The time an event happens at, for its handlers. */
function now(): number {
  return Date.now();
}

function msToSeconds(ms: number): number {
  return Math.max(0, Math.floor(ms / 1000));
}

/** When the current card's stopwatches started, and the durations recorded so far (`null` while running). */
interface Stopwatch {
  recallStart: number;
  recallMs: number | null;
  rateStart: number;
  rateMs: number | null;
}

/** Counts the recall time on the front, then the rate time on the back, as they would be submitted. */
function ReviewTimer({ stopwatch, flipped }: { stopwatch: Stopwatch; flipped: boolean }) {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    const id = setInterval(() => setNow(Date.now()), 250);
    return () => clearInterval(id);
  }, []);
  const recallMs = stopwatch.recallMs ?? now - stopwatch.recallStart;
  const rateMs = stopwatch.rateMs ?? now - stopwatch.rateStart;
  return (
    <span style={{ fontVariantNumeric: "tabular-nums" }}>
      Recall {formatDuration(msToSeconds(recallMs))}
      {flipped && <> · Rate {formatDuration(msToSeconds(rateMs))}</>}
    </span>
  );
}

/** Heuristic mirror of `spares_core::search::query_has_limit`. A false positive only means the snapshot endpoint reports the error. */
function queryHasLimit(query: string): boolean {
  return /(^|[\s(])limit\s*=/.test(query);
}

/** A card as it was when it was rated, to show again at once if the rating is undone. */
interface RatedCard {
  card: GetReviewCardResponse;
  /** The rating's event */
  eventId: number;
  recallMs: number;
  rateMs: number;
  typedAnswers: string[];
}

/**
 * A rating as sent: its request, which carries its `action_id`, and what showing the next card
 * needs once it is recorded. Sent again unchanged by Retry, so that a rating that went through
 * with its response lost is not recorded twice.
 */
interface RatingAttempt {
  request: SubmitStudyActionRequest;
  card: GetReviewCardResponse;
  recallMs: number;
  rateMs: number;
  typedAnswers: string[];
}

/** How long typing in the filter pauses before the next card for it is compiled. */
const PRECOMPILE_DELAY_MS = 500;

/** Identifies a filter as the user entered it, e.g. `query:tag=a`, for the date to bury its cards until. */
function filterKey(mode: FilterMode, input: string): string {
  return `${mode}:${input.trim()}`;
}

/**
 * The review filter for what is entered on the landing page, to compile its first card while the
 * filter is picked. `undefined` for a query with a limit, which starting the review makes a
 * snapshot of. A tag name is looked up.
 */
async function landingFilter(
  mode: FilterMode,
  rawInput: string,
): Promise<ReviewFilter | null | undefined> {
  const input = rawInput.trim();
  if (!input) return null;
  if (mode === "query") return queryHasLimit(input) ? undefined : { Query: input };
  if (mode === "tagName") return { FilteredTag: { tag_id: (await getTagByName(input)).id } };
  const id = Number(input);
  return Number.isInteger(id) ? { FilteredTag: { tag_id: id } } : undefined;
}

/** Prepares the next card in the background: a failure only means it isn't ready ahead of time. */
async function prepareNextCardQuietly(
  filter: ReviewFilter | null,
  shownCardId?: number,
): Promise<GetReviewCardResponse | null> {
  try {
    return await prepareNextCard(filter, shownCardId);
  } catch (e) {
    // E.g. a query still being typed, or no server
    if (!isNetworkError(e) && !(e instanceof ApiError)) console.error(e);
    return null;
  }
}

/** Border, padding and line heights of a due count card on the landing page. */
const DUE_CARD_HEIGHT = 2 + 12 + 26 + 16;

function initialFilter(params: URLSearchParams): {
  mode: FilterMode;
  input: string;
} {
  const tagId = params.get("tagId");
  if (tagId !== null) return { mode: "tagId", input: tagId };
  const tagName = params.get("tagName");
  if (tagName !== null) return { mode: "tagName", input: tagName };
  return { mode: "query", input: params.get("query") ?? "" };
}

/** How long after a session ends its summary stays on the page before fading out. */
const SUMMARY_FADE_AFTER_MS = 60 * 60 * 1000;

/** Inverse of `initialFilter`, so a session's URL can be bookmarked to prefill the same filter.
    `start` in the URL as well starts reviewing it at once, as the command palette links it. */
function filterParams(mode: FilterMode, input: string): URLSearchParams {
  return input ? new URLSearchParams({ [mode]: input }) : new URLSearchParams();
}

interface RecentFilter {
  mode: FilterMode;
  input: string;
}

/** What a session reviews, shown above its cards when nothing more specific was resolved for it. */
function describeFilter(mode: FilterMode, input: string): string {
  if (!input) return "Reviewing all due cards";
  if (mode === "query") return `Reviewing \`${input}\``;
  if (mode === "tagName") return `Reviewing filtered tag \`${input}\``;
  return `Reviewing filtered tag with id ${input}`;
}

const RECENT_FILTER_PREFIX: Record<FilterMode, string> = {
  query: "",
  tagName: "tag: ",
  tagId: "tag id: ",
};
const sameFilter = (a: RecentFilter, b: RecentFilter) => a.mode === b.mode && a.input === b.input;

export default function ReviewPage() {
  const { newNoteDraft } = useDraftStore();
  const { credentials } = useAuth();
  const navigate = useNavigate();
  const { stateName } = useCardStates();

  const [phase, setPhase] = useState<Phase>("landing");
  const loadingCard = phase === "submitting" || phase === "loading" || phase === "rendering";
  const loadingPaint = useRef<Promise<void> | null>(null);
  // Give even an immediately ready card one loading frame. Fetch and render throughout.
  useLayoutEffect(() => {
    if (!loadingCard) return;
    let frame: number;
    let afterFrame: ReturnType<typeof setTimeout> | undefined;
    loadingPaint.current = new Promise<void>((resolve) => {
      frame = requestAnimationFrame(() => {
        // The next task runs after this frame's rendering steps.
        afterFrame = setTimeout(resolve, 0);
      });
    });
    return () => {
      cancelAnimationFrame(frame);
      clearTimeout(afterFrame);
      loadingPaint.current = null;
    };
  }, [loadingCard]);
  const [card, setCard] = useState<GetReviewCardResponse | null>(null);
  // Bumped when the card is refreshed in place, since its rendered files keep their paths when the
  // note is rendered again
  const [cardVersion, setCardVersion] = useState(0);
  // Bumped each time a card is shown anew, even the one shown before, so its front is rendered again
  const [showing, setShowing] = useState(0);
  // Whether the card was ready before it was needed, so it shows without the loading page
  const [cardWasReady, setCardWasReady] = useState(false);
  // What is left of the review, when it was counted again after the card was shown
  const [left, setLeft] = useState<Pick<
    GetReviewCardResponse,
    "card_id" | "cards_left_by_state" | "time_estimate"
  > | null>(null);
  // What was typed into each blank of the card's typed answer
  const [typedAnswers, setTypedAnswers] = useState<string[]>([]);
  const audioPlayer = useAudioPlayer();
  // What the card plays, without its text to read aloud if that is turned off
  const readAloud = useReadAloud();
  const cardAudio = useMemo(
    () => (readAloud ? card?.audio : withoutSpeech(card?.audio)),
    [card, readAloud],
  );
  const [sessionRatings, setRatings] = useState<Rating[]>([]);
  const [readRatings, setReadRatings] = useState<Rating[]>([]);
  // A read-only card is rated Seen, by the `read` scheduler
  const ratings = card?.read_only ? readRatings : sessionRatings;
  // The T box: a tag for the card shown, or its note
  const [tagBox, setTagBox] = useState<{ tag: string; target: ReviewTagTarget } | null>(null);
  const [tagSuggestions, setTagSuggestions] = useState<string[]>([]);
  const reviewTagTarget = useReviewTagTarget();
  const tagListId = useId();
  const [config, setConfig] = useState<ReviewConfig | null>(null);
  const [error, setError] = useState<string | null>(null);
  // A query that can't be searched, marked in the box it was typed in
  const [queryError, setQueryError] = useState<SearchInputError | null>(null);
  const [status, setStatus] = useState<string | null>(null);
  // The status shown in full on phones, where it is otherwise cut to one line. A new status starts cut.
  const [expandedStatus, setExpandedStatus] = useState<string | null>(null);
  const statusExpanded = status !== null && expandedStatus === status;
  // Shown from the last visit while they are refetched, so the landing page appears straight away
  const [statistics, setStatistics] = useState<StatisticsResponse | null>(
    () => (credentials && cachedTodayStatistics(credentials.schedulerName)) ?? null,
  );
  const [history, setHistory] = useState<ReviewHistoryResponse | null>(
    () => cachedReviewHistory() ?? null,
  );
  // The back is rendered hidden once the front is done, so Show Answer only has to reveal it
  const [frontRendered, setFrontRendered] = useState(false);
  const onFrontRendered = useCallback(() => setFrontRendered(true), []);

  // Filter, resolved once per session like the CLI's `resolve_filtered_tag_id`. Prefilled from
  // `?tagId=`, `?tagName=` or `?query=`, e.g. by a tag's Review link, and written back on start.
  const [searchParams, setSearchParams] = useSearchParams();
  const [filterMode, setFilterMode] = useState<FilterMode>(() => initialFilter(searchParams).mode);
  const [filterInput, setFilterInput] = useState(() => initialFilter(searchParams).input);
  const [activeFilter, setActiveFilter] = useState<ReviewFilter | undefined>(undefined);
  const [sessionInfo, setSessionInfo] = useState<string | null>(null);
  // The search of a session `sessionInfo` names by its goal or saved search, and whether it's shown
  const [sessionSearch, setSessionSearch] = useState<string | null>(null);
  const [showSessionSearch, setShowSessionSearch] = useState(false);
  // The searches saved on the Notes and Cards pages, to review the cards they find in one click
  const savedSearches = useSavedSearches();
  // The goals of the settings and their parts, likewise
  const goals = useGoalSearches();
  const recentFilters = useRecentSearches<RecentFilter>("spares_review_recent_filters", sameFilter);
  /** What a query is called when it is a goal's (or part's) or a saved search. */
  const searchName = (query: string): string | undefined => {
    const goal = goalNameOf(goals, query);
    if (goal) return `goal “${goal}”`;
    const saved = savedSearches.saved.find((s) => sameQuery(s.query, query));
    return saved && `saved search “${saved.name}”`;
  };
  const filterInputRef = useRef<HTMLInputElement>(null);
  // Find in queue, for the filter typed. Open when its query is in the URL, e.g. from a bookmark.
  const [showQueue, setShowQueue] = useState(() => searchParams.has("match"));

  // Side panels
  const [panelNote, setPanelNote] = useState<NoteResponse | null>(null);
  // A new note written beside the card (n), started with the reviewed note's parser and tags, or
  // the new note left unfinished before. It stays open from card to card.
  const [newNotePanel, setNewNotePanel] = useState<{
    start?: NewNoteStart;
    firstReview?: boolean;
  } | null>(null);
  const [emptyCollection, setEmptyCollection] = useState(false);
  const [openingFirst, setOpeningFirst] = useState(false);
  const nextDueDate = Object.keys(statistics?.due_count_by_date ?? {}).sort()[0];

  useEffect(() => {
    let current = true;
    if (statistics && Object.values(statistics.card_count_by_state).every((count) => count === 0)) {
      countNotes().then((count) => {
        if (current) setEmptyCollection(count === 0);
      }, console.error);
    }
    return () => {
      current = false;
    };
  }, [statistics]);

  /** The collection's parser `name`, which is added if it has none, as a new one has none. */
  async function ensureParser(name: string) {
    const find = async () => (await listParsers(1, 1000)).find((parser) => parser.name === name);
    const parser = await find();
    if (parser) return parser;
    try {
      return await createParser(name);
    } catch (error) {
      // Added meanwhile, e.g. by another tab
      const added = await find();
      if (!added) throw error;
      return added;
    }
  }

  async function openFirstNote(parserName: StarterParser = "markdown") {
    setOpeningFirst(true);
    try {
      const parser = await ensureParser(parserName);
      const starter = STARTERS.find((s) => s.parser === parserName);
      setNewNotePanel({
        firstReview: true,
        start: newNoteDraft.load()
          ? undefined
          : { parserId: parser.id, data: starter?.first ?? "" },
      });
    } catch (error) {
      setError(errorMessage(error));
      setPhase("error");
    } finally {
      setOpeningFirst(false);
    }
  }
  const [noteLoading, setNoteLoading] = useState(false);
  const notePanelRef = useRef<HTMLDivElement>(null);
  const newNotePane = useRef<NotePaneHandle>(null);
  const answerBarRef = useRef<HTMLDivElement>(null);
  // The flipped card, which swiping rates on touchscreens
  const backSideRef = useRef<HTMLDivElement>(null);
  const swipeEnabled = useSwipeToRate();
  // A note written with `c` while reviewing starts with the card's note's tags
  useCaptureTags(card ? topicTags(card.tags) : null);
  const [keywordResults, setKeywordResults] = useState<{
    keyword: string;
    notes: NoteResponse[];
  } | null>(null);
  const [dueDatePicker, setDueDatePicker] = useState<"card" | "note" | null>(null);
  const [dueDateValue, setDueDateValue] = useState("");
  // Asking for the date to bury cards until: to bury the card once it is picked, or only to change it
  const [buryUntilPicker, setBuryUntilPicker] = useState<"bury" | "change" | null>(null);
  const [buryUntilValue, setBuryUntilValue] = useState("");

  // Session summary
  const [reviewedCount, setReviewedCount] = useState(0);
  const [sessionRecallMs, setSessionRecallMs] = useState(0);
  const [sessionRateMs, setSessionRateMs] = useState(0);
  const [sessionStart, setSessionStart] = useState<number | null>(null);
  const [sessionEnd, setSessionEnd] = useState<number | null>(null);
  // Whether the session has shown a card, so one that failed to start, e.g. on a query error, has no summary
  const [sessionShowedCard, setSessionShowedCard] = useState(false);
  // The summary fades out an hour after the session ends, then is gone until the next one
  const [summaryFade, setSummaryFade] = useState<"shown" | "fading" | "gone">("shown");
  // Whether auto advance (`queue.auto_advance`) is on for this session, which `a` turns off and on
  const [autoAdvanceOn, setAutoAdvanceOn] = useState(true);
  // Whether the page has the focus, without which auto advance waits
  const [pageFocused, setPageFocused] = useState(() => document.hasFocus());
  // The timebox under way (`queue.timebox`): when it started and the cards rated in it
  const timebox = useRef({ start: 0, cards: 0 });
  // The timebox just over, shown until the next is started
  const [timeboxOver, setTimeboxOver] = useState<{
    cards: number;
    ms: number;
  } | null>(null);
  // When the next learning card can be shown, while waiting for it with nothing else to review
  const [waitingUntil, setWaitingUntil] = useState<number | null>(null);
  const [, setWaitTick] = useState(0);

  // Stopwatches. A duration is `null` until it is recorded, as in the CLI.
  const recallStart = useRef(0);
  const recallDuration = useRef<number | null>(null);
  const rateStart = useRef(0);
  const rateDuration = useRef<number | null>(null);
  // Copied from the refs above whenever they change, for the on-screen timer
  const [stopwatch, setStopwatch] = useState<Stopwatch | null>(null);
  const showTimer = useShowReviewTimer();
  const syncStopwatch = useCallback(
    () =>
      setStopwatch({
        recallStart: recallStart.current,
        recallMs: recallDuration.current,
        rateStart: rateStart.current,
        rateMs: rateDuration.current,
      }),
    [],
  );
  useLayoutEffect(() => {
    if (phase !== "rendering" || !frontRendered) return;
    let current = true;
    const painted = cardWasReady ? Promise.resolve() : loadingPaint.current;
    painted?.then(() => {
      if (!current) return;
      recallStart.current = Date.now();
      recallDuration.current = null;
      rateDuration.current = null;
      syncStopwatch();
      setPhase("front");
    });
    return () => {
      current = false;
    };
  }, [phase, frontRendered, cardWasReady, syncStopwatch]);

  // Phones collapse the less common actions so the card and ratings get the screen
  const isNarrow = useMediaQuery("(max-width: 640px)");
  // Laptops and wider have room for the note editor beside the card rather than below it
  const isWide = useMediaQuery("(min-width: 1100px)");

  const lastEventId = useRef<number | null>(null);
  const lastActionWasRating = useRef(false);
  // The card rated last, while its rating is `lastEventId`, so that undoing the rating shows it again
  // at once
  const ratedCard = useRef<RatedCard | null>(null);
  // An undo sent in the background, resolving to whether it went through. Actions wait for it, so
  // that they don't act on what it hasn't reverted yet.
  const pendingUndo = useRef<Promise<boolean> | null>(null);
  // The card likely to come after `after`, the card shown, ready to show at once
  const readyCard = useRef<{ after: number; card: GetReviewCardResponse } | null>(null);
  // A rating, or another action that moves on to the next card, being sent while the review shows
  // that card or its loading page. One is sent at a time.
  const pendingRating = useRef<Promise<void> | null>(null);
  // The rating whose sending failed, while its error shows, for Retry to send again
  const failedRating = useRef<RatingAttempt | null>(null);
  // Shortcuts pressed meanwhile, to run once it is recorded
  const queuedKeys = useRef<string[]>([]);
  // Bumped after a rating, so that the shortcuts pressed meanwhile run
  const [, setRatingsDone] = useState(0);
  // Bumped by each card load, and by showing a card without one, so that an earlier load still
  // under way doesn't replace the card shown
  const loadGeneration = useRef(0);
  // The filter as entered, so the date to bury cards until is read again for each session
  const [sessionKey, setSessionKey] = useState(() => filterKey("query", ""));
  const [buryUntil, setBuryUntil] = useBuryUntilDate(sessionKey);
  // The undo event that Redo reverses, and whether it undid a rating. Any new action clears it.
  const [lastUndo, setLastUndo] = useState<{
    eventId: number;
    wasRating: boolean;
    ratedCardId: number | null;
    // The undone rating's card, to undo its redo at once
    rated: RatedCard | null;
  } | null>(null);
  // The card rated last, for Previous Card Info. `version` is bumped on every rating so the panel
  // refetches even when the same card comes back, e.g. during relearning.
  const [previousCard, setPreviousCard] = useState<{
    id: number;
    version: number;
  } | null>(null);
  const [showPreviousCardInfo, setShowPreviousCardInfo] = useState(false);
  // Find in queue, during a session, for its filter
  const [showFindInQueue, setShowFindInQueue] = useState(false);
  // The card whose image occlusions are shown without masks, on its back. Any other card or side
  // closes them, so the next card starts with its masks.
  const [unmaskedCard, setUnmaskedCard] = useState<GetReviewCardResponse | null>(null);

  const tagId =
    activeFilter && "FilteredTag" in activeFilter ? activeFilter.FilteredTag.tag_id : null;

  /** Clears what belongs to the card shown, before another is. Returns the new load's generation. */
  const leaveCard = useCallback(() => {
    failedRating.current = null;
    readyCard.current = null;
    setLeft(null);
    setShowing((n) => n + 1);
    setFrontRendered(false);
    setTypedAnswers([]);
    setPanelNote(null);
    setKeywordResults(null);
    setDueDatePicker(null);
    setBuryUntilPicker(null);
    // It would tag the next card
    setTagBox(null);
    return ++loadGeneration.current;
  }, []);

  const loadCard = useCallback(
    async (filter: ReviewFilter | undefined, supplied?: GetReviewCardResponse | null) => {
      const generation = leaveCard();
      setCardWasReady(false);
      setPhase("loading");
      try {
        const next = supplied === undefined ? await postReview(filter) : supplied;
        if (generation !== loadGeneration.current) return;
        if (!next) {
          const availableAt = await nextReviewAvailableAt(filter);
          if (generation !== loadGeneration.current) return;
          if (availableAt) {
            setCard(null);
            setWaitingUntil(Date.parse(availableAt));
            setPhase("waiting");
            return;
          }
        }
        if (!next) {
          setCard(null);
          setSessionEnd(Date.now());
          setPhase("done");
          return;
        }
        setCard(next);
        setSessionShowedCard(true);
        setFrontRendered(!!next.cli);
        setPhase("rendering");
      } catch (e) {
        if (generation !== loadGeneration.current) return;
        setError(errorMessage(e));
        if (filter && "Query" in filter && e instanceof ApiError && e.span) {
          setQueryError({ query: filter.Query, span: e.span });
          setPhase("landing");
          return;
        }
        setPhase("error");
      }
    },
    [leaveCard],
  );

  // Autoplays the clips and text each side shows, as the card is shown and flipped. Replay plays
  // both.
  const { play: playAudio, stop: stopAudio } = audioPlayer;
  useEffect(() => {
    if (!card || (phase !== "front" && phase !== "back")) {
      stopAudio();
      return;
    }
    const items = phase === "front" ? cardAudio?.front : cardAudio?.back;
    if (items?.length) playAudio(items);
    else stopAudio();
  }, [card, cardAudio, phase, playAudio, stopAudio]);
  const replayAudio = useCallback(() => {
    if (!cardAudio) return;
    playAudio(phase === "back" ? [...cardAudio.front, ...cardAudio.back] : cardAudio.front);
  }, [cardAudio, phase, playAudio]);
  const playAudioClip = useCallback((path: string) => playAudio([path]), [playAudio]);
  // The documents of the card's sides shown as HTML, which dictionary lookup listens on
  const isLanguageCard = getBaseParserName(card?.parser_name) === LANGUAGE_TOOLS_PARSER;
  const [frontDocument, setFrontDocument] = useState<Document | null>(null);
  const [backDocument, setBackDocument] = useState<Document | null>(null);
  const lookupDocs = useMemo(() => [frontDocument, backDocument], [frontDocument, backDocument]);
  const lookupRef = useRef<LookupHandle>(null);
  const speakWord = useCallback((item: SpeechItem) => audioPlayer.play([item]), [audioPlayer]);

  const refreshStatistics = useCallback(() => {
    if (!credentials) return Promise.resolve();
    getReviewHistory().then(setHistory).catch(console.error);
    return getTodayStatistics(credentials.schedulerName).then(setStatistics).catch(console.error);
  }, [credentials]);

  useEffect(() => {
    if (!credentials) {
      navigate(loginPath());
      return;
    }
    getSchedulerRatings(credentials.schedulerName).then(setRatings).catch(console.error);
    getSchedulerRatings(READ_SCHEDULER).then(setReadRatings).catch(console.error);
    getReviewConfig().then(setConfig).catch(console.error);
    refreshStatistics();
  }, [credentials, navigate, refreshStatistics]);

  // While waiting for a learning card, count down to it and then show it
  useEffect(() => {
    if (phase !== "waiting" || waitingUntil === null) return;
    const tick = setInterval(() => setWaitTick((t) => t + 1), 1000);
    const show = setTimeout(() => loadCard(activeFilter), Math.max(0, waitingUntil - Date.now()));
    return () => {
      clearInterval(tick);
      clearTimeout(show);
    };
  }, [phase, waitingUntil, loadCard, activeFilter]);

  // Fade the summary out an hour after the session ends. Checked again when the page is shown,
  // since timers don't count time the computer was asleep.
  useEffect(() => {
    if (sessionEnd === null) return;
    const fadeAt = sessionEnd + SUMMARY_FADE_AFTER_MS;
    const check = () => {
      if (Date.now() >= fadeAt) setSummaryFade((f) => (f === "shown" ? "fading" : f));
    };
    const timer = setTimeout(check, Math.max(0, fadeAt - Date.now()));
    document.addEventListener("visibilitychange", check);
    return () => {
      clearTimeout(timer);
      document.removeEventListener("visibilitychange", check);
    };
  }, [sessionEnd]);

  // Refresh the day's statistics whenever the session ends
  useEffect(() => {
    if (phase === "done") refreshStatistics();
  }, [phase, refreshStatistics]);

  // After an undo, redo or sync from the navbar, which may have changed the card to show (e.g.
  // undone a rating) and the day's statistics, fetch them again. Not while a note is open in the
  // panel, whose unsaved edits loading a card would discard.
  const reloadState = useRef({ panelNote, phase, activeFilter });
  useEffect(() => {
    reloadState.current = { panelNote, phase, activeFilter };
  }, [panelNote, phase, activeFilter]);
  useEffect(
    () =>
      onDataChanged(() => {
        const { panelNote, phase, activeFilter } = reloadState.current;
        refreshStatistics();
        if (
          panelNote === null
          && (phase === "front" || phase === "back" || phase === "waiting" || phase === "done")
        )
          loadCard(activeFilter);
      }),
    [refreshStatistics, loadCard],
  );

  async function startReview(mode: FilterMode, rawInput: string) {
    setPhase("loading");
    setError(null);
    setQueryError(null);
    setSessionInfo(null);
    setShowSessionSearch(false);
    const input = rawInput.trim();
    // A goal's or saved search is called by its name, with the search one click away
    const named = mode === "query" ? searchName(input) : undefined;
    const subject = named ?? `\`${input}\``;
    let filter: ReviewFilter | undefined;
    let info: string | null = null;
    try {
      if (mode === "query" && input) {
        if (queryHasLimit(input)) {
          const snapshot = await createReviewSnapshot(input);
          filter = { FilteredTag: { tag_id: snapshot.tag_id } };
          info = `Reviewing ${subject} as filtered tag \`${snapshot.tag_name}\` (${snapshot.rebuilt ? "built for today" : "resumed from earlier today"}, ${snapshot.card_count} cards left)`;
        } else {
          filter = { Query: input };
        }
      } else if (mode === "tagName" && input) {
        const tag = await getTagByName(input);
        filter = { FilteredTag: { tag_id: tag.id } };
        info = `Reviewing filtered tag \`${tag.name}\``;
      } else if (mode === "tagId" && input) {
        const id = Number(input);
        if (!Number.isInteger(id)) throw new Error(`Invalid tag id: ${input}`);
        filter = { FilteredTag: { tag_id: id } };
      }
    } catch (e) {
      setError(errorMessage(e));
      if (mode === "query" && e instanceof ApiError && e.span) {
        setQueryError({ query: input, span: e.span });
        setPhase("landing");
        return;
      }
      setPhase("error");
      return;
    }
    setSessionInfo(info ?? (named ? `Reviewing ${named}` : describeFilter(mode, input)));
    setSessionSearch(named ? input : null);
    setSessionKey(filterKey(mode, input));
    if (input) recentFilters.save({ mode, input });
    setSearchParams(
      (prev) => {
        const params = filterParams(mode, input);
        // Find in queue's query stays for when the session ends
        const match = prev.get("match");
        if (match) params.set("match", match);
        return params;
      },
      { replace: true },
    );
    setActiveFilter(filter);
    setReviewedCount(0);
    setSessionRecallMs(0);
    setSessionRateMs(0);
    setSessionStart(Date.now());
    timebox.current = { start: Date.now(), cards: 0 };
    setTimeboxOver(null);
    setSessionEnd(null);
    setSessionShowedCard(false);
    setSummaryFade("shown");
    lastEventId.current = null;
    lastActionWasRating.current = false;
    ratedCard.current = null;
    setLastUndo(null);
    loadCard(filter);
  }

  /** Adds a sample note in each markup, tagged `sample`, and reviews them. */
  async function addSampleNotes() {
    setOpeningFirst(true);
    try {
      for (const starter of STARTERS) {
        const parser = await ensureParser(starter.parser);
        const [note] = await createNotes(parser.id, [
          {
            data: starter.sample,
            keywords: [],
            tags: [SAMPLE_TAG],
            is_suspended: false,
            custom_data: {},
          },
        ]);
        await renderNote(note.id);
      }
      setEmptyCollection(false);
      setStatus(
        `Added ${STARTERS.length} sample notes, tagged ${SAMPLE_TAG}: delete them from the Notes page with tag=${SAMPLE_TAG}.`,
      );
      void refreshStatistics();
      void startReview("query", `tag=${SAMPLE_TAG}`);
    } catch (error) {
      setError(errorMessage(error));
      setPhase("error");
    } finally {
      setOpeningFirst(false);
    }
  }

  // `&start` starts the filter in the URL, then is dropped so a reload doesn't start it again
  const startParam = searchParams.has("start");
  const startFromUrl = useEffectEvent(() => {
    const { mode, input } = initialFilter(searchParams);
    setFilterMode(mode);
    setFilterInput(input);
    void startReview(mode, input);
  });
  useEffect(() => {
    // After this render, as starting changes the page's state
    if (startParam) queueMicrotask(startFromUrl);
  }, [startParam]);

  /**
   * Leaves the session for the landing page, which shows its summary above the day's statistics,
   * keeping the current filter prefilled to edit.
   */
  function switchQuery() {
    // The card of a rating still being sent isn't shown after all
    loadGeneration.current += 1;
    if (sessionEnd === null) setSessionEnd(now());
    setStatus(null);
    setPanelNote(null);
    // Its text is kept as a draft, restored the next time a new note is opened
    setNewNotePanel(null);
    setKeywordResults(null);
    setDueDatePicker(null);
    setTagBox(null);
    refreshStatistics();
    setPhase("landing");
  }

  function showAnswer() {
    // Recall may already be recorded if the note was opened before flipping
    if (recallDuration.current === null) {
      const d = now() - recallStart.current;
      recallDuration.current = d;
      setSessionRecallMs((ms) => ms + d);
    }
    rateStart.current = now();
    rateDuration.current = null;
    syncStopwatch();
    setUnmaskedCard(null);
    setPhase("back");
  }

  /**
   * Shows the card likely to come next at once, if it is ready, while the action that leads to it is
   * sent, and returns it. `keepOrReplace` then checks it against the review.
   */
  function showReadyCard(): GetReviewCardResponse | null {
    const ready = readyCard.current;
    if (!card || ready?.after !== card.card_id) return null;
    leaveCard();
    setCardWasReady(true);
    setCard(ready.card);
    setFrontRendered(!!ready.card.cli);
    setPhase("rendering");
    return ready.card;
  }

  /**
   * Keeps `shown`, which `showReadyCard` showed as load `generation`, with what is left now, if
   * the review still has it. Otherwise (e.g. the rating buried it) shows `next`, what it has instead.
   */
  function keepOrReplace(
    shown: GetReviewCardResponse,
    generation: number,
    next: GetReviewCardResponse | null,
  ) {
    if (generation !== loadGeneration.current) return;
    if (next?.card_id === shown.card_id && next.note_updated_at === shown.note_updated_at) {
      setLeft(next);
      return;
    }
    // Keys pressed for the card that goes aren't for the one that comes
    queuedKeys.current = queuedKeys.current.filter((key) => key === "u");
    loadCard(activeFilter, next);
  }

  /** Runs `send` as the one action being sent (see `pendingRating`). */
  async function sendAlone(send: () => Promise<void>) {
    const sending = send();
    pendingRating.current = sending;
    try {
      await sending;
    } finally {
      if (pendingRating.current === sending) pendingRating.current = null;
      setRatingsDone((n) => n + 1);
    }
  }

  /** Waits for the rating being sent, for an action on the card shown. False if that card went. */
  async function ratingWentThrough(): Promise<boolean> {
    const generation = loadGeneration.current;
    await pendingRating.current;
    return generation === loadGeneration.current;
  }

  /** Waits for an undo sent in the background. False if it failed, after which the review shows its next card again. */
  async function undoWentThrough(): Promise<boolean> {
    return (await pendingUndo.current) ?? true;
  }

  /** Sends a rating, and shows the next card once it is recorded, unless `shown` already is. */
  async function sendRating(
    attempt: RatingAttempt,
    shown: { card: GetReviewCardResponse; generation: number } | null = null,
  ) {
    const { request, card, recallMs, rateMs, typedAnswers } = attempt;
    const recallSeconds = msToSeconds(recallMs);
    const rateSeconds = msToSeconds(rateMs);
    try {
      const generation = loadGeneration.current;
      const res = await submitAction(request);
      setSessionRateMs((ms) => ms + rateMs);
      setReviewedCount((c) => c + 1);
      lastEventId.current = res.event_id;
      lastActionWasRating.current = true;
      ratedCard.current =
        res.event_id === null
          ? null
          : {
              card,
              eventId: res.event_id,
              recallMs,
              rateMs,
              typedAnswers,
            };
      setLastUndo(null);
      const ratedCardId = card.card_id;
      setPreviousCard((prev) => ({
        id: ratedCardId,
        version: (prev?.version ?? 0) + 1,
      }));
      // Shortened on phones, where it sits above the card
      setStatus(
        isNarrow
          ? `Previous card: Recall ${formatDuration(recallSeconds)} · Rate ${formatDuration(rateSeconds)}`
          : `Previous card — Recall Duration: ${formatDuration(recallSeconds)} · Rate Duration: ${formatDuration(rateSeconds)}`,
      );
      // At the end of a timebox, wait to go on before loading the next card, so its recall time
      // starts when it is shown
      timebox.current.cards += 1;
      if (shown) {
        // Without a card in the response, choosing one failed: the one shown stays
        if (res.next_review) keepOrReplace(shown.card, shown.generation, res.next_review.card);
        return;
      }
      const timeboxMs = Date.now() - timebox.current.start;
      if (config?.timebox && timeboxMs >= config.timebox * 1000) {
        setTimeboxOver({ cards: timebox.current.cards, ms: timeboxMs });
        setPhase("timebox");
        return;
      }
      loadCard(
        activeFilter,
        generation === loadGeneration.current ? res.next_review?.card : undefined,
      );
    } catch (e) {
      failedRating.current = attempt;
      setError(errorMessage(e));
      setPhase("error");
    }
  }

  async function rateNow(ratingId: number) {
    if (!card || !credentials || recallDuration.current === null) return;
    const rateMs = rateDuration.current ?? Date.now() - rateStart.current;
    const recallMs = recallDuration.current;
    failedRating.current = null;
    const timeboxDue =
      config?.timebox && Date.now() - timebox.current.start >= config.timebox * 1000;
    const shown = timeboxDue ? null : showReadyCard();
    if (!shown) setPhase("submitting");
    const generation = loadGeneration.current;
    if (!(await undoWentThrough())) return;
    const attempt: RatingAttempt = {
      request: {
        scheduler_name: card.read_only ? READ_SCHEDULER : credentials.schedulerName,
        action_id: newActionId(),
        next_review: timeboxDue
          ? undefined
          : {
              filter: activeFilter,
              include_front_html: true,
              prefer_card_id: shown?.card_id,
            },
        action: {
          Rate: {
            card_id: card.card_id,
            rating: ratingId,
            recall_duration: msToSeconds(recallMs),
            rate_duration: msToSeconds(rateMs),
            tag_id: tagId,
          },
        },
      },
      card,
      recallMs,
      rateMs,
      typedAnswers,
    };
    await sendRating(attempt, shown && { card: shown, generation });
  }

  async function rate(ratingId: number) {
    if (pendingRating.current) {
      // One at a time: the next card, if it is already flipped, is rated once this is recorded
      const index = ratings.findIndex((r) => r.id === ratingId);
      if (phase === "back") queuedKeys.current.push(String(index + 1));
      return;
    }
    await sendAlone(() => rateNow(ratingId));
  }

  const { offset: swipeOffset, canSwipeUp } = useCardSwipe(
    backSideRef,
    swipeEnabled && phase === "back" && !!card && !card.cli,
    (direction) => {
      const rating = swipeRating(ratings, direction);
      if (rating) void rate(rating.id);
    },
  );
  const swipedRating = swipeOffset.direction && swipeRating(ratings, swipeOffset.direction);
  const swipeTone =
    swipedRating && ratingTone(swipedRating, ratings.indexOf(swipedRating), ratings.length);

  /** Sends the rating that failed again, as it was, with its `action_id`. */
  async function retryRating() {
    const attempt = failedRating.current;
    if (!attempt) return;
    failedRating.current = null;
    setPhase("submitting");
    await sendRating(attempt);
  }

  /** Starts the next timebox and shows the next card. */
  function continueAfterTimebox() {
    timebox.current = { start: Date.now(), cards: 0 };
    setTimeboxOver(null);
    loadCard(activeFilter);
  }

  /** Runs an action that removes the current card from today's queue, then advances. */
  async function runCardAction(action: () => Promise<number | null>, message?: string) {
    if (!card || !(await ratingWentThrough())) return;
    await sendAlone(async () => {
      const shown = showReadyCard();
      if (!shown) setPhase("submitting");
      const generation = loadGeneration.current;
      if (!(await undoWentThrough())) return;
      try {
        lastEventId.current = await action();
      } catch (e) {
        setStatus(errorMessage(e));
        if (!shown) setPhase(phase);
        // The card is still in the review
        else if (generation === loadGeneration.current) {
          queuedKeys.current = [];
          loadCard(activeFilter);
        }
        return;
      }
      lastActionWasRating.current = false;
      setLastUndo(null);
      setStatus(message ?? null);
      if (!shown) {
        loadCard(activeFilter);
        return;
      }
      try {
        keepOrReplace(shown, generation, await postReview(activeFilter, shown.card_id));
      } catch (e) {
        // The card shown stays: its own rating says if the server can't be reached
        if (!isNetworkError(e) && !(e instanceof ApiError)) console.error(e);
      }
    });
  }

  function buryCard() {
    if (!card || !credentials) return;
    const { schedulerName } = credentials;
    const cardId = card.card_id;
    runCardAction(async () => {
      const res = await submitAction({
        scheduler_name: schedulerName,
        action_id: newActionId(),
        action: { Bury: { card_id: cardId } },
      });
      return res.event_id;
    }, "Card buried.");
  }

  function buryNote() {
    if (!card) return;
    runCardAction(async () => {
      const cards = await getCardsForNote(card.note_id);
      const ids = cards.filter((c) => c.special_state === null).map((c) => c.id);
      return (await updateCards({ selector: { Ids: ids }, special_state: "Buried" })).event_id;
    }, "Note buried.");
  }

  function buryUntilLaterToday() {
    if (!card) return;
    // `due` is used as the burial timestamp so buried cards come back in FIFO order
    runCardAction(
      async () =>
        (
          await updateCards({
            selector: { Ids: [card.card_id] },
            special_state: "BuriedUntilLaterToday",
            due: new Date().toISOString(),
          })
        ).event_id,
      "Card due date set to end of today.",
    );
  }

  function suspendCard() {
    if (!card) return;
    runCardAction(
      async () =>
        (
          await updateCards({
            selector: { Ids: [card.card_id] },
            special_state: "Suspended",
          })
        ).event_id,
      "Card suspended.",
    );
  }

  function suspendNote() {
    if (!card) return;
    runCardAction(async () => {
      const cards = await getCardsForNote(card.note_id);
      return (
        await updateCards({
          selector: { Ids: cards.map((c) => c.id) },
          special_state: "Suspended",
        })
      ).event_id;
    }, "Note suspended.");
  }

  function forget() {
    if (!card) return;
    runCardAction(
      async () => (await forgetCard(card.card_id)).event_id,
      "Card forgotten (scheduling reset).",
    );
  }

  function setDueDate(target: "card" | "note", due: Date, message = "Due date updated.") {
    if (!card) return;
    runCardAction(async () => {
      let ids = [card.card_id];
      if (target === "note") {
        // Only push sibling cards later, never pull them earlier
        const cards = await getCardsForNote(card.note_id);
        ids = cards.filter((c) => new Date(c.due) <= due).map((c) => c.id);
      }
      return (await updateCards({ selector: { Ids: ids }, due: due.toISOString() })).event_id;
    }, message);
  }

  function setDueDateFromPicker() {
    if (!dueDatePicker || !dueDateValue) return;
    // Midnight UTC of the picked date, matching the CLI's date prompt
    setDueDate(dueDatePicker, new Date(`${dueDateValue}T00:00:00Z`));
  }

  function setDueDateIn(target: "card" | "note") {
    if (!config) return;
    setDueDate(target, new Date(now() + config.set_card_due_date_duration * 1000));
  }

  /** Pushes the card past the session's bury-until date, e.g. an exam's, asking for it if unset. */
  function buryCardUntilDate() {
    if (!buryUntil) {
      openBuryUntilPicker("bury");
      return;
    }
    buryCardUntil(buryUntil);
  }

  function buryCardUntil(date: string) {
    setDueDate("card", dayAfter(date), `Card buried until after ${formatBuryUntil(date)}.`);
  }

  function openBuryUntilPicker(mode: "bury" | "change") {
    setBuryUntilValue(buryUntil ?? "");
    setBuryUntilPicker(mode);
  }

  function saveBuryUntil() {
    if (!buryUntilValue) return;
    setBuryUntil(buryUntilValue);
    setBuryUntilPicker(null);
    if (buryUntilPicker === "bury") buryCardUntil(buryUntilValue);
  }

  async function markNote() {
    if (!card || !config) return;
    if (!(await ratingWentThrough())) return;
    if (!(await undoWentThrough())) return;
    try {
      lastEventId.current = await tagNote(card.note_id, config.marked_tag_name);
      lastActionWasRating.current = false;
      setLastUndo(null);
      setStatus(`Note tagged \`${config.marked_tag_name}\`.`);
    } catch (e) {
      setStatus(errorMessage(e));
    }
  }

  function openTagBox() {
    setTagBox({ tag: lastTag(), target: reviewTagTarget });
    listManualTagNames().then(setTagSuggestions).catch(console.error);
  }

  /** Tags the card shown, or its note, then shows it again, e.g. as read-only now. */
  async function tagShown(tag: string, target: ReviewTagTarget) {
    if (!card || !tag) return;
    if (!(await ratingWentThrough())) return;
    if (!(await undoWentThrough())) return;
    try {
      lastEventId.current =
        target === "note"
          ? await tagNote(card.note_id, tag)
          : (
              await updateCards({
                selector: { Ids: [card.card_id] },
                tags: { ModifyTags: { tags_to_add: [tag], tags_to_remove: null } },
              })
            ).event_id;
      lastActionWasRating.current = false;
      setLastUndo(null);
      rememberTag(tag);
      setTagBox(null);
      await refreshCurrentCard(
        `${target === "card" ? "Card" : "Note"} tagged \`${tag}\`.`,
        "The card is no longer in this review. Advancing to next card.",
      );
    } catch (e) {
      setStatus(errorMessage(e));
    }
  }

  async function setCardFlag(flag: import("../types/spares").CardFlag) {
    if (!card) return;
    if (!(await ratingWentThrough())) return;
    if (!(await undoWentThrough())) return;
    const next = card.card_flag === flag ? "none" : flag;
    try {
      const res = await updateCards({
        selector: { Ids: [card.card_id] },
        flag: next,
      });
      lastEventId.current = res.event_id;
      lastActionWasRating.current = false;
      setLastUndo(null);
      setCard((prev) => (prev ? { ...prev, card_flag: next } : prev));
      setStatus(next === "none" ? "Cleared card flag." : `Card flagged ${next}.`);
    } catch (e) {
      setStatus(errorMessage(e));
    }
  }

  async function undo() {
    if (pendingRating.current) {
      // Pressed while the card is being rated: undo the rating, not the flip, once it is recorded
      await pendingRating.current;
      const rated = ratedCard.current;
      if (lastActionWasRating.current) {
        if (rated && rated.eventId === lastEventId.current) undoRatingAtOnce(rated);
        return;
      }
    }
    if (phase === "back") {
      // Undo the flip: discard the recorded recall duration and restart the recall timer
      if (recallDuration.current !== null) {
        const d = recallDuration.current;
        setSessionRecallMs((ms) => Math.max(0, ms - d));
      }
      recallDuration.current = null;
      rateDuration.current = null;
      recallStart.current = now();
      syncStopwatch();
      setPhase("front");
      return;
    }
    const rated = ratedCard.current;
    if (lastActionWasRating.current && rated && rated.eventId === lastEventId.current) {
      undoRatingAtOnce(rated);
      return;
    }
    if (!(await undoWentThrough())) return;
    try {
      // Use the tracked event id so syncs from elsewhere don't cause the wrong event to be undone
      const res = await undoEvent(lastEventId.current);
      lastEventId.current = null;
      setStatus(res ? describeReverted("Undone", res.undone_events) : "No event to undo.");
      const undoId = res?.undo_event_ids[0];
      const ratedCardId = lastActionWasRating.current ? (previousCard?.id ?? null) : null;
      setLastUndo(
        undoId === undefined
          ? null
          : {
              eventId: undoId,
              wasRating: lastActionWasRating.current,
              ratedCardId,
              rated: null,
            },
      );
      if (lastActionWasRating.current) {
        setReviewedCount((c) => Math.max(0, c - 1));
        // The rated card is back on screen, and the one rated before it isn't tracked
        setPreviousCard(null);
      }
      lastActionWasRating.current = false;
      // The next card will be the one that was just undone
      loadCard(activeFilter);
    } catch (e) {
      setStatus(errorMessage(e));
    }
  }

  /**
   * Undoes the rating of `rated`, the card rated last, showing it again on its back at once with
   * the recall time it had, to rate it again, while the undo is sent. Without waiting for the
   * server, or for the next card's load, which this drops.
   */
  function undoRatingAtOnce(rated: RatedCard) {
    loadGeneration.current += 1;
    readyCard.current = null;
    setLeft(null);
    setShowing((n) => n + 1);
    setCardWasReady(false);
    ratedCard.current = null;
    lastEventId.current = null;
    lastActionWasRating.current = false;
    setLastUndo(null);
    setReviewedCount((c) => Math.max(0, c - 1));
    setSessionRateMs((ms) => Math.max(0, ms - rated.rateMs));
    // The rated card is back on screen, and the one rated before it isn't tracked
    setPreviousCard(null);
    timebox.current.cards = Math.max(0, timebox.current.cards - 1);
    setTimeboxOver(null);
    setSessionEnd(null);
    setPanelNote(null);
    setKeywordResults(null);
    setDueDatePicker(null);
    setBuryUntilPicker(null);
    setTagBox(null);
    setUnmaskedCard(null);
    setFrontRendered(false);
    setCard(rated.card);
    setTypedAnswers(rated.typedAnswers);
    recallDuration.current = rated.recallMs;
    rateStart.current = now();
    rateDuration.current = null;
    syncStopwatch();
    setPhase("back");
    setStatus("Undoing the rating…");
    const undone = (async () => {
      try {
        const res = await undoEvent(rated.eventId);
        if (res) {
          setStatus(describeReverted("Undone", res.undone_events));
          const undoId = res.undo_event_ids[0];
          if (undoId !== undefined)
            setLastUndo({
              eventId: undoId,
              wasRating: true,
              ratedCardId: rated.card.card_id,
              rated,
            });
          return true;
        }
        setStatus("No event to undo.");
      } catch (e) {
        setStatus(errorMessage(e));
        // The rating stands
        lastEventId.current = rated.eventId;
        lastActionWasRating.current = true;
        ratedCard.current = rated;
        setReviewedCount((c) => c + 1);
        setSessionRateMs((ms) => ms + rated.rateMs);
      }
      // Show what the review shows next, rather than a card that may not be due any more
      loadCard(activeFilter);
      return false;
    })();
    pendingUndo.current = undone;
    undone.then(() => {
      if (pendingUndo.current === undone) pendingUndo.current = null;
    });
  }

  async function redo() {
    if (!lastUndo) {
      setStatus("Nothing to redo.");
      return;
    }
    try {
      const res = await redoEvent(lastUndo.eventId);
      setLastUndo(null);
      if (!res) {
        setStatus("No event to redo.");
        return;
      }
      setStatus(describeReverted("Redone", res.redone_events));
      // So that Undo reverses exactly this redo
      lastEventId.current = res.redo_event_ids[0] ?? null;
      lastActionWasRating.current = lastUndo.wasRating;
      if (lastUndo.wasRating) setReviewedCount((c) => c + 1);
      const { rated } = lastUndo;
      const redoId = res.redo_event_ids[0];
      ratedCard.current = rated && redoId !== undefined ? { ...rated, eventId: redoId } : null;
      if (rated) setSessionRateMs((ms) => ms + rated.rateMs);
      const redoneCardId = lastUndo.ratedCardId;
      if (redoneCardId !== null)
        setPreviousCard((prev) => ({
          id: redoneCardId,
          version: (prev?.version ?? 0) + 1,
        }));
      // The redone action moved the card on again
      loadCard(activeFilter);
    } catch (e) {
      setStatus(errorMessage(e));
    }
  }

  async function openNote(noteId: number) {
    // Seeing the note reveals the answer, so recall ends here. If the card is already flipped,
    // freeze the rate timer since editing the note isn't representative of a normal review.
    if (card && noteId === card.note_id) {
      if (phase === "back") {
        if (rateDuration.current === null) rateDuration.current = now() - rateStart.current;
      } else if (recallDuration.current === null) {
        const d = now() - recallStart.current;
        recallDuration.current = d;
        setSessionRecallMs((ms) => ms + d);
      }
      syncStopwatch();
    }
    setNoteLoading(true);
    try {
      setPanelNote(await getNote(noteId));
    } catch (e) {
      setStatus(errorMessage(e));
    } finally {
      setNoteLoading(false);
    }
  }

  function toggleCardNote() {
    if (!card) return;
    if (panelNote?.id === card.note_id) setPanelNote(null);
    else {
      setNewNotePanel(null);
      openNote(card.note_id);
    }
  }

  /** Opens the Notes page on the notes created in the days up to the reviewed one (N). */
  async function notesBefore() {
    if (!card) return;
    const q = await askNotesBefore(card.note_id);
    if (q) navigate(`/notes?q=${encodeURIComponent(q)}`);
  }

  /** Opens a new note beside the card, like the reviewed note, or closes the one open (n). */
  function toggleNewNote() {
    if (!card) return;
    if (newNotePanel) {
      newNotePane.current?.close();
      return;
    }
    setPanelNote(null);
    // A draft of a new note, from here or the Notes page, is carried on rather than replaced
    setNewNotePanel(
      newNoteDraft.load()
        ? {}
        : {
            start: {
              parserName: card.parser_name,
              tags: topicTags(card.tags),
            },
          },
    );
    requestAnimationFrame(() => newNotePane.current?.focus());
  }

  // The editor opens below a card that can be taller than the viewport, so bring it into view.
  // Beside the card it is already in view.
  const panelNoteId = panelNote?.id ?? (newNotePanel ? "new" : undefined);
  useEffect(() => {
    if (panelNoteId !== undefined && !isWide)
      notePanelRef.current?.scrollIntoView({
        behavior: "smooth",
        block: "start",
      });
  }, [panelNoteId, isWide]);

  // Load the Typst compiler, its fonts and the renderer while the filter is picked, so the first
  // Typst card isn't delayed by them
  const onLanding = phase === "landing";
  useEffect(() => {
    if (!onLanding) return;
    import("../typst/compiler")
      .then(({ warmUpTypst }) => warmUpTypst())
      .catch((e) => {
        if (!isNetworkError(e)) console.error(e);
      });
  }, [onLanding]);

  // Prepare the first card of the filter entered, so that it shows at once if the review starts
  // with it. After a pause in typing, so each key does not ask for one.
  useEffect(() => {
    if (!onLanding) return;
    let cancelled = false;
    const timer = setTimeout(() => {
      landingFilter(filterMode, filterInput).then(
        (filter) => {
          if (!cancelled && filter !== undefined) void prepareNextCardQuietly(filter);
        },
        () => {
          // A tag that doesn't exist (yet), or no server
        },
      );
    }, PRECOMPILE_DELAY_MS);
    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  }, [onLanding, filterMode, filterInput]);

  // Start the next lookup as soon as this front is visible. The viewer's own compiles
  // take priority over speculative ones.
  const reviewing = phase === "front" || phase === "back";
  const shownCardId = reviewing && frontRendered ? card?.card_id : undefined;
  useEffect(() => {
    if (shownCardId === undefined) return;
    let current = true;
    readyCard.current = null;
    // Until the last rating is recorded, its card is still in the queue
    Promise.resolve(pendingRating.current)
      .catch(() => {})
      .then(() => (current ? prepareNextCardQuietly(activeFilter ?? null, shownCardId) : null))
      .then((next) => {
        if (current && next) readyCard.current = { after: shownCardId, card: next };
      });
    return () => {
      current = false;
    };
    // Again when the card is refreshed, since the note changed may be the next card's too
  }, [shownCardId, activeFilter, cardVersion]);

  // A Markdown card of a note changed on this device: its back is converted with pandoc while the
  // front is shown, so showing the answer doesn't wait for it (see src/local/pandoc.ts)
  const pendingRender = usePendingRender(card?.note_id);
  const deviceBack = frontRendered && pendingRender ? card?.device_sources?.card_back : undefined;
  useEffect(() => {
    if (deviceBack !== undefined) convertAhead(deviceBack);
  }, [deviceBack]);

  // Load the note editor while a card is shown, so opening the note isn't delayed by it
  useEffect(() => {
    if (reviewing) loadNoteDetail().catch(console.error);
  }, [reviewing]);
  // Likewise the Vim answer box, for cards with typed answers
  const vimKeybindings = useVimKeybindings();
  useEffect(() => {
    if (reviewing && vimKeybindings) import("../components/VimAnswerInput").catch(console.error);
  }, [reviewing, vimKeybindings]);

  // The page leaves room below the card for the pinned answer bar, which grows with the typed
  // answer boxes
  const hasAnswerBar = card !== null && ((phase === "front" && !card.cli) || phase === "back");
  useEffect(() => {
    const bar = answerBarRef.current;
    if (!hasAnswerBar || !bar) return;
    const root = document.documentElement;
    const observer = new ResizeObserver(() =>
      root.style.setProperty("--answer-bar-height", `${bar.offsetHeight}px`),
    );
    observer.observe(bar);
    return () => {
      observer.disconnect();
      root.style.removeProperty("--answer-bar-height");
    };
  }, [hasAnswerBar]);

  // After leaving a session, focus the prefilled filter so a new one can be typed straight away
  const returnedToLanding = phase === "landing" && sessionStart !== null;
  useEffect(() => {
    if (returnedToLanding) filterInputRef.current?.select();
  }, [returnedToLanding]);

  /**
   * Fetches the current card again and shows it in place, on the side shown, without restarting
   * its stopwatch. For after its note changed, here or by `spares import` of its file.
   */
  async function refreshCurrentCard(refreshed: string, deleted: string) {
    if (!card) return;
    try {
      const next = await getReviewCardById(card.card_id, activeFilter);
      if (next) {
        setCard(next);
        setCardVersion((v) => v + 1);
        setStatus(refreshed);
      } else {
        setStatus(deleted);
        loadCard(activeFilter);
      }
    } catch (e) {
      setStatus(`Failed to refresh the card: ${errorMessage(e)}`);
    }
  }

  /** Mirrors the CLI's Sync Note: re-render the note, then refresh the current card in place. */
  function onNoteUpdated(updated: NoteResponse) {
    setPanelNote((prev) => keepShown(prev, updated));
    if (!card || updated.id !== card.note_id) return;
    // NoteDetail has already regenerated the note's rendered files
    refreshCurrentCard(
      "Current card refreshed after sync (card order may have changed).",
      "Current card was deleted during sync. Advancing to next card.",
    );
  }

  /** Shows the card as it is now, e.g. after its file was edited and imported again. */
  function reloadCard() {
    refreshCurrentCard("Card reloaded.", "The card no longer exists. Advancing to next card.");
  }

  // Coming back to the page, e.g. from the terminal after `spares import` of the card's file,
  // refreshes the card if its note changed meanwhile. Focus and becoming visible often come
  // together, so a check already under way is not repeated. Re-bound on every render so the card
  // is current.
  const checkingNote = useRef(false);
  useEffect(() => {
    if (!reviewing || !card) return;
    const shown = card;
    async function checkNote() {
      if (document.visibilityState !== "visible" || checkingNote.current) return;
      checkingNote.current = true;
      try {
        if (noteChangedSince(shown, await getNote(shown.note_id))) {
          await refreshCurrentCard(
            "Card refreshed, since its note changed (card order may have changed).",
            "The card was deleted when its note changed. Advancing to next card.",
          );
        }
      } catch (e) {
        if (!isNetworkError(e)) console.error(e);
      } finally {
        checkingNote.current = false;
      }
    }
    window.addEventListener("focus", checkNote);
    document.addEventListener("visibilitychange", checkNote);
    return () => {
      window.removeEventListener("focus", checkNote);
      document.removeEventListener("visibilitychange", checkNote);
    };
  });

  /** Tapping the front shows the answer, for touchscreens without the Space shortcut. */
  function onFrontClick(e: React.MouseEvent) {
    if (phase !== "front" || card?.cli) return;
    if (
      e.target instanceof Element
      && e.target.closest("a, button, input, select, textarea, summary, .cm-editor")
    )
      return;
    // Selecting text shouldn't flip the card
    if (window.getSelection()?.toString()) return;
    showAnswer();
  }

  async function browseKeyword(keyword: string) {
    try {
      const notes = await searchNotes(`linked_to_keyword=${quoteSearchString(keyword)}`);
      setKeywordResults({ keyword, notes });
    } catch (e) {
      setStatus(errorMessage(e));
    }
  }

  // Keyboard shortcuts, as listed by the help popup, which ? opens
  const [showKeybindings, setShowKeybindings] = useState(false);
  const cardShown = reviewing && card !== null;
  const hasAudio =
    !!cardAudio && (cardAudio.front.length > 0 || (phase === "back" && cardAudio.back.length > 0));
  // Only on the back, since the front would give the answer away
  const canUnmask = phase === "back" && !!card?.image_occlusions?.length;
  const showUnmasked = canUnmask && unmaskedCard === card;
  const toggleUnmasked = () => setUnmaskedCard(showUnmasked ? null : card);
  const pageWidth = usePageWidth();
  function cyclePageWidth() {
    setPageWidth(PAGE_WIDTHS[(PAGE_WIDTHS.indexOf(pageWidth) + 1) % PAGE_WIDTHS.length]);
  }
  const cardZoom = useCardZoom();
  const zoomIndex = CARD_ZOOMS.indexOf(cardZoom);
  const zoomIn = () => setCardZoom(CARD_ZOOMS[Math.min(zoomIndex + 1, CARD_ZOOMS.length - 1)]);
  const zoomOut = () => setCardZoom(CARD_ZOOMS[Math.max(zoomIndex - 1, 0)]);
  const pagesPerRow = usePagesPerRow();
  const keybindings: Keybinding[] = [
    {
      keys: ["Space"],
      description: phase === "back" ? "Rate Seen (a read-only card)" : "Show answer",
      available: phase === "front" || (phase === "back" && !!card?.read_only),
    },
    ...ratings.map((r, i) => ({
      keys: [String(i + 1)],
      description: `Rate ${r.description}`,
      available: phase === "back",
    })),
    {
      keys: ["u"],
      description:
        phase === "back"
          ? "Undo (hide the answer)"
          : "Undo (a rating shows its card's answer again)",
      available: reviewing,
    },
    {
      keys: ["U"],
      description: "Redo",
      available: reviewing && lastUndo !== null,
    },
    { keys: ["b"], description: "Bury card", available: cardShown },
    {
      keys: ["B"],
      description: "Bury note (card + siblings)",
      available: cardShown,
    },
    {
      keys: ["l"],
      description: "Bury card until later today",
      available: cardShown,
    },
    {
      keys: ["d"],
      description: buryUntil
        ? `Bury card until after ${formatBuryUntil(buryUntil)}`
        : "Bury card until after a date, e.g. an exam",
      available: cardShown,
    },
    { keys: ["s"], description: "Suspend card", available: cardShown },
    {
      keys: ["e"],
      description: cardShown && panelNote?.id === card.note_id ? "Close note" : "Edit note",
      available: cardShown,
    },
    {
      keys: ["n"],
      description: newNotePanel
        ? "Close the new note"
        : "Write a new note beside the card, with its note's parser and tags",
      available: cardShown,
    },
    {
      keys: ["N"],
      description:
        "Search for the notes created in the days before this card's note, e.g. what it builds on",
      available: cardShown,
    },
    {
      keys: ["R"],
      description: "Reload card, e.g. after importing its file again",
      available: cardShown,
    },
    {
      keys: ["t"],
      description: `Tag note to modify later${config ? ` (${config.marked_tag_name})` : ""}`,
      available: cardShown && config !== null,
    },
    {
      keys: ["T"],
      description: `Tag the ${reviewTagTarget} (Tab in the box tags the ${
        reviewTagTarget === "card" ? "note" : "card"
      }), e.g. to make it read-only`,
      available: cardShown,
    },
    {
      keys: ["a"],
      description: autoAdvanceOn
        ? "Turn auto advance off for this session"
        : "Turn auto advance back on",
      available: reviewing && !!config?.auto_advance,
    },
    { keys: ["q"], description: "Switch query", available: reviewing },
    {
      keys: ["Q"],
      description: showFindInQueue ? "Close Find in queue" : "Find cards in this session's queue",
      available: reviewing,
    },
    {
      keys: ["r"],
      description: "Replay audio",
      available: reviewing && hasAudio,
    },
    {
      keys: ["m"],
      description: showUnmasked
        ? "Close the image occlusions without masks"
        : "Show the image occlusions without masks",
      available: canUnmask,
    },
    {
      keys: ["w"],
      description: `Change the page width (now ${PAGE_WIDTH_LABELS[pageWidth]})`,
      available: reviewing && !isNarrow,
    },
    {
      keys: ["+", "="],
      description: `Larger card text (now ${cardZoom}%)`,
      available: reviewing,
    },
    { keys: ["-"], description: "Smaller card text", available: reviewing },
    {
      keys: ["K"],
      description: "Look up the selection or the word under the pointer",
      available: cardShown && isLanguageCard,
    },
    ...TYPED_ANSWER_SHORTCUTS.map((s) => ({
      ...s,
      available: phase === "front" && !!card?.typed_answer,
    })),
  ];

  // Auto advance waits while the page is not focused, so it never acts on a card nobody looks at,
  // and starts again from the beginning when it is
  useEffect(() => {
    const update = () => setPageFocused(document.hasFocus() && !document.hidden);
    window.addEventListener("focus", update);
    window.addEventListener("blur", update);
    document.addEventListener("visibilitychange", update);
    return () => {
      window.removeEventListener("focus", update);
      window.removeEventListener("blur", update);
      document.removeEventListener("visibilitychange", update);
    };
  }, []);
  // What auto advance does next, from the current render's state
  const autoAdvanceStep = useRef<() => void>(() => {});
  useEffect(() => {
    autoAdvanceStep.current = () => {
      if (phase === "front") {
        showAnswer();
        return;
      }
      const action = config?.auto_advance?.action;
      if (phase !== "back" || !action) return;
      if (action === "bury") {
        buryCard();
        return;
      }
      // A read-only card has only Seen
      const rating = card?.read_only
        ? ratings[0]
        : ratings.find((r) => r.description.toLowerCase() === action);
      if (rating) rate(rating.id);
    };
  });
  const autoAdvance = autoAdvanceOn ? (config?.auto_advance ?? null) : null;
  const autoAdvanceWaits =
    !pageFocused
    || panelNote !== null
    || newNotePanel !== null
    || dueDatePicker !== null
    || buryUntilPicker !== null
    || tagBox !== null
    || showKeybindings;
  useEffect(() => {
    if (!autoAdvance || autoAdvanceWaits || !card) return;
    const seconds =
      phase === "front"
        ? autoAdvance.show_answer_after
        : phase === "back"
          ? autoAdvance.rate_after
          : 0;
    if (seconds <= 0) return;
    const timer = setTimeout(() => autoAdvanceStep.current(), seconds * 1000);
    return () => clearTimeout(timer);
  }, [autoAdvance, autoAdvanceWaits, card, cardVersion, phase]);
  function toggleAutoAdvance() {
    setAutoAdvanceOn((on) => !on);
    setStatus(autoAdvanceOn ? "Auto advance is off for this session." : "Auto advance is on.");
  }

  /** Runs the shortcut `key` (`Space` for the space bar) on what is shown. False if it does nothing here. */
  function runKey(key: string): boolean {
    // Undoing a rating brings its card back without waiting for the next card to show
    if (
      key === "u"
      && (phase === "loading"
        || phase === "rendering"
        || phase === "waiting"
        || phase === "timebox"
        || phase === "done")
      && lastActionWasRating.current
      && ratedCard.current?.eventId === lastEventId.current
    ) {
      undo();
      return true;
    }
    if (phase !== "front" && phase !== "back") return false;
    if (!keybindings.some((b) => b.available && b.keys.includes(key))) return false;
    const seen = ratings[0];
    const actions: Record<string, () => void> = {
      Space: phase === "back" && card?.read_only && seen ? () => rate(seen.id) : showAnswer,
      u: undo,
      U: redo,
      b: buryCard,
      B: buryNote,
      l: buryUntilLaterToday,
      d: buryCardUntilDate,
      s: suspendCard,
      e: toggleCardNote,
      n: toggleNewNote,
      N: () => void notesBefore(),
      R: reloadCard,
      t: markNote,
      T: openTagBox,
      a: toggleAutoAdvance,
      q: switchQuery,
      Q: () => setShowFindInQueue((v) => !v),
      r: replayAudio,
      w: cyclePageWidth,
      m: toggleUnmasked,
      "+": zoomIn,
      "=": zoomIn,
      "-": zoomOut,
      K: () => void lookupRef.current?.lookUp(),
    };
    ratings.forEach((r, i) => {
      actions[String(i + 1)] = () => rate(r.id);
    });
    const action = actions[key];
    if (!action) return false;
    action();
    return true;
  }

  // Keys pressed while the card was being rated run once the rating is recorded, on what is shown
  // then, e.g. u then 2 undoes the rating and rates the card again. One per render, so that each
  // sees what the one before did.
  useEffect(() => {
    if (pendingRating.current) {
      // The next card may already be shown, and flipping it needs nothing recorded
      if (phase === "front" && queuedKeys.current[0] === "Space") {
        queuedKeys.current.shift();
        runKey("Space");
      }
      return;
    }
    if ((phase === "loading" || phase === "rendering") && queuedKeys.current[0] !== "u") return;
    let key;
    while ((key = queuedKeys.current.shift()) !== undefined) if (runKey(key)) return;
  });

  // Re-bound on every render so closures are current
  useEffect(() => {
    function handleKey(e: KeyboardEvent) {
      const target = e.target;
      if (target instanceof HTMLInputElement || target instanceof HTMLTextAreaElement) return;
      if (target instanceof Element && target.closest(".cm-editor")) return;
      if (e.ctrlKey || e.metaKey || e.altKey) return;
      if (e.key === "?") {
        e.preventDefault();
        setShowKeybindings((v) => !v);
        return;
      }
      // The popup covers the card, so nothing should change behind it
      if (showKeybindings) return;
      const key = e.code === "Space" ? "Space" : e.key;
      if (phase === "timebox") {
        if (key === "Space" || key === "Enter") {
          e.preventDefault();
          continueAfterTimebox();
        } else runKey(key);
        return;
      }
      // Space shows the answer, so it must not also click a button (or toggle a section) left
      // focused by a mouse click, e.g. Bury Card when pressed on the back
      if (
        key === "Space"
        && (phase === "front" || phase === "back")
        && target instanceof Element
        && target.closest("button, summary")
      )
        e.preventDefault();
      if (pendingRating.current) {
        if (key === "Space") e.preventDefault();
        if (key === "Space" && phase === "front" && queuedKeys.current.length === 0) runKey(key);
        else queuedKeys.current.push(key);
        return;
      }
      // A handled key does nothing else: Space doesn't scroll, and a key that opens a box, as N
      // does, isn't typed into it
      if (runKey(key)) e.preventDefault();
    }
    window.addEventListener("keydown", handleKey);
    return () => window.removeEventListener("keydown", handleKey);
  });

  const reviewLeft = left !== null && left.card_id === card?.card_id ? left : card;
  const cardCounts = reviewLeft
    ? Object.entries(reviewLeft.cards_left_by_state)
        .filter(([, count]) => count > 0)
        .map(([stateId, count]) => `${stateName(Number(stateId))}: ${count}`)
        .join(" · ")
    : "";

  const sessionButton = toned(
    TONES.gray,
    isNarrow ? { padding: "4px 8px", fontSize: 12 } : actionButton,
  );
  const dueInLabel = config ? formatDuration(config.set_card_due_date_duration) : "…";
  const sessionStarted = sessionStart !== null;

  // A stat in the summary, styled like the due counts' cards on the landing page
  const summaryStat = (value: React.ReactNode, label: string) => (
    <div
      key={label}
      style={{ minWidth: 64 }}
    >
      <div
        style={{
          fontSize: 20,
          fontWeight: 600,
          lineHeight: "26px",
          color: "var(--text)",
        }}
      >
        {value}
      </div>
      <div
        style={{
          fontSize: 12,
          lineHeight: "16px",
          color: "var(--text-secondary)",
        }}
      >
        {label}
      </div>
    </div>
  );
  const summaryGroup = (label: string, stats: React.ReactNode[]) => (
    <div>
      <div style={sectionLabel}>{label}</div>
      <div style={{ display: "flex", gap: isNarrow ? 16 : 24, flexWrap: "wrap" }}>{stats}</div>
    </div>
  );
  const summary = sessionStarted && summaryFade !== "gone" && (
    <div
      className={summaryFade === "fading" ? "review-summary-fading" : undefined}
      onAnimationEnd={(e) => {
        if (e.target === e.currentTarget) setSummaryFade("gone");
      }}
      style={{
        border: "1px solid var(--border)",
        borderRadius: 6,
        padding: isNarrow ? "12px 14px" : "12px 20px",
        textAlign: "left",
        display: "inline-flex",
        gap: isNarrow ? 16 : 40,
        flexWrap: "wrap",
      }}
    >
      {summaryGroup("Session", [
        summaryStat(reviewedCount, "Cards reviewed"),
        summaryStat(
          formatDuration(msToSeconds((sessionEnd ?? sessionStart ?? 0) - (sessionStart ?? 0))),
          "Total time",
        ),
        summaryStat(formatDuration(msToSeconds(sessionRecallMs)), "Recall time"),
        summaryStat(formatDuration(msToSeconds(sessionRateMs)), "Rate time"),
      ])}
      {statistics
        && summaryGroup("Today", [
          summaryStat(statistics.cards_studied_count, "Cards studied"),
          summaryStat(formatDuration(statistics.recall_duration), "Recall time"),
          summaryStat(formatDuration(statistics.rate_duration), "Rate time"),
          ...(statistics.cram_count > 0
            ? [
                summaryStat(
                  `${statistics.cram_count} (${formatDuration(statistics.cram_duration)})`,
                  "Crams",
                ),
              ]
            : []),
        ])}
    </div>
  );

  // On wide screens the editor takes the right half of the screen, and the page the left
  const splitNote = isWide && (panelNote !== null || newNotePanel !== null);
  const notePanel = newNotePanel ? (
    <div
      ref={notePanelRef}
      className={splitNote ? "review-note-split" : undefined}
      style={splitNote ? undefined : { marginTop: 16, scrollMarginTop: 16 }}
    >
      <Suspense fallback={<div className="hint">Loading the editor…</div>}>
        <NewNoteForm
          ref={newNotePane}
          createLabel={newNotePanel.firstReview ? "Create and review" : undefined}
          start={newNotePanel.start}
          onCreated={(note, more) => {
            setStatus(
              `Note ${formatNoteId(note.id)} created.${more ? " Writing another like it." : ""}`,
            );
            if (newNotePanel.firstReview) {
              setEmptyCollection(false);
              void refreshStatistics();
              if (!more) void startReview("query", `id=${formatNoteId(note.id)}`);
            }
            if (!more) setNewNotePanel(null);
          }}
          onCancel={() => setNewNotePanel(null)}
        />
      </Suspense>
    </div>
  ) : (
    panelNote && (
      <div
        ref={notePanelRef}
        className={splitNote ? "review-note-split" : undefined}
        style={splitNote ? undefined : { marginTop: 16, scrollMarginTop: 16 }}
      >
        <Suspense fallback={<div className="hint">Loading note…</div>}>
          <NoteDetail
            key={panelNote.id}
            note={panelNote}
            onClose={() => setPanelNote(null)}
            onNoteUpdated={onNoteUpdated}
          />
        </Suspense>
      </div>
    )
  );

  return (
    <div className={splitNote ? "page review-split" : "page"}>
      <NavbarHelp
        help={{
          open: showKeybindings,
          onOpenChange: setShowKeybindings,
          bindings: keybindings,
        }}
      />
      {/* On phones the heading, its top margin and the session's actions are kept to one short row,
          so the card starts near the top of the screen */}
      <div
        style={{
          display: "flex",
          alignItems: isNarrow ? "center" : "baseline",
          gap: 8,
          marginBottom: isNarrow ? 8 : 0,
        }}
      >
        <PageTitle style={isNarrow ? { margin: 0 } : undefined}>Review</PageTitle>
        {/* The session's actions, out of the way of the card's at the top right */}
        {cardShown && (
          <div
            style={{
              marginLeft: "auto",
              marginBottom: isNarrow ? 0 : 12,
              display: "flex",
              gap: isNarrow ? 6 : 8,
              flexWrap: "wrap",
              justifyContent: "flex-end",
            }}
          >
            <button
              onClick={switchQuery}
              className="touch-target-small"
              style={sessionButton}
            >
              {isNarrow ? "Switch" : "Switch query"} <span className="key-hint">(q)</span>
            </button>
            <button
              onClick={() => setShowPreviousCardInfo((v) => !v)}
              disabled={!previousCard}
              className="touch-target-small"
              style={sessionButton}
            >
              {showPreviousCardInfo && previousCard ? "Hide " : ""}
              {isNarrow ? "Previous" : "Previous Card Info"}
            </button>
            <button
              onClick={switchQuery}
              className="touch-target-small"
              style={sessionButton}
            >
              {isNarrow ? "End" : "End session"}
            </button>
          </div>
        )}
      </div>

      {phase === "landing" && (
        <div style={{ marginTop: summary && sessionShowedCard ? 0 : 24 }}>
          {/* At the top, where it is seen first, though arriving late it moves what is below */}
          {!emptyCollection && <OptimizeNudge onChanged={refreshStatistics} />}
          {summary && sessionShowedCard && <div style={{ marginBottom: 20 }}>{summary}</div>}
          {/* Rendered before the statistics load, at the height of one row of cards, so the search bar below does not shift.
              The cards share one width, the widest card's, in a grid of equal columns that shrink together when the row is too narrow (as on phones). */}
          <div
            style={{
              display: "grid",
              gridAutoFlow: "column",
              gridAutoColumns: "minmax(0, 1fr)",
              width: "fit-content",
              maxWidth: "100%",
              gap: isNarrow ? 8 : 12,
              marginBottom: 20,
              alignItems: "center",
              minHeight: DUE_CARD_HEIGHT,
            }}
          >
            {statistics
              && Object.entries(statistics.due_count_by_state)
                .filter(([, count]) => count > 0)
                .map(([stateId, count]) => (
                  <div
                    key={stateId}
                    style={{
                      border: "1px solid var(--border)",
                      borderRadius: 6,
                      padding: isNarrow ? "6px 8px" : "6px 14px",
                      textAlign: "center",
                      boxSizing: "border-box",
                      height: DUE_CARD_HEIGHT,
                      minWidth: 0,
                    }}
                  >
                    <div
                      style={{
                        fontSize: 20,
                        fontWeight: 600,
                        lineHeight: "26px",
                      }}
                    >
                      {count}
                    </div>
                    <div
                      style={{
                        fontSize: 12,
                        lineHeight: "16px",
                        color: "var(--text-secondary)",
                      }}
                    >
                      {stateName(Number(stateId))}
                    </div>
                  </div>
                ))}
            {statistics && Object.values(statistics.due_count_by_state).every((c) => c === 0) && (
              <p style={{ color: "var(--text-secondary)", margin: 0 }}>
                {emptyCollection
                && Object.values(statistics.card_count_by_state).every((count) => count === 0)
                  ? "No cards yet."
                  : nextDueDate
                    ? `Next cards due on ${nextDueDate}.`
                    : "Nothing due to review."}
              </p>
            )}
          </div>
          {emptyCollection && !newNotePanel && (
            <Onboarding
              busy={openingFirst}
              onWrite={(parser) => void openFirstNote(parser)}
              onSamples={() => void addSampleNotes()}
            />
          )}
          <div style={{ display: "flex", gap: 16, marginBottom: 8, fontSize: 14 }}>
            {FILTER_MODES.map(({ mode, label }) => (
              <label
                key={mode}
                style={{ cursor: "pointer" }}
              >
                <input
                  type="radio"
                  name="filter-mode"
                  checked={filterMode === mode}
                  onChange={() => setFilterMode(mode)}
                  style={{ marginRight: 4 }}
                />
                {label}
              </label>
            ))}
          </div>
          <div
            className="search-row"
            style={{ display: "flex", gap: 8, marginBottom: 8 }}
          >
            {filterMode === "query" ? (
              <SearchInput
                ref={filterInputRef}
                placeholder={FILTER_MODES.find((m) => m.mode === filterMode)?.placeholder}
                value={filterInput}
                onChange={setFilterInput}
                onSubmit={(input) => startReview(filterMode, input)}
                style={{ maxWidth: "none" }}
                inputStyle={filterInputStyle}
                error={queryError}
              />
            ) : (
              <input
                ref={filterInputRef}
                type={filterMode === "tagId" ? "number" : "text"}
                placeholder={FILTER_MODES.find((m) => m.mode === filterMode)?.placeholder}
                value={filterInput}
                onChange={(e) => setFilterInput(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter") startReview(filterMode, filterInput);
                }}
                style={{ flex: 1, ...filterInputStyle }}
              />
            )}
            <button
              onClick={() => startReview(filterMode, filterInput)}
              className="button-primary touch-target"
              style={{ padding: "8px 24px", fontSize: 14 }}
            >
              Start Review
            </button>
            <button
              onClick={() => setShowQueue((v) => !v)}
              aria-pressed={showQueue}
              className="touch-target"
              style={{ padding: "8px 16px", fontSize: 14 }}
              title="The queue of this filter, and where cards are in it"
            >
              Find in Queue
            </button>
          </div>
          {filterMode === "query" && queryError && error && (
            <pre
              style={{
                color: "var(--error)",
                marginTop: 0,
                marginBottom: 8,
                whiteSpace: "pre-wrap",
              }}
            >
              {error}
            </pre>
          )}
          <RecentSearches
            recent={recentFilters.recent}
            label={(f) => `${RECENT_FILTER_PREFIX[f.mode]}${f.input}`}
            // A goal's or saved search is in its own row below
            hide={(f) => f.mode === "query" && searchName(f.input) !== undefined}
            onSelect={(f) => {
              setFilterMode(f.mode);
              setFilterInput(f.input);
              startReview(f.mode, f.input);
            }}
            onRemove={recentFilters.remove}
            selectTitle="Start reviewing this filter"
          />
          {savedSearches.saved.length > 0 && (
            <div className="saved-filters">
              <span style={{ color: "var(--text-muted)" }}>Saved:</span>
              {savedSearches.saved.map((search) => (
                <button
                  key={search.name}
                  onClick={() => {
                    setFilterMode("query");
                    setFilterInput(search.query);
                    startReview("query", search.query);
                  }}
                  title={`Review the cards due today that ${search.query} finds`}
                >
                  {search.name}
                </button>
              ))}
            </div>
          )}
          {goals.map((goal) => (
            <div
              key={goal.name}
              className="saved-filters"
            >
              <span style={{ color: "var(--text-muted)" }}>Goal:</span>
              {[[goal.name, goal.query] as const, ...goal.parts].map(([name, query], i) => (
                <button
                  key={i}
                  onClick={() => {
                    setFilterMode("query");
                    setFilterInput(query);
                    startReview("query", query);
                  }}
                  style={i === 0 ? { fontWeight: 600 } : undefined}
                  title={
                    i === 0
                      ? `Review the cards of ${goal.name} due today: ${query}`
                      : `Review the cards of ${goal.name}'s part ${name} due today: ${query}`
                  }
                >
                  {name}
                </button>
              ))}
            </div>
          ))}
          {filterMode === "query" && queryHasLimit(filterInput) && (
            <p style={{ fontSize: 12, color: "var(--text-muted)", margin: 0 }}>
              Queries using <code>limit</code> are saved to a filtered tag once per day, so running
              the same query again later that day resumes it.
            </p>
          )}
          {showQueue && (
            <FindInQueue
              filter={{ mode: filterMode, input: filterInput }}
              onOpenNote={openNote}
              onClose={() => setShowQueue(false)}
            />
          )}
          {noteLoading && (
            <Skeleton
              lines={4}
              style={{ marginTop: 12 }}
            />
          )}
          {notePanel}
          {history && (
            <div style={{ marginTop: 40 }}>
              <ReviewHeatmap
                counts={history.review_count_by_date}
                cramCounts={history.cram_count_by_date}
                today={history.today}
              />
            </div>
          )}
          {!emptyCollection && (
            <div style={{ marginTop: 16 }}>
              <GoalProgress />
            </div>
          )}
        </div>
      )}

      {loadingCard && (
        <Skeleton
          immediate={!cardWasReady}
          block={220}
          lines={2}
        />
      )}

      {phase === "waiting" && waitingUntil !== null && (
        <div
          style={{
            textAlign: "center",
            marginTop: 80,
            color: "var(--text-secondary)",
          }}
        >
          <p>
            Learning cards are due later today. The next can be shown at{" "}
            {new Date(waitingUntil).toLocaleTimeString([], {
              hour: "2-digit",
              minute: "2-digit",
            })}{" "}
            (in {formatWait(waitingUntil - now())}), and will be once it can.
          </p>
          <p
            style={{
              marginTop: 24,
              display: "flex",
              gap: 16,
              justifyContent: "center",
            }}
          >
            <button onClick={switchQuery}>End session</button>
          </p>
        </div>
      )}

      {phase === "timebox" && timeboxOver && (
        <div
          style={{
            textAlign: "center",
            marginTop: 80,
            color: "var(--text-secondary)",
          }}
        >
          <p style={{ fontSize: 18, color: "var(--text)" }}>
            {timeboxOver.cards} {timeboxOver.cards === 1 ? "card" : "cards"} in{" "}
            {formatDuration(msToSeconds(timeboxOver.ms))}
          </p>
          <p>The timebox is over.</p>
          {status && <p style={{ fontSize: 13 }}>{status}</p>}
          <p
            style={{
              marginTop: 24,
              display: "flex",
              gap: 16,
              justifyContent: "center",
            }}
          >
            <button
              onClick={continueAfterTimebox}
              autoFocus
            >
              Continue (Space)
            </button>
            <button onClick={switchQuery}>End session</button>
          </p>
        </div>
      )}

      {phase === "done" && (
        <div
          style={{
            textAlign: "center",
            marginTop: 80,
            color: "var(--text-secondary)",
          }}
        >
          <p>Nothing left to review.</p>
          {!activeFilter && nextDueDate && <p>Next cards due on {nextDueDate}.</p>}
          {status && <p style={{ fontSize: 13 }}>{status}</p>}
          {summary && <div style={{ marginTop: 24 }}>{summary}</div>}
          <p
            style={{
              marginTop: 24,
              display: "flex",
              gap: 16,
              justifyContent: "center",
            }}
          >
            <button
              onClick={() => {
                setStatus(null);
                setPhase("landing");
              }}
            >
              New session
            </button>
            <Link to="/notes">View notes</Link>
          </p>
        </div>
      )}

      {phase === "error" && (
        <div>
          {/* Kept as written, since a query error marks the problem on the line below the query */}
          <pre
            style={{
              color: "var(--error)",
              marginTop: 0,
              whiteSpace: "pre-wrap",
            }}
          >
            {error}
          </pre>
          <button
            onClick={() =>
              failedRating.current
                ? retryRating()
                : card || sessionStarted
                  ? loadCard(activeFilter)
                  : setPhase("landing")
            }
          >
            Retry
          </button>
          <button
            onClick={() => {
              failedRating.current = null;
              setPhase("landing");
            }}
            style={{ marginLeft: 8 }}
          >
            Back
          </button>
        </div>
      )}

      {(phase === "rendering" || reviewing) && card && (
        <div
          style={phase === "rendering" ? hiddenSide : undefined}
          inert={phase === "rendering"}
        >
          {/* What happened to the previous card, above the card so it is seen without scrolling.
              On phones it is one line, which a tap unfolds, so the card is not pushed down. */}
          {status && (
            <div
              onClick={
                isNarrow ? () => setExpandedStatus(statusExpanded ? null : status) : undefined
              }
              title={isNarrow && !statusExpanded ? status : undefined}
              style={{
                marginBottom: 8,
                fontSize: isNarrow ? 12 : 13,
                color: "var(--text-secondary)",
                ...(isNarrow
                  && !statusExpanded && {
                    whiteSpace: "nowrap",
                    overflow: "hidden",
                    textOverflow: "ellipsis",
                  }),
              }}
            >
              {status}
            </div>
          )}

          {/* Scrolls within a capped height, so the card stays in view below a long history */}
          {showPreviousCardInfo && previousCard && (
            <div
              style={{
                marginBottom: 12,
                padding: isNarrow ? 8 : 12,
                border: "1px solid var(--border)",
                borderRadius: 6,
                maxHeight: isNarrow ? "35vh" : "45vh",
                overflowY: "auto",
              }}
            >
              <div style={sectionLabel}>Previous Card Info (card {previousCard.id})</div>
              <CardInfo
                cardId={previousCard.id}
                version={previousCard.version}
              />
            </div>
          )}

          {showFindInQueue && (
            <FindInQueue
              filter={{ resolved: activeFilter ?? null }}
              onOpenNote={openNote}
              onClose={() => setShowFindInQueue(false)}
              refreshKey={card}
              currentCardId={card?.card_id}
              autoFocus
              style={{
                marginTop: 0,
                marginBottom: 12,
                padding: isNarrow ? 8 : 12,
                maxHeight: isNarrow ? "50vh" : "60vh",
                overflowY: "auto",
              }}
            />
          )}

          {sessionInfo && (
            <div
              style={{
                marginBottom: 8,
                fontSize: 13,
                color: "var(--text-secondary)",
                overflowWrap: "anywhere",
              }}
            >
              <CodeText text={sessionInfo} />
              {sessionSearch !== null && (
                <>
                  {" "}
                  <button
                    className="search-reveal"
                    onClick={() => setShowSessionSearch((shown) => !shown)}
                    aria-expanded={showSessionSearch}
                    title={showSessionSearch ? "Hide the search" : sessionSearch}
                  >
                    {showSessionSearch ? "hide search" : "show search"}
                  </button>
                  {showSessionSearch && (
                    <div>
                      <code>{sessionSearch}</code>
                    </div>
                  )}
                </>
              )}
            </div>
          )}
          <div
            style={{
              marginBottom: 8,
              fontSize: 13,
              color: "var(--text-muted)",
              display: "flex",
              gap: 8,
              flexWrap: "wrap",
            }}
          >
            <span>
              Note {formatNoteId(card.note_id)} · Card {card.card_id} (#
              {card.card_order}) · {card.parser_name}
            </span>
            {cardCounts && <span style={{ color: "var(--text-secondary)" }}>{cardCounts}</span>}
            <span
              className="review-meta-right"
              style={{ marginLeft: "auto" }}
            >
              Reviewed {reviewedCount} · ~{formatDuration((reviewLeft ?? card).time_estimate)} left
            </span>
            {showTimer && stopwatch && (
              <ReviewTimer
                stopwatch={stopwatch}
                flipped={phase === "back"}
              />
            )}
          </div>
          {/* Shown here, as the rendered card leaves them out. Each on its own line. */}
          {(card.keywords.length > 0
            || card.tags.length > 0
            || card.card_tags.length > 0
            || card.read_only) && (
            <div
              style={{
                marginTop: -4,
                marginBottom: 8,
                fontSize: 13,
                color: "var(--text-muted)",
                overflowWrap: "anywhere",
              }}
            >
              {card.keywords.length > 0 && <div>Keywords: {card.keywords.join(", ")}</div>}
              {card.tags.length > 0 && <div>Tags: {card.tags.join(", ")}</div>}
              {card.card_tags && card.card_tags.length > 0 && (
                <div>Card tags: {card.card_tags.join(", ")}</div>
              )}
              {card.read_only && (
                <div>Read-only: seen, not recalled, so it has one rating, Seen.</div>
              )}
            </div>
          )}

          {isLanguageCard && (
            <Suspense fallback={null}>
              <LookupLayer
                ref={lookupRef}
                docs={lookupDocs}
                noteId={card.note_id}
                tags={card.tags}
                onOpenNote={openNote}
                onSpeak={speakWord}
              />
            </Suspense>
          )}

          {/* Like the CLI, the front is closed when the card is flipped. It stays mounted so undoing
              the flip shows it again without rerendering. */}
          <div
            style={phase === "back" ? hiddenSide : undefined}
            aria-hidden={phase === "back"}
          >
            {card.cli ? (
              <div
                style={{
                  border: "1px solid var(--border)",
                  borderRadius: 4,
                  padding: 16,
                  marginBottom: 16,
                }}
              >
                <pre style={{ whiteSpace: "pre-wrap", margin: 0 }}>{card.cli.surrounding}</pre>
                <p
                  style={{
                    color: "var(--warning)",
                    fontSize: 13,
                    marginBottom: 0,
                  }}
                >
                  This card is reviewed by running <code>{card.cli.exec}</code>, which only the CLI
                  can do. Bury it or review it in the terminal with:
                </p>
                {/* `user-select: all` so a click or double-click selects the whole command, not one word */}
                <pre
                  style={{
                    margin: "8px 0 0",
                    padding: "6px 10px",
                    background: "var(--surface)",
                    borderRadius: 4,
                    overflowX: "auto",
                    userSelect: "all",
                  }}
                >
                  <code>spares card review -q c.id={card.card_id}</code>
                </pre>
              </div>
            ) : (
              <>
                {phase === "front" && cardAudio && (
                  <AudioBar
                    audio={cardAudio}
                    flipped={false}
                    player={audioPlayer}
                  />
                )}
                <div
                  onClick={onFrontClick}
                  style={{
                    border: "1px solid var(--border)",
                    borderRadius: 4,
                    overflow: "hidden",
                    marginBottom: 16,
                    cursor: phase === "front" ? "pointer" : undefined,
                  }}
                >
                  <CardRenderer
                    key={`${card.card_id}-${showing}`}
                    path={card.card_front_rendered_path}
                    source={card.browser_sources?.card_front}
                    deviceSource={card.device_sources?.card_front}
                    noteId={card.note_id}
                    webPath={card.card_front_web_path}
                    frontHtml={card.front_html}
                    version={cardVersion}
                    onOpenNote={openNote}
                    onReady={onFrontRendered}
                    onPlayAudio={playAudioClip}
                    onTypstWidth={rememberReviewWidth}
                    scrollToCloze={phase === "front"}
                    onDocument={isLanguageCard ? setFrontDocument : undefined}
                  />
                </div>
              </>
            )}
          </div>

          {(phase === "back" || (frontRendered && !card.cli)) && (
            <div
              ref={backSideRef}
              style={
                phase === "back"
                  ? swipeStyle(swipeEnabled && !card.cli, canSwipeUp, swipeOffset)
                  : hiddenSide
              }
              aria-hidden={phase !== "back"}
            >
              {swipeTone && swipedRating && (
                <SwipeTint
                  tone={swipeTone}
                  label={swipedRating.description}
                  progress={swipeOffset.progress}
                />
              )}
              {phase === "back" && cardAudio && (
                <AudioBar
                  audio={cardAudio}
                  flipped
                  player={audioPlayer}
                />
              )}
              {phase === "back" && card.typed_answer && (
                <TypedAnswerResult
                  info={card.typed_answer}
                  answers={typedAnswers}
                />
              )}
              {canUnmask && (
                <div style={{ marginBottom: 8 }}>
                  <button
                    onClick={toggleUnmasked}
                    aria-pressed={showUnmasked}
                    style={toned(TONES.gray, actionButton)}
                    title="The card's image occlusions as their images, with their markup and no masks"
                  >
                    Without Masks <span className="key-hint">(m)</span>
                  </button>
                </div>
              )}
              {showUnmasked && (
                <UnmaskedImageOcclusions
                  noteId={card.note_id}
                  cardOrder={card.card_order}
                  occlusions={card.image_occlusions!}
                  onClose={() => setUnmaskedCard(null)}
                />
              )}
              <div
                style={{
                  border: "1px solid var(--border)",
                  borderRadius: 4,
                  overflow: "hidden",
                  marginBottom: 16,
                  background: "var(--surface)",
                }}
              >
                <CardRenderer
                  path={backPath(card)}
                  source={card.browser_sources?.card_back}
                  deviceSource={card.device_sources?.card_back}
                  noteId={card.note_id}
                  webPath={backWebPath(card)}
                  version={cardVersion}
                  onOpenNote={openNote}
                  onPlayAudio={playAudioClip}
                  scrollToCloze={phase === "back"}
                  onDocument={isLanguageCard ? setBackDocument : undefined}
                />
              </div>
            </div>
          )}

          {((phase === "front" && !card.cli) || phase === "back") && (
            <div
              ref={answerBarRef}
              className="review-answer-bar"
            >
              {/* Pinned within thumb's reach on phones, rather than below a card that may be long */}
              {isNarrow && (
                <div style={{ display: "flex", gap: 8, marginBottom: 8 }}>
                  <button
                    onClick={buryCard}
                    className="touch-target-small"
                    style={toned(TONES.orange, { ...actionButton, flex: 1 })}
                  >
                    Bury Card
                  </button>
                  <button
                    onClick={buryNote}
                    className="touch-target-small"
                    style={toned(TONES.orange, { ...actionButton, flex: 1 })}
                  >
                    Bury Note
                  </button>
                  {/* Only once a date is picked, so the row stays short when the session has none */}
                  {buryUntil && (
                    <button
                      onClick={buryCardUntilDate}
                      className="touch-target-small"
                      style={toned(TONES.orange, { ...actionButton, flex: 1 })}
                    >
                      Until {formatBuryUntil(buryUntil)}
                    </button>
                  )}
                </div>
              )}
              {tagBox && (
                <form
                  onSubmit={(e) => {
                    e.preventDefault();
                    void tagShown(tagBox.tag.trim(), tagBox.target);
                  }}
                  style={{
                    display: "flex",
                    gap: 8,
                    alignItems: "center",
                    flexWrap: "wrap",
                    fontSize: 13,
                    marginBottom: 8,
                  }}
                >
                  <span>Tag the {tagBox.target}:</span>
                  <input
                    type="text"
                    list={tagListId}
                    value={tagBox.tag}
                    autoFocus
                    onFocus={(e) => e.target.select()}
                    onChange={(e) => setTagBox({ ...tagBox, tag: e.target.value })}
                    onKeyDown={(e) => {
                      if (e.key === "Tab") {
                        e.preventDefault();
                        setTagBox({
                          ...tagBox,
                          target: tagBox.target === "card" ? "note" : "card",
                        });
                      } else if (e.key === "Escape") {
                        e.preventDefault();
                        setTagBox(null);
                      }
                    }}
                    placeholder="Tag, then Enter"
                    aria-label={`Tag for the ${tagBox.target}`}
                    style={{ minWidth: 180, flex: isNarrow ? 1 : undefined }}
                  />
                  <datalist id={tagListId}>
                    {tagSuggestions.map((tag) => (
                      <option
                        key={tag}
                        value={tag}
                      />
                    ))}
                  </datalist>
                  <button
                    type="submit"
                    disabled={!tagBox.tag.trim()}
                    style={toned(TONES.blue)}
                  >
                    Tag {tagBox.target === "card" ? "Card" : "Note"}
                  </button>
                  <button
                    type="button"
                    onClick={() => setTagBox(null)}
                    style={toned(TONES.gray)}
                  >
                    Cancel
                  </button>
                  {!isNarrow && (
                    <span className="key-hint">
                      Tab: tag the {tagBox.target === "card" ? "note" : "card"} instead · Esc:
                      cancel
                    </span>
                  )}
                </form>
              )}
              {phase === "front" ? (
                <>
                  {/* Pinned with the button, so a card that wants a typed answer shows it however
                      far the card is scrolled. Unmounted on the back, so no hidden box keeps the
                      focus from the rating hotkeys. */}
                  {card.typed_answer && (
                    <TypedAnswerInputs
                      info={card.typed_answer}
                      answers={typedAnswers}
                      onChange={setTypedAnswers}
                      onSubmit={showAnswer}
                    />
                  )}
                  <button
                    onClick={showAnswer}
                    className="button-primary touch-target"
                    style={{
                      width: "100%",
                      padding: 12,
                      fontSize: 15,
                      fontWeight: 600,
                    }}
                  >
                    {card.typed_answer ? "Check Answer" : "Show Answer"}{" "}
                    <span
                      className="key-hint"
                      style={{ fontSize: 12, fontWeight: 400 }}
                    >
                      ({card.typed_answer ? "Enter" : "Space"})
                    </span>
                  </button>
                </>
              ) : (
                <div style={{ display: "flex", gap: 8 }}>
                  {ratings.map((r, i) => (
                    <button
                      key={r.id}
                      onClick={() => rate(r.id)}
                      className="touch-target"
                      style={{
                        ...toned(ratingTone(r, i, ratings.length), {
                          flex: 1,
                          padding: 12,
                          fontSize: 15,
                          fontWeight: 600,
                        }),
                      }}
                    >
                      {r.description}
                      <span
                        className="key-hint"
                        style={{
                          display: "block",
                          fontSize: 12,
                          fontWeight: 400,
                        }}
                      >
                        ({card.read_only ? `${i + 1} or Space` : i + 1})
                      </span>
                    </button>
                  ))}
                </div>
              )}
            </div>
          )}

          {noteLoading && (
            <Skeleton
              lines={4}
              style={{ marginTop: 12 }}
            />
          )}
          {notePanel}

          <div
            style={{
              marginTop: 20,
              display: "flex",
              flexDirection: "column",
              gap: 14,
            }}
          >
            {isNarrow && (
              <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
                <button
                  onClick={undo}
                  className="touch-target"
                  style={toned(TONES.gray)}
                >
                  <UndoIcon />
                  Undo
                </button>
                {lastUndo && (
                  <button
                    onClick={redo}
                    className="touch-target"
                    style={toned(TONES.gray)}
                  >
                    <RedoIcon />
                    Redo
                  </button>
                )}
                <button
                  onClick={toggleCardNote}
                  className="touch-target"
                  style={toned(TONES.blue)}
                >
                  {panelNote?.id === card.note_id ? "Close Note" : "Edit Note"}
                </button>
                <button
                  onClick={toggleNewNote}
                  className="touch-target"
                  style={toned(TONES.blue)}
                >
                  {newNotePanel ? "Close New Note" : "New Note"}
                </button>
                {/* In the answer bar when there is one */}
                {!hasAnswerBar && (
                  <button
                    onClick={buryCard}
                    className="touch-target"
                    style={toned(TONES.orange)}
                  >
                    Bury Card
                  </button>
                )}
                {!hasAnswerBar && (
                  <button
                    onClick={buryNote}
                    className="touch-target"
                    style={toned(TONES.orange)}
                  >
                    Bury Note
                  </button>
                )}
                {!hasAnswerBar && buryUntil && (
                  <button
                    onClick={buryCardUntilDate}
                    className="touch-target"
                    style={toned(TONES.orange)}
                  >
                    Bury Until {formatBuryUntil(buryUntil)}
                  </button>
                )}
                <button
                  onClick={suspendCard}
                  className="touch-target"
                  style={toned(TONES.purple)}
                >
                  Suspend Card
                </button>
              </div>
            )}
            {/* Remount when the width class changes so it opens by default on wide screens */}
            <details
              key={String(isNarrow)}
              open={!isNarrow}
              className="review-more-actions"
            >
              <summary>More actions</summary>
              <div
                style={{
                  display: "flex",
                  flexDirection: "column",
                  gap: 14,
                  marginTop: isNarrow ? 8 : 0,
                }}
              >
                <ActionGroup
                  label="Note"
                  tone={TONES.blue}
                >
                  {!isNarrow && (
                    <button
                      onClick={undo}
                      style={toned(TONES.gray)}
                    >
                      <UndoIcon />
                      Undo <span className="key-hint">(u)</span>
                    </button>
                  )}
                  {!isNarrow && lastUndo && (
                    <button
                      onClick={redo}
                      style={toned(TONES.gray)}
                    >
                      <RedoIcon />
                      Redo <span className="key-hint">(U)</span>
                    </button>
                  )}
                  {!isNarrow && (
                    <button
                      onClick={toggleCardNote}
                      style={toned(TONES.blue)}
                    >
                      {panelNote?.id === card.note_id ? "Close Note" : "Edit Note"}{" "}
                      <span className="key-hint">(e)</span>
                    </button>
                  )}
                  {!isNarrow && (
                    <button
                      onClick={toggleNewNote}
                      style={toned(TONES.blue)}
                    >
                      {newNotePanel ? "Close New Note" : "New Note"}{" "}
                      <span className="key-hint">(n)</span>
                    </button>
                  )}
                  <button
                    onClick={markNote}
                    disabled={!config}
                    style={toned(TONES.blue)}
                  >
                    Tag note
                    {config ? ` (${config.marked_tag_name})` : ""}{" "}
                    <span className="key-hint">(t)</span>
                  </button>
                  <button
                    onClick={openTagBox}
                    style={toned(TONES.blue)}
                  >
                    Tag {reviewTagTarget === "card" ? "Card" : "Note"}…{" "}
                    <span className="key-hint">(T)</span>
                  </button>
                  <span
                    className="flag-bar"
                    role="group"
                    aria-label="Card flag"
                  >
                    {(
                      [
                        ["red", "#e5484d"],
                        ["orange", "#f76b15"],
                        ["green", "#30a46c"],
                        ["blue", "#0090ff"],
                        ["pink", "#e93d82"],
                        ["turquoise", "#12a594"],
                        ["purple", "#8e4ec6"],
                      ] as const
                    ).map(([color, hex]) => {
                      const active = card.card_flag === color;
                      return (
                        <button
                          key={color}
                          type="button"
                          onClick={() => void setCardFlag(color)}
                          aria-pressed={active}
                          aria-label={active ? `Clear ${color} card flag` : `Flag card ${color}`}
                          title={active ? `Clear ${color} card flag` : `Flag card ${color}`}
                          style={{ "--flag": hex } as React.CSSProperties}
                        >
                          ⚑
                        </button>
                      );
                    })}
                  </span>
                  <button
                    onClick={reloadCard}
                    style={toned(TONES.blue)}
                    title="Shows the card as it is now, e.g. after its file was edited and imported again"
                  >
                    Reload Card <span className="key-hint">(R)</span>
                  </button>
                  <button
                    onClick={() => void notesBefore()}
                    style={toned(TONES.blue)}
                    title="Search for the notes created in the days before this card's note, e.g. what it builds on"
                  >
                    Notes Before This… <span className="key-hint">(N)</span>
                  </button>
                </ActionGroup>
                <ActionGroup
                  label="Queue"
                  tone={TONES.gray}
                >
                  <button
                    onClick={() => setShowFindInQueue((v) => !v)}
                    aria-pressed={showFindInQueue}
                    style={toned(TONES.gray)}
                    title="Where cards are in this session's queue, and why others are not in it"
                  >
                    {showFindInQueue ? "Close Find in Queue" : "Find in Queue"}{" "}
                    <span className="key-hint">(Q)</span>
                  </button>
                </ActionGroup>
                <ActionGroup
                  label="Remove from today's queue"
                  tone={TONES.orange}
                >
                  {!isNarrow && (
                    <button
                      onClick={buryCard}
                      style={toned(TONES.orange)}
                    >
                      Bury Card <span className="key-hint">(b)</span>
                    </button>
                  )}
                  <button
                    onClick={buryNote}
                    style={toned(TONES.orange)}
                  >
                    Bury Note (card + siblings) <span className="key-hint">(B)</span>
                  </button>
                  <button
                    onClick={buryUntilLaterToday}
                    style={toned(TONES.orange)}
                  >
                    Bury Until Later Today <span className="key-hint">(l)</span>
                  </button>
                  {/* On phones, once a date is picked, it is with Bury Card instead */}
                  {(!isNarrow || !buryUntil) && (
                    <button
                      onClick={buryCardUntilDate}
                      style={toned(TONES.orange)}
                    >
                      {buryUntil
                        ? `Bury Card Until After ${formatBuryUntil(buryUntil)}`
                        : "Bury Card Until After…"}{" "}
                      <span className="key-hint">(d)</span>
                    </button>
                  )}
                  {buryUntil && (
                    <button
                      onClick={() => openBuryUntilPicker("change")}
                      style={toned(TONES.gray)}
                    >
                      Change Date
                    </button>
                  )}
                  {buryUntilPicker && (
                    <form
                      onSubmit={(e) => {
                        e.preventDefault();
                        saveBuryUntil();
                      }}
                      style={{
                        display: "flex",
                        gap: 8,
                        alignItems: "center",
                        flexWrap: "wrap",
                        fontSize: 13,
                        flexBasis: "100%",
                      }}
                    >
                      <span>
                        Bury cards until after (e.g. the exam), remembered for this query or tag:
                      </span>
                      <input
                        type="date"
                        value={buryUntilValue}
                        min={localDateString()}
                        onChange={(e) => setBuryUntilValue(e.target.value)}
                        autoFocus
                      />
                      <button
                        type="submit"
                        disabled={!buryUntilValue}
                        style={toned(TONES.orange)}
                      >
                        {buryUntilPicker === "bury" ? "Bury" : "Save"}
                      </button>
                      {buryUntilPicker === "change" && (
                        <button
                          type="button"
                          onClick={() => {
                            setBuryUntil(null);
                            setBuryUntilPicker(null);
                          }}
                          style={toned(TONES.gray)}
                        >
                          Clear
                        </button>
                      )}
                      <button
                        type="button"
                        onClick={() => setBuryUntilPicker(null)}
                        style={toned(TONES.gray)}
                      >
                        Cancel
                      </button>
                    </form>
                  )}
                  {!isNarrow && (
                    <button
                      onClick={suspendCard}
                      style={toned(TONES.purple)}
                    >
                      Suspend Card <span className="key-hint">(s)</span>
                    </button>
                  )}
                  <button
                    onClick={suspendNote}
                    style={toned(TONES.purple)}
                  >
                    Suspend Note (card + siblings)
                  </button>
                </ActionGroup>
                <ActionGroup
                  label="Reschedule"
                  tone={TONES.teal}
                >
                  <button
                    onClick={() => setDueDatePicker("card")}
                    style={toned(TONES.teal)}
                  >
                    Set Card Due Date…
                  </button>
                  <button
                    onClick={() => setDueDateIn("card")}
                    disabled={!config}
                    style={toned(TONES.teal)}
                  >
                    Set Card Due Date in {dueInLabel}
                  </button>
                  <button
                    onClick={() => setDueDatePicker("note")}
                    style={toned(TONES.teal)}
                  >
                    Set Note Due Date…
                  </button>
                  <button
                    onClick={() => setDueDateIn("note")}
                    disabled={!config}
                    style={toned(TONES.teal)}
                  >
                    Set Note Due Date in {dueInLabel}
                  </button>
                  {dueDatePicker && (
                    <div
                      style={{
                        display: "flex",
                        gap: 8,
                        alignItems: "center",
                        fontSize: 13,
                        flexBasis: "100%",
                      }}
                    >
                      <span>{dueDatePicker === "card" ? "Card" : "Note"} due date:</span>
                      <input
                        type="date"
                        value={dueDateValue}
                        onChange={(e) => setDueDateValue(e.target.value)}
                      />
                      <button
                        onClick={setDueDateFromPicker}
                        disabled={!dueDateValue}
                        style={toned(TONES.teal)}
                      >
                        Set
                      </button>
                      <button
                        onClick={() => setDueDatePicker(null)}
                        style={toned(TONES.gray)}
                      >
                        Cancel
                      </button>
                    </div>
                  )}
                </ActionGroup>
                <ActionGroup
                  label="Display"
                  tone={TONES.gray}
                >
                  {/* Phones use their whole width already */}
                  {!isNarrow && (
                    <>
                      <span style={controlCluster}>
                        <span style={{ fontSize: 13 }}>
                          Width <span className="key-hint">(w)</span>
                        </span>
                        {PAGE_WIDTHS.map((width) => (
                          <button
                            key={width}
                            onClick={() => setPageWidth(width)}
                            aria-pressed={pageWidth === width}
                            style={actionButton}
                          >
                            {PAGE_WIDTH_LABELS[width]}
                          </button>
                        ))}
                      </span>
                      <span style={controlCluster}>
                        <span style={{ fontSize: 13 }}>Pages per row</span>
                        {PAGES_PER_ROW.map((pages) => (
                          <button
                            key={pages}
                            onClick={() => setPagesPerRow(pages)}
                            aria-pressed={pagesPerRow === pages}
                            style={actionButton}
                          >
                            {PAGES_PER_ROW_LABELS[pages]}
                          </button>
                        ))}
                      </span>
                    </>
                  )}
                  <span style={controlCluster}>
                    <span style={{ fontSize: 13 }}>Text size</span>
                    <button
                      onClick={zoomOut}
                      disabled={zoomIndex === 0}
                      style={actionButton}
                      title="Smaller card text (-)"
                    >
                      A−
                    </button>
                    <span
                      style={{
                        fontSize: 13,
                        minWidth: "4ch",
                        textAlign: "center",
                        fontVariantNumeric: "tabular-nums",
                      }}
                    >
                      {cardZoom}%
                    </span>
                    <button
                      onClick={zoomIn}
                      disabled={zoomIndex === CARD_ZOOMS.length - 1}
                      style={actionButton}
                      title="Larger card text (+)"
                    >
                      A+
                    </button>
                  </span>
                </ActionGroup>
                {/* Last and on its own, away from the buttons that only put the card off, since
                    it throws away the card's schedule */}
                <ActionGroup
                  label="Reset scheduling"
                  tone={TONES.red}
                >
                  <button
                    onClick={forget}
                    style={toned(TONES.red)}
                  >
                    Forget Card
                  </button>
                  <span className="hint">
                    Starts the card again as new; its review log is kept.
                  </span>
                </ActionGroup>
              </div>
            </details>

            {card.keywords.length > 0 && (
              <details>
                <summary style={{ cursor: "pointer", fontSize: 13 }}>
                  Browse Keywords ({card.keywords.length})
                </summary>
                <div
                  style={{
                    display: "flex",
                    gap: 6,
                    flexWrap: "wrap",
                    marginTop: 8,
                  }}
                >
                  {card.keywords.map((k) => (
                    <button
                      key={k}
                      onClick={() => browseKeyword(k)}
                      style={toned(TONES.gray)}
                    >
                      {k}
                    </button>
                  ))}
                </div>
                {keywordResults && (
                  <div style={{ marginTop: 8, fontSize: 13 }}>
                    <div style={sectionLabel}>Notes linked to “{keywordResults.keyword}”</div>
                    {keywordResults.notes.length === 0 && (
                      <div style={{ color: "var(--text-muted)" }}>No notes found.</div>
                    )}
                    {keywordResults.notes.map((n) => (
                      <div key={n.id}>
                        <a
                          href="#"
                          onClick={(e) => {
                            e.preventDefault();
                            openNote(n.id);
                          }}
                        >
                          Note {n.id}
                        </a>
                        <span style={{ color: "var(--text-muted)" }}> — {n.data.slice(0, 80)}</span>
                      </div>
                    ))}
                  </div>
                )}
              </details>
            )}

            {card.linked_notes.length > 0 && (
              <details>
                <summary style={{ cursor: "pointer", fontSize: 13 }}>
                  Open Linked Notes ({card.linked_notes.length})
                </summary>
                <div
                  style={{
                    display: "flex",
                    gap: 6,
                    flexWrap: "wrap",
                    marginTop: 8,
                  }}
                >
                  {card.linked_notes.map((ln) => (
                    <button
                      key={`${ln.searched_keyword}-${ln.note_id}`}
                      onClick={() => openNote(ln.note_id)}
                      style={toned(TONES.gray)}
                    >
                      {ln.searched_keyword} ({formatNoteId(ln.note_id)})
                      <LinkRelationMark relation={ln.relation} />
                    </button>
                  ))}
                </div>
              </details>
            )}
          </div>
        </div>
      )}
    </div>
  );
}
