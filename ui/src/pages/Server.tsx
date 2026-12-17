import type { View } from "../hooks/useSettingsView";
import { Plug, Play, Square } from "lucide-react";
import { Panel, Row } from "../components/Controls";
import { invoke } from "@tauri-apps/api/core";

export function Server({ view }: { view: View }) {
  const {
    s,
    keys,
    dirty,
    problem,
    status,
    busy,
    running,
    restart,
    change,
    task,
    secret,
    run,

    tell,
  } = view;
  return (
    <>
      <Panel label="Local server">
        <Row
          title={"Server " + status}
          hint={
            s.access === "unconfigured"
              ? "Choose an access level in Permissions first."
              : restart
                ? "Restart to apply saved changes."
                : dirty
                  ? "Save or discard edits before starting the server."
                  : "HTTP /v2 · MCP /mcp"
          }
        >
          {running && (
            <button onClick={() => run("stop")}>
              <Square />
              Stop
            </button>
          )}
          <button
            disabled={
              s.access === "unconfigured" ||
              dirty ||
              status === "starting" ||
              status === "stopping" ||
              status === "checking"
            }
            onClick={() => run(running ? "restart" : "start")}
          >
            <Play />
            {running ? "Restart" : "Start"}
          </button>
        </Row>
        <Row
          title="Listen address"
          hint="Use 127.0.0.1 to keep traffic on this computer."
        >
          <input
            aria-label="Listen address"
            value={s.listen}
            onChange={(e) => change({ listen: e.target.value })}
          />
        </Row>
        <Row
          title="Bearer token"
          hint="Required for network access. Leave blank to keep the current token."
        >
          {secret("server-token")}
        </Row>
        <Row title="Allowed origins" hint="One origin per line">
          <textarea
            aria-label="Allowed origins"
            value={s.origins.join("\n")}
            onChange={(e) => change({ origins: e.target.value.split("\n") })}
          />
        </Row>
        <Row
          title="Check configuration"
          hint="Check whether the listener can use this port. No changes will be saved."
        >
          <button
            disabled={busy || !!problem}
            onClick={() =>
              task(async () => {
                const draft = {
                  ...s,
                  origins: s.origins.map((o) => o.trim()).filter(Boolean),
                };
                tell(
                  await invoke<string>("test_server", {
                    draft,
                    tokenPresent: !!keys["server-token"]?.trim(),
                  }),
                );
              })
            }
          >
            <Plug />
            Test server
          </button>
        </Row>
      </Panel>
    </>
  );
}
