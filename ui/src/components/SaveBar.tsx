import type { View } from "../hooks/useSettingsView";
import { Check, LoaderCircle, AlertCircle } from "lucide-react";
import css from "../settings.module.css";

export function SaveBar({ view }: { view: View }) {
  const {
    dirty,
    conflict,
    problem: issue,
    undo,
    notice,
    error,
    busy,
    commit,
    discard,
  } = view;
  const problem = conflict
    ? "Settings changed on disk. Your edits are still here."
    : issue;
  return (
    <footer>
      <div role="status" className={error || problem ? css.error : ""}>
        {busy ? (
          <>
            <LoaderCircle className={css.spin} />
            Working…
          </>
        ) : error || problem ? (
          <>
            <AlertCircle />
            {error || problem}
          </>
        ) : dirty ? (
          "Unsaved changes" + (notice ? " · " + notice : "")
        ) : (
          <>
            <Check />
            {notice || "Preference saved"}
          </>
        )}
      </div>
      {undo && !conflict && (
        <button disabled={busy} onClick={() => commit(undo, true)}>
          {undo.theme ? "Undo theme" : "Undo startup change"}
        </button>
      )}
      {(dirty || conflict) && (
        <>
          <button disabled={busy} onClick={discard}>
            {conflict ? "Reload…" : "Discard"}
          </button>
          <button
            className={css.primary}
            disabled={busy || !!problem}
            onClick={() => commit()}
          >
            Save changes
          </button>
        </>
      )}
    </footer>
  );
}
