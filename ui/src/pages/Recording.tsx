import type { View } from "../hooks/useSettingsView";
import { FolderOpen } from "lucide-react";
import { Panel, Row, Toggle } from "../components/Controls";

export function Recording({ view }: { view: View }) {
  const { s, change, run } = view;
  if (s.access !== "full")
    return (
      <Panel label="Command recording">
        <Row
          title="Recording paused"
          hint="Recording captures the full screen. It is unavailable until Full Access is granted."
        >
          <span>Off</span>
        </Row>
      </Panel>
    );
  return (
    <Panel label="Command recording">
      <Row
        title="Record desktop activity"
        hint="Saves an MP4 during app commands. Anything visible on screen may appear in the video."
      >
        <Toggle
          label="Record desktop activity"
          value={s.recording}
          onChange={(recording) => change({ recording })}
        />
      </Row>
      <Row
        title="Retention"
        hint="Older recordings are deleted when a new recording starts."
      >
        <input
          aria-label="Retention in days"
          type="number"
          min="1"
          max="3650"
          value={s.retention_days}
          onChange={(e) => change({ retention_days: +e.target.value })}
        />
        days
      </Row>
      <Row title="Local recordings">
        <button onClick={() => run("recordings")}>
          <FolderOpen />
          Open folder
        </button>
      </Row>
    </Panel>
  );
}
