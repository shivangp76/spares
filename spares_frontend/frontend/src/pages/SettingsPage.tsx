import { useEffect, useState } from "react";
import { useNavigate } from "react-router-dom";

import AccountSettings from "../components/AccountSettings";
import CollectionSettings from "../components/CollectionSettings";
import DemoVersion from "../components/DemoVersion";
import LocalCopySettings from "../components/LocalCopySettings";
import PageTitle from "../components/PageTitle";
import SchedulerSettings from "../components/SchedulerSettings";
import VersionSettings from "../components/VersionSettings";
import { DEMO } from "../demo";
import { useAuth } from "../hooks/useAuth";
import { resetDemo } from "../local/demo";
import { loginPath } from "../login";
import {
  CARD_ZOOMS,
  EDITOR_FONT_LABELS,
  EDITOR_FONT_SIZES,
  EDITOR_FONTS,
  REVIEW_TAG_TARGETS,
  PAGE_WIDTH_LABELS,
  PAGE_WIDTHS,
  PAGES_PER_ROW,
  PAGES_PER_ROW_LABELS,
  setCardZoom,
  setCloseBrackets,
  setEditorFont,
  setEditorFontSize,
  setEditorLineNumbers,
  setEditorSpellcheck,
  setPageWidth,
  setPagesPerRow,
  setReadAloud,
  setReviewTagTarget,
  setShowReviewTimer,
  setSwipeToRate,
  setVimKeybindings,
  useCardZoom,
  useCloseBrackets,
  useEditorFont,
  useEditorFontSize,
  useEditorLineNumbers,
  useEditorSpellcheck,
  usePageWidth,
  usePagesPerRow,
  useReadAloud,
  useReviewTagTarget,
  useShowReviewTimer,
  useSwipeToRate,
  useVimKeybindings,
  type CardZoom,
  type EditorFontSize,
} from "../preferences";
import {
  setThemePreference,
  setTypstThemePreference,
  useThemePreference,
  useTypstThemePreference,
  type ThemePreference,
  type TypstThemePreference,
} from "../theme";

const THEMES: { value: ThemePreference; label: string }[] = [
  { value: "light", label: "Light" },
  { value: "dark", label: "Dark" },
  { value: "system", label: "System Preference" },
];

const TYPST_THEMES: { value: TypstThemePreference; label: string }[] = [
  { value: "light", label: "Light" },
  { value: "dark", label: "Dark" },
  { value: "interface", label: "Same as Interface" },
];

/** The voices this browser reads text aloud with, which some browsers list only after a while. */
function useSpeechVoices(): SpeechSynthesisVoice[] {
  const [voices, setVoices] = useState<SpeechSynthesisVoice[]>([]);
  useEffect(() => {
    if (typeof speechSynthesis === "undefined") return;
    const update = () => setVoices(speechSynthesis.getVoices());
    update();
    speechSynthesis.addEventListener("voiceschanged", update);
    return () => speechSynthesis.removeEventListener("voiceschanged", update);
  }, []);
  return voices;
}

/** The collection's settings, which every device shares, settings kept in this browser, and
    whether it keeps a copy of the collection. */
