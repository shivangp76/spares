import { useCallback, useEffect, useState } from "react";
import { Link } from "react-router-dom";

import {
  applyOptimizeProposal,
  discardOptimizeProposal,
  dismissOptimizeSuggestion,
  getOptimizeStatus,
} from "../api/client";
import { useAuth } from "../hooks/useAuth";
import { runOnServer } from "../local/copy";
import { forgetOldDismissal, oldDismissal, sinceOptimized } from "../optimizeNudge";
import type { OptimizeStatusResponse } from "../types/spares";
import { errorMessage } from "../utils";
import ActionResult, { type ActionOutcome } from "./ActionResult";

/**
 * Suggests optimizing the scheduler's parameters when the host does (`suggested`: after enough
 * reviews or days since they were fitted or the suggestion was dismissed), which the host can be
 * told to dismiss, and offers parameters the host fitted by itself
 * (`auto_optimize`), which change nothing until applied. `onOptimize` optimizes where the page
 * can; without it, the suggestion links to the Statistics page.
 */
export default function OptimizeNudge({
  onOptimize,
  onChanged,
  revision = 0,
}: {
  onOptimize?: () => void;
  /** After applying parameters, or undoing that */
  onChanged?: () => void;
  /** Changing it asks the host again, e.g. after optimizing */
  revision?: number;
}) {
  const { credentials } = useAuth();
  const schedulerName = credentials?.schedulerName;
  const [status, setStatus] = useState<OptimizeStatusResponse | null>(null);
  const [dismissed, setDismissed] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [outcome, setOutcome] = useState<ActionOutcome | null>(null);

  // Errors are ignored: this is a suggestion, and the server may be offline
  const refresh = useCallback(() => {
    if (schedulerName) getOptimizeStatus(schedulerName).then(setStatus, () => {});
  }, [schedulerName]);
  // A dismissal this browser kept before the host did goes to the host, once
  useEffect(() => {
    const old = oldDismissal();
    if (!schedulerName || !old) return;
    dismissOptimizeSuggestion(schedulerName, old).then(
      () => {
        forgetOldDismissal();
        refresh();
      },
      () => {},
    );
  }, [schedulerName, refresh]);
  useEffect(() => {
    refresh();
  }, [refresh, revision]);
  // While the host fits parameters by itself, look again for its proposal
  useEffect(() => {
    if (!status?.optimizing) return;
    const timer = setInterval(refresh, 5000);
    return () => clearInterval(timer);
  }, [status?.optimizing, refresh]);

  // Hidden at once; if the host can't be reached, it shows again on the next visit
  function dismiss() {
    if (!schedulerName) return;
    setDismissed(true);
    dismissOptimizeSuggestion(schedulerName).catch(() => {});
  }

  async function apply() {
    if (!schedulerName) return;
    setBusy(true);
    setError(null);
    try {
      const { result, local } = await runOnServer(() => applyOptimizeProposal(schedulerName));
      setOutcome({
        message: "Saved the new parameters and rescheduled every card.",
        eventIds: local || result.event_id === null ? [] : [result.event_id],
      });
      onChanged?.();
      refresh();
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  }

  async function discard() {
    if (!schedulerName) return;
    setBusy(true);
    setError(null);
    try {
      await discardOptimizeProposal(schedulerName);
      refresh();
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  }

  if (outcome)
    return (
      <ActionResult
        outcome={outcome}
        onReverted={() => {
          onChanged?.();
          refresh();
        }}
      />
    );
  if (!status?.optimizable) return null;
  const proposal = status.proposal;
  if (proposal)
    return (
      <div
        className="optimize-nudge"
        role="status"
      >
        <span>
          New parameters predict your reviews better (log loss{" "}
          {proposal.current.log_loss.toFixed(3)} → {proposal.optimized.log_loss.toFixed(3)}): apply
          and reschedule?
        </span>
        <span className="optimize-nudge-actions">
          <button
            onClick={apply}
            disabled={busy}
            className="touch-target-small"
          >
            {busy ? "Applying…" : "Apply and reschedule"}
          </button>
          <button
            onClick={discard}
            disabled={busy}
            className="touch-target-small"
          >
            Discard
          </button>
        </span>
        {error && <span className="error-text">{error}</span>}
      </div>
    );
  if (!status.suggested || dismissed) return null;
  return (
    <div
      className="optimize-nudge"
      role="status"
    >
      <span>{sinceOptimized(status)}: optimize now?</span>
      <span className="optimize-nudge-actions">
        {onOptimize ? (
          <button
            onClick={onOptimize}
            className="touch-target-small"
          >
            Optimize now
          </button>
        ) : (
          <Link
            to="/statistics#stat-scheduler"
            className="touch-target-small"
          >
            Optimize now
          </Link>
        )}
        <button
          onClick={dismiss}
          className="touch-target-small"
          title="Hidden until as many reviews or days have passed again"
        >
          Dismiss
        </button>
      </span>
    </div>
  );
}
