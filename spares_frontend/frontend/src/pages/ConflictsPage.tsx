import { useCallback, useEffect, useState } from "react";
import { dataChanged, useDataVersion } from "../dataVersion";
import { Link, useNavigate } from "react-router-dom";
import { loginPath } from "../login";
import {
  listSyncConflicts,
  resolveSyncConflict,
  type ChangedPassage,
  type ConflictResolution,
  type SyncConflict,
} from "../api/client";
import { useAuth } from "../hooks/useAuth";
import { errorMessage, formatNoteId, sectionLabel } from "../utils";
import PageTitle from "../components/PageTitle";

function conflictDescription(conflict: SyncConflict): string {
  const isOrigin = conflict.is_origin ?? true;
  if (isOrigin) {
    switch (conflict.kind) {
      case "text":
        return "Both sides changed the same lines. This side’s text was kept.";
      case "deleted_there":
        return "The other side deleted the note, which was edited here. It was kept.";
      case "deleted_here":
        return "This side deleted the note, which the other side edited. It came back with that side’s text.";
    }
  }
  const origin =
    conflict.origin_device ??
    (conflict.replica != null
      ? `device #${conflict.replica}`
      : "a synced device");
  switch (conflict.kind) {
    case "text":
      return `Both ${origin} and the server changed the same lines. ${origin}’s text was kept as the current note.`;
    case "deleted_there":
      return `The server deleted the note while ${origin} edited it. ${origin}’s edited note was kept.`;
    case "deleted_here":
      return `${origin} deleted the note while the server edited it. The server’s edited note was kept.`;
  }
}

function hasConflictMarkers(text: string): boolean {
  return /^(<{7}|={7}|>{7})/m.test(text);
}

const textBox: React.CSSProperties = {
  margin: 0,
  padding: 8,
  whiteSpace: "pre-wrap",
  wordBreak: "break-word",
  fontFamily: "ui-monospace, SFMono-Regular, Menlo, monospace",
  fontSize: 13,
  background: "var(--surface)",
  borderRadius: 4,
  maxHeight: 320,
  overflow: "auto",
};

function Side({
  label,
  text,
  changes,
}: {
  label: string;
  text: string | null;
  changes?: ChangedPassage[] | null;
}) {
  return (
    <div style={{ flex: "1 1 280px", minWidth: 0 }}>
      <div style={sectionLabel}>{label}</div>
      {text === null ? (
        <p style={{ margin: 0, color: "var(--text-muted)" }}>Deleted</p>
      ) : changes ? (
        <>
          {changes.length === 0 && <p>No changes since the last sync.</p>}
          {changes.map(({ line, removed, added }, index) => (
            <div key={index}>
              <small>{line ? `Base line ${line}` : "Start of note"}</small>
              <pre style={textBox}>
                {removed && <del>{removed}</del>}
                {added && <ins>{added}</ins>}
              </pre>
            </div>
          ))}
          <details>
            <summary>Full text</summary>
            <pre style={textBox}>{text}</pre>
          </details>
        </>
      ) : (
        <pre style={textBox}>{text}</pre>
      )}
    </div>
  );
}

