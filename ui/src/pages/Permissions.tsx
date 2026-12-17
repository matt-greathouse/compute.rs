import { Access } from "../components/Access";
import type { View } from "../hooks/useSettingsView";
import { ArrowUpRight } from "lucide-react";
import { Row } from "../components/Controls";
import css from "../settings.module.css";

export function Permissions({ view }: { view: View }) {
  const { info, access, run } = view;
  const needs =
    access?.accessibility === false || access?.screen_capture === false;
  return (
    <>
      <Access view={view} />
      <details className={css.disclosure} key={String(needs)} open={needs}>
        <summary>
          Operating system permissions{" "}
          <small>
            {!access
              ? "Checking…"
              : needs
                ? "Needs attention"
                : access.screen_capture === null
                  ? "Ask on use"
                  : "Available"}
          </small>
        </summary>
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

        <div className={css.actions}>
          <button onClick={() => run("permissions")}>Refresh</button>
          <button
            disabled={view.saved.access !== "full" || view.s.access !== "full"}
            onClick={() => run("test-capture")}
          >
            Test capture
          </button>
          {info.platform === "macos" && (
            <button onClick={() => run("request")}>Request access</button>
          )}
        </div>
      </details>
    </>
  );
}
