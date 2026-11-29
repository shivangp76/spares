import { useEffect, useRef, useState } from "react";
import { dataChanged, useDataVersion } from "../dataVersion";
import { useNavigate } from "react-router-dom";
import { loginPath } from "../login";
import {
  createParser,
  deleteParser,
  getKnownParserNames,
  listParsers,
  updateParser,
} from "../api/client";
import ActionResult, { type ActionOutcome } from "../components/ActionResult";
import { NavbarHelp } from "../components/Navbar";
import { ResizableHeader } from "../components/tableColumns";
import { useAuth } from "../hooks/useAuth";
import { useRowKeys } from "../hooks/useRowKeys";
import { useTableWidths } from "../hooks/useTableWidths";
import type { ParserResponse } from "../types/spares";
import { errorMessage, td, th } from "../utils";
import PageTitle from "../components/PageTitle";
import Skeleton from "../components/Skeleton";

// Enough to list every parser on one page
const PARSERS_LIMIT = 1000;
const input: React.CSSProperties = {
  padding: "6px 10px",
  fontSize: 14,
  border: "1px solid var(--border-strong)",
  borderRadius: 4,
};
const smallButton: React.CSSProperties = { padding: "2px 8px", fontSize: 12 };

/** `spares parser list/add/edit/delete`. */
export default function ParsersPage() {
  const { credentials } = useAuth();
  const navigate = useNavigate();
  const [parsers, setParsers] = useState<ParserResponse[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  // What the last action did, numbered so each gets a fresh Undo button
  const [result, setResult] = useState<{
    seq: number;
    outcome: ActionOutcome;
  } | null>(null);
  const [newName, setNewName] = useState("");
  const [newBase, setNewBase] = useState("");
  const [renaming, setRenaming] = useState<{
    id: number;
    name: string;
    base: string;
    extraConfig: Record<string, unknown>;
  } | null>(null);
  // The parsers spares has code for. Null until fetched, or if that failed, so no parser is flagged.
  const [known, setKnown] = useState<string[] | null>(null);
  const widths = useTableWidths("parsers");
  // Fetch again after an undo, redo or sync elsewhere changed what is shown
  const dataVersion = useDataVersion();

  useEffect(() => {
    if (!credentials) {
      navigate(loginPath());
      return;
    }
    listParsers(1, PARSERS_LIMIT).then(setParsers, (e) =>
      setError(errorMessage(e)),
    );
    getKnownParserNames().then(setKnown, () => {});
  }, [credentials, navigate, dataVersion]);

  // The known parsers not added yet, which are the ones worth adding
  const addable =
    known?.filter((name) => !parsers?.some((p) => p.name === name)) ?? [];

  /** Shows `message`, with Undo for `eventIds`, numbered so each gets a fresh Undo button. */
  const setStatus = (message: string, eventIds: number[] = []) =>
    setResult((prev) => ({
      seq: (prev?.seq ?? 0) + 1,
      outcome: { message, eventIds },
    }));

  async function run(action: () => Promise<string | ActionOutcome>) {
    try {
      const outcome = await action();
      if (typeof outcome === "string") setStatus(outcome);
      else setStatus(outcome.message, outcome.eventIds);
    } catch (e) {
      setStatus(errorMessage(e));
    }
  }

  function parserBase(parser: ParserResponse): string {
    return typeof parser.config?.base === "string" ? parser.config.base : "";
  }

  function startEditing(parser: ParserResponse) {
    const { base, ...rest } = parser.config ?? {};
    setRenaming({
      id: parser.id,
      name: parser.name,
      base: typeof base === "string" ? base : "",
      extraConfig: rest,
    });
  }

  function add() {
    const name = newName.trim();
    if (!name) return;
    const base = newBase.trim();
    run(async () => {
      const parser = await createParser(name, base ? { base } : undefined);
      setParsers((prev) => (prev ? [...prev, parser] : prev));
      setNewName("");
      setNewBase("");
      return `Parser \`${parser.name}\` added.`;
    });
  }

  function rename() {
    if (!renaming) return;
    const { id, name, base, extraConfig } = renaming;
    if (!name.trim()) return;
    const config = base
      ? { ...extraConfig, base }
      : { ...extraConfig };
    run(async () => {
      const parser = await updateParser(id, name.trim(), config);
      setParsers(
        (prev) => prev?.map((p) => (p.id === id ? parser : p)) ?? prev,
      );
      setRenaming(null);
      return `Parser ${id} updated to \`${parser.name}\`.`;
    });
  }

  function remove(parser: ParserResponse) {
    run(async () => {
      const eventId = await deleteParser(parser.id);
      setParsers((prev) => prev?.filter((p) => p.id !== parser.id) ?? prev);
      return {
        message: `Parser \`${parser.name}\` deleted.`,
        eventIds: eventId === null ? [] : [eventId],
      };
    });
  }

  const tableBody = useRef<HTMLTableSectionElement>(null);
  const keys = useRowKeys({
    count: parsers?.length ?? 0,
    body: tableBody,
    edit: {
      description: "Edit the highlighted parser",
      run: (i) => startEditing(parsers![i]),
    },
    remove: {
      description: "Delete the highlighted parser, with Undo after",
      run: (i) => remove(parsers![i]),
    },
  });

  return (
    <div className="page">
      <NavbarHelp help={keys.help} />
      <PageTitle>Parsers</PageTitle>

      <div
        className="search-row"
        style={{ display: "flex", gap: 8, marginBottom: 16 }}
      >
        <input
          value={newName}
          onChange={(e) => setNewName(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter") add();
          }}
          placeholder={
            addable.length > 0
              ? `New parser, e.g. ${addable[0]}`
              : "New parser name"
          }
          list="known-parsers"
          style={{ ...input, flex: 1, maxWidth: 300 }}
        />
        <datalist id="known-parsers">
          {addable.map((name) => (
            <option key={name} value={name} />
          ))}
        </datalist>
        {known && known.length > 0 && (
          <select
            aria-label="Base parser"
            value={newBase}
            onChange={(e) => setNewBase(e.target.value)}
            style={input}
            title="Optional built-in parser to base a custom variant on"
          >
            <option value="">Built-in (no base)</option>
            {known.map((name) => (
              <option key={name} value={name}>
                Base: {name}
              </option>
            ))}
          </select>
        )}
        <button
          onClick={add}
          disabled={!newName.trim()}
          className="touch-target-small"
        >
          Add
        </button>
      </div>

      {result && (
        <div style={{ marginBottom: 12 }}>
          <ActionResult
            key={result.seq}
            outcome={result.outcome}
            onReverted={dataChanged}
          />
        </div>
      )}
      {error && (
        <div style={{ color: "var(--error)", marginBottom: 12 }}>{error}</div>
      )}
      {!parsers && !error && <Skeleton lines={4} />}

      {parsers && (
        <div className="table-scroll">
          <table className="data-table">
            <thead>
              <tr>
                <ResizableHeader widths={widths} column="id" label="ID" />
                <ResizableHeader widths={widths} column="name" label="Name" />
                <th style={th} />
              </tr>
            </thead>
            <tbody ref={tableBody}>
              {parsers.map((parser, i) => (
                <tr
                  key={parser.id}
                  style={
                    i === keys.highlighted
                      ? { background: "var(--selected)" }
                      : undefined
                  }
                >
                  <td style={widths.style("id", td)}>{parser.id}</td>
                  <td style={widths.style("name", td)}>
                    {renaming?.id === parser.id ? (
                      <span style={{ display: "inline-flex", gap: 6, flexWrap: "wrap" }}>
                        <input
                          autoFocus
                          value={renaming.name}
                          onChange={(e) =>
                            setRenaming({ ...renaming, name: e.target.value })
                          }
                          onKeyDown={(e) => {
                            if (e.key === "Enter") rename();
                            if (e.key === "Escape") setRenaming(null);
                          }}
                          aria-label="Parser name"
                          style={input}
                        />
                        {known && known.length > 0 && (
                          <select
                            aria-label="Base parser"
                            value={renaming.base}
                            onChange={(e) =>
                              setRenaming({ ...renaming, base: e.target.value })
                            }
                            style={input}
                          >
                            <option value="">Built-in (no base)</option>
                            {known.map((name) => (
                              <option key={name} value={name}>
                                Base: {name}
                              </option>
                            ))}
                          </select>
                        )}
                      </span>
                    ) : (
                      (() => {
                        const base = parserBase(parser);
                        const isKnown =
                          !known ||
                          known.includes(parser.name) ||
                          (base.length > 0 && known.includes(base));
                        return (
                          <>
                            {parser.name}
                            {base && (
                              <span
                                style={{
                                  marginLeft: 8,
                                  fontSize: 12,
                                  color: "var(--muted)",
                                }}
                              >
                                (base: {base})
                              </span>
                            )}
                            {!isKnown && (
                              <div
                                style={{ fontSize: 12, color: "var(--warning)" }}
                              >
                                spares has no parser by this name, so notes can't be
                                written for it. Its parsers are {known!.join(", ")} (or
                                set a base parser for a custom variant).
                              </div>
                            )}
                          </>
                        );
                      })()
                    )}
                  </td>
                  <td
                    style={{ ...td, whiteSpace: "nowrap", textAlign: "right" }}
                  >
                    <span style={{ display: "inline-flex", gap: 4 }}>
                      {renaming?.id === parser.id ? (
                        <>
                          <button
                            onClick={rename}
                            className="touch-target-small"
                            style={smallButton}
                          >
                            Save
                          </button>
                          <button
                            onClick={() => setRenaming(null)}
                            className="touch-target-small"
                            style={smallButton}
                          >
                            Cancel
                          </button>
                        </>
                      ) : (
                        <button
                          onClick={() => startEditing(parser)}
                          className="touch-target-small"
                          style={smallButton}
                        >
                          Edit
                        </button>
                      )}
                      <button
                        onClick={() => remove(parser)}
                        className="touch-target-small"
                        style={{ ...smallButton, color: "var(--danger)" }}
                      >
                        Delete
                      </button>
                    </span>
                  </td>
                </tr>
              ))}
              {parsers.length === 0 && (
                <tr>
                  <td
                    colSpan={3}
                    className="empty-state"
                  >
                    No parsers
                    {addable.length > 0 &&
                      `. Add one of ${addable.join(", ")} to write notes in it.`}
                  </td>
                </tr>
              )}
            </tbody>
          </table>
        </div>
      )}
    </div>
  );
}
