import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Copy, Play, Square, RefreshCw, KeyRound } from "lucide-react";
import { Row, Toggle } from "../components/Controls";
import type { View } from "../hooks/useSettingsView";
import { listener } from "../model";
import css from "../settings.module.css";

type Source =
  "environment" | "empty-environment" | "stored" | "none" | "unavailable";
export type Connection = {
  live: { status: string; listen?: string; auth?: Source };
  source: Source;
};

export function Guides({
  url,
  authenticated,
}: {
  url: string;
  authenticated: boolean;
}) {
  const codex =
    '[mcp_servers.compute]\nurl = "' +
    url +
    '"' +
    (authenticated ? '\nbearer_token_env_var = "COMPUTE_MCP_TOKEN"' : "");
  const claude =
    "claude mcp add --transport http compute " +
    url +
    (authenticated ? ' --header "Authorization: Bearer <token>"' : "");
  return (
    <section>
      <h2>Connect an assistant</h2>
      <div className={css.guides}>
        <details>
          <summary>Codex</summary>
          <p>
            Add this to your Codex config.toml and reload Codex.{" "}
            {authenticated &&
              "Set COMPUTE_MCP_TOKEN in the Codex environment to your server token."}
          </p>
          <pre>{codex}</pre>
        </details>
        <details>
          <summary>Claude Code</summary>
          <p>
            Run this in your project.{" "}
            {authenticated &&
              "Replace the placeholder with your token. Keep it out of shared files and shell history."}
          </p>
          <pre>{claude}</pre>
        </details>
        <details>
          <summary>ChatGPT on the web</summary>
          <p>
            ChatGPT cannot connect directly to localhost. If your workspace
            supports it, configure a Secure MCP Tunnel to the local address. In
            Plugins, add a custom MCP server, select Tunnel and review
            authentication and tools. Keep compute.rs local. Enabling network
            access alone will not connect ChatGPT.
          </p>
        </details>
        <details>
          <summary>Other MCP clients</summary>
          <p>
            Add a Streamable HTTP server named compute.rs. Paste the MCP address
            above.{" "}
            {authenticated &&
              "Set the Authorization header to Bearer followed by a space and your token."}{" "}
            Refresh the tool list after changing apps or permissions.
          </p>
        </details>
      </div>
    </section>
  );
}
export function Connections({ view }: { view: View }) {
  const {
    saved,
    s,
    dirty,
    busy,
    problem,
    status,
    running,
    run,
    restart,
    token,
    setToken,
    task,
    tell,
    change,
    revision,
    refresh,
    navigate,
  } = view;
  const [state, set] = useState<Connection>(),
    [error, warn] = useState("");
  useEffect(() => {
    let active = true;
    void invoke<Connection>("connection")
      .then((result) => {
        if (active) {
          set(result);
          warn("");
        }
      })
      .catch((e) => {
        if (active) warn(String(e));
      });
    return () => {
      active = false;
    };
  }, [status, revision, refresh, saved]);
  const live = state?.live;
  const current = running && live?.status === "running" ? live : undefined;
  const source = state?.source,
    auth = current?.auth ?? source;
  const managed =
    auth === "environment" ||
    source === "environment" ||
    source === "empty-environment";
  const secured = auth === "stored" || auth === "environment";
  const { network, host, port } = listener(s.listen);
  const actual = listener(current?.listen || saved.listen);
  const address = actual.url + "/mcp";
  const blocked =
    saved.access === "unconfigured" ||
    dirty ||
    busy ||
    !["running", "stopped", "failed"].includes(status);
  const copy = (kind: "address" | "token") =>
    task(async () => {
      if (kind === "token") await invoke("copy_token");
      else await invoke("copy_address", { address });
      tell(
        kind === "token"
          ? "Token copied. Keep it private."
          : "MCP address copied.",
      );
    });
  const info = !state
    ? "Checking authentication…"
    : source === "unavailable"
      ? "Cannot access the system credential store."
      : source === "empty-environment"
        ? "COMPUTE_SERVER_TOKEN is empty. Remove the override to manage tokens here."
        : managed
          ? "Managed by COMPUTE_SERVER_TOKEN. Use the value set for the server process."
          : source === "stored"
            ? "Stored in system credentials. Shared by compute.rs profiles on this account."
            : network
              ? "Saving will create a token for network access."
              : "Optional on this computer. Anyone with local access to the server can use its tools.";
  return (
    <>
      <section className={css.service}>
        <Row
          title="ChatGPT Desktop"
          hint={
            saved.access === "unconfigured"
              ? "Choose which apps and sites the compute.rs plugin can control."
              : "Install the compute.rs plugin in ChatGPT Desktop. In a local chat, ask @compute.rs to check desktop status. The plugin uses your saved permissions even when the HTTP server is off."
          }
        >
          <button onClick={() => navigate("Permissions")}>Permissions</button>
        </Row>
      </section>
      <section className={css.service}>
        <Row
          title={"Server " + status}
          hint={
            saved.access === "unconfigured"
              ? "Choose an access level in Permissions first."
              : restart
                ? "Restart to apply saved changes."
                : dirty
                  ? "Save or discard your changes before starting."
                  : actual.network
                    ? "Network access enabled"
                    : "Only on this computer"
          }
        >
          {running && (
            <button onClick={() => run("stop")}>
              <Square />
              Stop
            </button>
          )}
          {saved.access === "unconfigured" ? (
            <button onClick={() => navigate("Permissions")}>Permissions</button>
          ) : (
            <button
              disabled={blocked}
              className={css.primary}
              onClick={() => run(running ? "restart" : "start")}
            >
              {running ? (
                <>
                  <RefreshCw />
                  Restart
                </>
              ) : (
                <>
                  <Play />
                  Start
                </>
              )}
            </button>
          )}
        </Row>
        {error && (
          <p role="alert" className={css.error}>
            {error}
          </p>
        )}
        <Row
          title="MCP address"
          hint={running && !current ? "Checking the live address…" : address}
        >
          <button
            disabled={
              status === "checking" ||
              status === "starting" ||
              status === "stopping" ||
              (running && !current)
            }
            onClick={() => copy("address")}
          >
            <Copy />
            Copy
          </button>
        </Row>
        {(secured || source === "stored") && (
          <Row title={secured ? "Token required" : "Saved token"} hint={info}>
            {source === "stored" && !managed && (
              <button onClick={() => copy("token")}>
                <KeyRound />
                Copy token
              </button>
            )}
          </Row>
        )}
      </section>
      {state && (!running || current) && (
        <Guides url={address} authenticated={secured} />
      )}
      <details className={css.disclosure}>
        <summary>Advanced connection settings</summary>
        <Row title="Port" hint="The default is 8787.">
          <input
            type="number"
            aria-label="Port"
            min="1"
            max="65535"
            value={port}
            onChange={(e) => change({ listen: host + ":" + e.target.value })}
          />
        </Row>
        <Row
          title="Allow network access"
          hint={
            network
              ? "Other computers can connect. Use a trusted network and TLS to protect the token and desktop data."
              : "Keep this off for local assistants."
          }
        >
          <Toggle
            label="Allow network access"
            value={network}
            onChange={(on) =>
              change({ listen: (on ? "0.0.0.0" : "127.0.0.1") + ":" + port })
            }
          />
        </Row>
        {network && (
          <p className={css.callout}>
            Listen on {host}. The displayed MCP address is for this computer.
            For other devices use a protected HTTPS endpoint.
          </p>
        )}
        <Row
          title="Server token"
          hint={
            token !== "keep" ? "Save changes to generate a new token." : info
          }
        >
          {token !== "keep" ? (
            <button onClick={() => setToken("keep")}>Cancel</button>
          ) : !managed && source === "none" ? (
            <button onClick={() => setToken("generate")}>Generate token</button>
          ) : (
            !managed &&
            source === "stored" && (
              <button disabled={running} onClick={() => setToken("rotate")}>
                Regenerate…
              </button>
            )
          )}
        </Row>
        {running && source === "stored" && !managed && (
          <p>Stop the server to regenerate the token.</p>
        )}
        <Row title="HTTP API" hint={actual.url + "/v2"}>
          <span className={css.badge}>v2</span>
        </Row>
      </details>
      <details className={css.disclosure}>
        <summary>Troubleshooting</summary>
        <Row
          title="Test connection"
          hint="Check the running listener or test port availability without saving."
        >
          <button
            disabled={!!problem}
            onClick={() =>
              task(async () =>
                tell(await invoke<string>("test_server", { draft: s })),
              )
            }
          >
            Test connection
          </button>
        </Row>
        <Row title="Server log" hint="Review startup and connection errors.">
          <button onClick={() => run("logs")}>Open log</button>
        </Row>
      </details>
    </>
  );
}