export default function SettingsPage() {
  const { credentials } = useAuth();
  const navigate = useNavigate();
  const theme = useThemePreference();
  const typstTheme = useTypstThemePreference();
  const showReviewTimer = useShowReviewTimer();
  const readAloud = useReadAloud();
  const reviewTagTarget = useReviewTagTarget();
  const swipeToRate = useSwipeToRate();
  const voices = useSpeechVoices();
  const vimKeybindings = useVimKeybindings();
  const editorFontSize = useEditorFontSize();
  const editorFont = useEditorFont();
  const editorLineNumbers = useEditorLineNumbers();
  const editorSpellcheck = useEditorSpellcheck();
  const closeBrackets = useCloseBrackets();
  const pageWidth = usePageWidth();
  const cardZoom = useCardZoom();
  const pagesPerRow = usePagesPerRow();

  useEffect(() => {
    if (!credentials) navigate(loginPath());
  }, [credentials, navigate]);

  return (
    <div className="page">
      <PageTitle>Settings</PageTitle>

      <CollectionSettings />

      <h2 className="settings-heading">Web app</h2>
      <p
        className="field-hint"
        style={{ marginBottom: 12 }}
      >
        Synced across your browsers in the collection&apos;s settings (<code>[web]</code>).
      </p>

      <fieldset className="settings-section">
        <legend className="section-label">Review</legend>
        <label className="checkbox-label">
          <input
            type="checkbox"
            checked={showReviewTimer}
            onChange={(e) => setShowReviewTimer(e.target.checked)}
          />
          Show the running recall and rate timer
        </label>
        <p className="field-hint">
          Both durations are still recorded, and shown after each card is rated.
        </p>
        <div className="settings-choices settings-row">
          <span>
            <kbd>T</kbd> tags the:
          </span>
          {REVIEW_TAG_TARGETS.map((target) => (
            <label
              key={target}
              className="checkbox-label"
            >
              <input
                type="radio"
                name="review-tag-target"
                value={target}
                checked={reviewTagTarget === target}
                onChange={() => setReviewTagTarget(target)}
              />
              {target === "card" ? "Card" : "Note"}
            </label>
          ))}
        </div>
        <p className="field-hint">
          While reviewing, <kbd>T</kbd> asks for a tag for the card shown, or its whole note,
          offering the last tag used. Tab switches between them for one tag. A card tag can make one
          cloze of a note read-only, with a preset whose query finds it.
        </p>
        <label className="checkbox-label settings-row">
          <input
            type="checkbox"
            checked={readAloud}
            onChange={(e) => setReadAloud(e.target.checked)}
          />
          Read card text aloud
        </label>
        <p className="field-hint">
          For text marked with <code>tts</code>, read by this browser&apos;s voices. Audio clips
          play either way.
        </p>
        <details style={{ fontSize: 13, marginTop: 8 }}>
          <summary style={{ cursor: "pointer" }}>Voices in this browser ({voices.length})</summary>
          {voices.length === 0 ? (
            <p style={{ color: "var(--text-muted)", margin: "4px 0 0" }}>
              This browser lists no voices.
            </p>
          ) : (
            <>
              <p style={{ color: "var(--text-muted)", margin: "4px 0" }}>
                Name one in a note, e.g. <code>tts:fr_FR,1,Thomas</code>, to read with it where it
                is available.
              </p>
              <ul
                style={{
                  margin: 0,
                  paddingLeft: 20,
                  maxHeight: 240,
                  overflowY: "auto",
                }}
              >
                {voices.map((voice) => (
                  <li key={voice.voiceURI}>
                    {voice.name}{" "}
                    <span style={{ color: "var(--text-muted)" }}>
                      ({voice.lang}){voice.default ? ", default" : ""}
                    </span>
                  </li>
                ))}
              </ul>
            </>
          )}
        </details>
      </fieldset>

      <fieldset className="settings-section">
        <legend className="section-label">Editor</legend>
        <label className="checkbox-label">
          <input
            type="checkbox"
            checked={vimKeybindings}
            onChange={(e) => setVimKeybindings(e.target.checked)}
          />
          Vim keybindings in the note editor and typed answers, and j and k to move through lists
        </label>
        <p className="field-hint">
          Off by default on touchscreens, since a phone keyboard can&apos;t leave Vim&apos;s normal
          mode to type. Synced separately for mouse and touchscreen browsers.
        </p>
        <label className="settings-row">
          Text size:
          <select
            value={editorFontSize}
            onChange={(e) => setEditorFontSize(e.target.value as EditorFontSize)}
          >
            {EDITOR_FONT_SIZES.map((size) => (
              <option
                key={size}
                value={size}
              >
                {size}px
              </option>
            ))}
          </select>
        </label>
        <div className="settings-choices settings-row">
          <span>Font:</span>
          {EDITOR_FONTS.map((font) => (
            <label
              key={font}
              className="checkbox-label"
            >
              <input
                type="radio"
                name="editor-font"
                value={font}
                checked={editorFont === font}
                onChange={() => setEditorFont(font)}
              />
              {EDITOR_FONT_LABELS[font]}
            </label>
          ))}
        </div>
        <p className="field-hint">
          For the note editor&apos;s text, tags and keywords. The typed answer box while reviewing
          is unchanged.
        </p>
        <label className="checkbox-label settings-row">
          <input
            type="checkbox"
            checked={editorLineNumbers}
            onChange={(e) => setEditorLineNumbers(e.target.checked)}
          />
          Line numbers beside the note&apos;s text
        </label>
        <p className="field-hint">Never on phones, to give the text the width.</p>
        <label className="checkbox-label settings-row">
          <input
            type="checkbox"
            checked={editorSpellcheck}
            onChange={(e) => setEditorSpellcheck(e.target.checked)}
          />
          Mark misspelled words in the note&apos;s text
        </label>
        <p className="field-hint">
          With the browser&apos;s spellchecker, in the languages it is set to check.
        </p>
        <label className="checkbox-label settings-row">
          <input
            type="checkbox"
            checked={closeBrackets}
            onChange={(e) => setCloseBrackets(e.target.checked)}
          />
          Type the closing bracket or quote along with the opening one
        </label>
      </fieldset>

      <h2 className="settings-heading">This browser</h2>
      <p
        className="field-hint"
        style={{ marginBottom: 12 }}
      >
        Kept on this browser only.
      </p>

      <fieldset className="settings-section">
        <legend className="section-label">Theme</legend>
        <div className="settings-choices">
          {THEMES.map(({ value, label }) => (
            <label
              key={value}
              className="checkbox-label"
            >
              <input
                type="radio"
                name="theme"
                value={value}
                checked={theme === value}
                onChange={() => setThemePreference(value)}
              />
              {label}
            </label>
          ))}
        </div>
      </fieldset>

      <fieldset className="settings-section">
        <legend className="section-label">Layout</legend>
        <div className="settings-choices">
          <span>Page width:</span>
          {PAGE_WIDTHS.map((width) => (
            <label
              key={width}
              className="checkbox-label"
            >
              <input
                type="radio"
                name="page-width"
                value={width}
                checked={pageWidth === width}
                onChange={() => setPageWidth(width)}
              />
              {PAGE_WIDTH_LABELS[width]}
            </label>
          ))}
        </div>
        <p className="field-hint">
          For large screens. Also changed with w while reviewing. Typst pages that fit the screen
          get longer lines, and pages of a fixed size get larger.
        </p>
        <label className="settings-row">
          Card text size:
          <select
            value={cardZoom}
            onChange={(e) => setCardZoom(e.target.value as CardZoom)}
          >
            {CARD_ZOOMS.map((zoom) => (
              <option
                key={zoom}
                value={zoom}
              >
                {zoom}%
              </option>
            ))}
          </select>
        </label>
        <p className="field-hint">
          Wherever cards are shown. Also changed with + and - while reviewing. Typst pages that fit
          the screen are laid out narrower and scaled up; pages of a fixed size are unchanged.
        </p>
        <div className="settings-choices settings-row">
          <span>Typst pages per row:</span>
          {PAGES_PER_ROW.map((pages) => (
            <label
              key={pages}
              className="checkbox-label"
            >
              <input
                type="radio"
                name="pages-per-row"
                value={pages}
                checked={pagesPerRow === pages}
                onChange={() => setPagesPerRow(pages)}
              />
              {PAGES_PER_ROW_LABELS[pages]}
            </label>
          ))}
        </div>
        <p className="field-hint">
          For cards of several pages, wherever they are shown. Two When Wide shows two side by side
          once the card is at least 1000 pixels wide, e.g. with the Wide page width. Always one on
          phones.
        </p>
      </fieldset>

      <fieldset className="settings-section">
        <legend className="section-label">Typst Cards</legend>
        <div className="settings-choices">
          {TYPST_THEMES.map(({ value, label }) => (
            <label
              key={value}
              className="checkbox-label"
            >
              <input
                type="radio"
                name="typst-theme"
                value={value}
                checked={typstTheme === value}
                onChange={() => setTypstThemePreference(value)}
              />
              {label}
            </label>
          ))}
        </div>
        <p className="field-hint">
          Also set by the Dark/Light button on each card. Dark inverts the page&apos;s colours,
          images included.
        </p>
      </fieldset>

      <fieldset className="settings-section">
        <legend className="section-label">Review on this device</legend>
        <SchedulerSettings />
        <label className="checkbox-label settings-row">
          <input
            type="checkbox"
            checked={swipeToRate}
            onChange={(e) => setSwipeToRate(e.target.checked)}
          />
          Swipe to rate
        </label>
        <p className="field-hint">
          On a touchscreen, once the answer is shown: left for Again, right for Good, and up for
          Easy on a card that fits on the screen.
        </p>
      </fieldset>

      {DEMO ? (
        // The demo has no account, host or copy to set up: only its collection here
        <>
          <fieldset className="settings-section">
            <legend>Demo</legend>
            <p className="field-hint">
              The demo&apos;s notes and reviews are kept in this browser only. Starting over deletes
              your changes and loads them again.
            </p>
            <button onClick={() => void resetDemo()}>Reset demo</button>
          </fieldset>

          <DemoVersion />
        </>
      ) : (
        <>
          <AccountSettings />

          <LocalCopySettings />

          <VersionSettings />
        </>
      )}
    </div>
  );
}
