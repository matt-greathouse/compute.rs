import type { View } from "../hooks/useSettingsView";
import { Sun, Moon, Monitor, Check, RefreshCw, FolderOpen } from "lucide-react";
import { Panel, Row, Toggle } from "../components/Controls";
import css from "../settings.module.css";
const themeIcons = { system: Monitor, light: Sun, dark: Moon };
export function General({ view }: { view: View }) {
  const { info, s, commit, checkUpdates } = view;
  return (
    <>
      <section>
        <h2>Appearance</h2>
        <div className={css.themes} data-setting="Appearance">
          {(["system", "light", "dark"] as const).map((mode) => {
            const Icon = themeIcons[mode];
            return (
              <button
                key={mode}
                aria-pressed={s.theme === mode}
                onClick={() => {
                  if (s.theme !== mode) void commit({ theme: mode });
                }}
              >
                <div className={css.preview} data-style={mode}>
                  <b />
                  <i />
                  <i />
                  <i />
                  <em />
                </div>
                <span>
                  <Icon />
                  {mode}
                  {s.theme === mode && <Check />}
                </span>
              </button>
            );
          })}
        </div>
      </section>
      <Panel label="Desktop">
        <Row title="Launch at login" hint="Start quietly in the system tray.">
          <Toggle
            label="Launch at login"
            value={s.start_at_login}
            onChange={(v) => void commit({ start_at_login: v })}
          />
        </Row>
        <Recording view={view} />
      </Panel>
      <Panel label="About">
        <Row title="compute.rs" hint={"Version " + info.version}>
          {info.updates && (
            <button onClick={checkUpdates}>
              <RefreshCw />
              Check for updates
            </button>
          )}
        </Row>
      </Panel>
    </>
  );
}

function Recording({ view }: { view: View }) {
  const { s, change, run } = view;
  if (s.access !== "full")
    return (
      <Row
        title="Recording unavailable"
        hint="Recording captures the full screen. It is unavailable until Full Access is granted."
      >
        <span>Off</span>
      </Row>
    );
  return (
    <>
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
      {s.recording && (
        <>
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
        </>
      )}
    </>
  );
}
