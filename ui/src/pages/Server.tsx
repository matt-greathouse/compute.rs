import type { View } from "../hooks/useSettingsView";
import { Plug, Plus, Trash2, Play, Square } from "lucide-react";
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
    add,
    remove,
    tell,
  } = view;
  return (
    <>
      <Panel label="Local server">
        <Row
          title={"Server " + status}
          hint={
            restart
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
          hint="Checks the port and app files without running Lua or saving changes."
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
      <Panel label="Trusted Lua apps">
        {Object.entries(s.apps).map(([id, path]) => (
          <Row title={id} hint={path} key={id}>
            <button
              aria-label={"Remove " + id}
              onClick={() => remove("apps", id)}
            >
              <Trash2 />
            </button>
          </Row>
        ))}
        <Row title="Register an app">
          <button onClick={() => add("app")}>
            <Plus />
            Add app
          </button>
        </Row>
      </Panel>
    </>
  );
}