function Conflict({
  conflict,
  onResolve,
}: {
  conflict: SyncConflict;
  onResolve: (resolution: ConflictResolution) => Promise<void>;
}) {
  const [editing, setEditing] = useState<string | null>(null);
  const [editError, setEditError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const noteId = formatNoteId(conflict.note_id);
  const isOrigin = conflict.is_origin ?? true;
  const originLabel =
    conflict.origin_device ??
    (conflict.replica != null
      ? `device #${conflict.replica}`
      : "synced device");
  const localLabel = isOrigin
    ? "This side (now)"
    : `Current note (kept from ${originLabel})`;
  const remoteLabel = isOrigin ? "Other side" : "Server version before sync";

  async function resolve(resolution: ConflictResolution) {
    if (typeof resolution === "object" && hasConflictMarkers(resolution.text)) {
      setEditError(
        "Remove the conflict markers (<<<<<<<, =======, >>>>>>>) before saving.",
      );
      return;
    }
    setEditError(null);
    setBusy(true);
    try {
      await onResolve(resolution);
    } finally {
      setBusy(false);
    }
  }

  return (
    <section
      style={{ borderTop: "1px solid var(--border)", padding: "12px 0" }}
    >
      <h3 style={{ margin: "0 0 4px" }}>
        Note{" "}
        <Link to={`/notes?q=${encodeURIComponent(`id=${noteId}`)}`}>
          {noteId}
        </Link>
      </h3>
      <p
        style={{
          margin: "0 0 8px",
          fontSize: 13,
          color: "var(--text-secondary)",
        }}
      >
        {conflictDescription(conflict)} Found{" "}
        {new Date(conflict.created_at * 1000).toLocaleString()}.
      </p>
      <div className={editing === null ? undefined : "conflict-edit"}>
        <div className="conflict-passages">
          <Side
            label={localLabel}
            text={conflict.local}
            changes={conflict.local_changes}
          />
          <Side
            label={remoteLabel}
            text={conflict.remote}
            changes={conflict.remote_changes}
          />
        </div>
        {editing !== null && (
          <div>
            <textarea
              aria-label="Merged note"
              value={editing}
              onChange={(e) => {
                setEditing(e.target.value);
                if (editError) setEditError(null);
              }}
              rows={12}
              style={{
                width: "100%",
                fontFamily: "ui-monospace, SFMono-Regular, Menlo, monospace",
                fontSize: 13,
              }}
            />
            {editError && (
              <p
                role="alert"
                style={{
                  margin: "4px 0 0",
                  color: "var(--tone-red-fg)",
                  fontSize: 13,
                }}
              >
                {editError}
              </p>
            )}
          </div>
        )}
      </div>
      {conflict.base !== null && (
        <details style={{ marginTop: 8 }}>
          <summary style={{ cursor: "pointer", fontSize: 13 }}>
            Text at the last sync
          </summary>
          <pre style={{ ...textBox, marginTop: 4 }}>{conflict.base}</pre>
        </details>
      )}
      <div style={{ display: "flex", gap: 8, flexWrap: "wrap", marginTop: 8 }}>
        {editing !== null ? (
          <>
            <button onClick={() => resolve({ text: editing })} disabled={busy}>
              Save This Text
            </button>
            <button
              onClick={() => {
                setEditing(null);
                setEditError(null);
              }}
              disabled={busy}
            >
              Cancel
            </button>
          </>
        ) : (
          <>
            {conflict.local !== null && (
              <button onClick={() => resolve("keep")} disabled={busy}>
                {isOrigin ? "Keep This Side" : "Keep Current Note"}
              </button>
            )}
            {conflict.local !== null && conflict.remote !== null && (
              <button
                onClick={() => resolve({ text: conflict.remote! })}
                disabled={busy}
              >
                {isOrigin
                  ? "Use the Other Side"
                  : "Use Pre-Sync Server Version"}
              </button>
            )}
            {conflict.merged_with_markers && (
              <button
                onClick={() => {
                  setEditError(null);
                  setEditing(conflict.merged_with_markers!);
                }}
                disabled={busy}
              >
                Edit Merge…
              </button>
            )}
            {conflict.local !== null && (
              <button
                onClick={() => {
                  setEditError(null);
                  setEditing(conflict.local);
                }}
                disabled={busy}
              >
                Edit…
              </button>
            )}
            <button
              onClick={() =>
                resolve(conflict.local === null ? "keep" : "delete")
              }
              disabled={busy}
            >
              {conflict.local === null ? "Leave It Deleted" : "Delete the Note"}
            </button>
          </>
        )}
      </div>
    </section>
  );
}

/** `spares sync conflicts`: notes a sync could not merge on its own, on the replica that found them. */
export default function ConflictsPage() {
  const { credentials } = useAuth();
  const navigate = useNavigate();
  const [conflicts, setConflicts] = useState<SyncConflict[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [status, setStatus] = useState<string | null>(null);

  // Fetch again after an undo, redo or sync elsewhere changed what is shown
  const dataVersion = useDataVersion();
  const load = useCallback(() => {
    listSyncConflicts().then(setConflicts, (e) => setError(errorMessage(e)));
  }, []);

  useEffect(() => {
    if (!credentials) {
      navigate(loginPath());
      return;
    }
    load();
  }, [credentials, navigate, load, dataVersion]);

  async function resolve(
    conflict: SyncConflict,
    resolution: ConflictResolution,
  ) {
    try {
      await resolveSyncConflict(conflict.id, resolution);
      setStatus(
        `Resolved the conflict of note ${formatNoteId(conflict.note_id)}. Other synced devices will receive it on their next sync.`,
      );
      dataChanged();
      load();
    } catch (e) {
      setStatus(errorMessage(e));
    }
  }

  return (
    <div className="page">
      <PageTitle
        description={
          <>
            Notes a sync could not merge on its own. Card ids stand in for card
            orders (o:c40 is card 40), so the same card reads the same on both
            sides.
          </>
        }
      >
        Conflicts
      </PageTitle>
      {status && (
        <p role="status" style={{ color: "var(--text-secondary)" }}>
          {status}
        </p>
      )}
      {error && (
        <p role="alert" className="error-text">
          {error}
        </p>
      )}
      {conflicts === null && !error && (
        <p className="loading-delayed">Loading…</p>
      )}
      {conflicts?.length === 0 && (
        <p className="empty-state">
          No conflicts: every sync merged on its own.
        </p>
      )}
      {conflicts?.map((conflict) => (
        <Conflict
          key={conflict.id}
          conflict={conflict}
          onResolve={(resolution) => resolve(conflict, resolution)}
        />
      ))}
    </div>
  );
}
