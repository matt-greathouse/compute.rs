import type { View } from "../hooks/useSettingsView";
import { Sun, Moon, Monitor, Check, RefreshCw } from "lucide-react";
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
      <Panel label="Startup">
        <Row title="Launch at login" hint="Start quietly in the system tray.">
          <Toggle
            label="Launch at login"
            value={s.start_at_login}
            onChange={(v) => void commit({ start_at_login: v })}
          />
        </Row>
      </Panel>
      <Panel label="About">
        <Row title="Compute" hint={"Version " + info.version}>
          <button onClick={checkUpdates}>
            <RefreshCw />
            Check for updates
          </button>
        </Row>
      </Panel>
    </>
  );
}
