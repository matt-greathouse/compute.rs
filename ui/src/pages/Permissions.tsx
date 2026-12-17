import type { View } from "../hooks/useSettingsView";
import { ArrowUpRight } from "lucide-react";
import { Panel, Row } from "../components/Controls";
import css from "../settings.module.css";

export function Permissions({ view }: { view: View }) {
  const { info, access, run } = view;
  return (
    <>
      <Panel label="Desktop access">
        {(["accessibility", "screen_capture"] as const).map((k) => (
          <Row
            key={k}
            title={k === "accessibility" ? "Accessibility" : "Screen capture"}
            hint={
              k === "accessibility"
                ? "Read the controls in the active application."
                : "Take screenshots and record commands."
            }
          >
            <span className={css.badge}>
              {!access
                ? "Checking…"
                : access[k] === null
                  ? "Ask on use"
                  : access[k]
                    ? "Available"
                    : "Needs access"}
            </span>
            <button onClick={() => run(k)}>
              Settings <ArrowUpRight />
            </button>
          </Row>
        ))}
      </Panel>
      <div className={css.actions}>
        <button onClick={() => run("permissions")}>Refresh</button>
        <button onClick={() => run("test-capture")}>Test capture</button>
        {info.platform === "macos" && (
          <button onClick={() => run("request")}>Request access</button>
        )}
      </div>
    </>
  );
}
