import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Check, Copy, Download, RefreshCw } from "lucide-react";
import { Panel, Row } from "./Controls";
import css from "../settings.module.css";
import styles from "./BrowserConnection.module.css";

const browsers: Record<string, [string, string]> = {
  chrome: ["Chrome", "chrome://extensions"],
  chromium: ["Chromium", "chrome://extensions"],
  edge: ["Edge", "edge://extensions"],
  brave: ["Brave", "brave://extensions"],
  zen: ["Zen", "about:debugging#/runtime/this-firefox"],
  firefox: ["Firefox", "about:debugging#/runtime/this-firefox"],
};
type Status = {
  selected: string;
  profiles: { profile: string; connected: boolean; isolated: boolean }[];
  install_path?: string;
  open_failed?: boolean;
};
type Guide = {
  path: string;
  separate: boolean;
  expires: number;
  before: string[];
  openFailed: boolean;
};
export function InstallSteps({
  browser,
  path,
  openFailed = false,
}: {
  browser: string;
  path: string;
  openFailed?: boolean;
}) {
  const [title, page] = browsers[browser];
  const firefox = page.startsWith("about:");
  const [copied, setCopied] = useState(false);
  const [failed, setFailed] = useState(false);
  return (
    <div className={styles.steps}>
      <strong>Finish in {title}</strong>
      <ol>
        <li>
          {openFailed ? "Open " + title + " and go to " : "Go to "}
          <code>{page}</code>.
          {firefox ? (
            <>
              {" "}
              Choose <b>Load Temporary Add-on</b>.
            </>
          ) : (
            <>
              {" "}
              Turn on <b>Developer mode</b> and choose <b>Load unpacked</b>.
            </>
          )}
        </li>
        <li>
          Choose{" "}
          {firefox ? (
            <>
              <b>manifest.json</b> in the folder that opened
            </>
          ) : (
            "the folder that opened"
          )}
          .
          <div className={styles.path}>
            <code>{path}</code>
            <button
              onClick={async () => {
                try {
                  await navigator.clipboard.writeText(path);
                  setCopied(true);
                  setFailed(false);
                } catch {
                  setFailed(true);
                }
              }}
            >
              {copied ? <Check /> : <Copy />}
              {copied ? "Copied" : "Copy path"}
            </button>
          </div>
          {failed && (
            <span role="status">
              Select the path above and copy it manually.
            </span>
          )}
        </li>
        <li>
          Open the <b>compute.rs</b> extension and choose <b>Connect</b>.
        </li>
      </ol>
      {firefox && (
        <p>Temporary add-ons need to be loaded again after {title} restarts.</p>
      )}
    </div>
  );
}
export function BrowserConnection({
  browser,
  enabled = true,
}: {
  browser: string;
  enabled?: boolean;
}) {
  const [title] = browsers[browser];
  const [status, setStatus] = useState<Status>(),
    [error, setError] = useState(""),
    [busy, setBusy] = useState(false);
  const [guide, setGuide] = useState<Guide>(),
    [expired, setExpired] = useState(false);
  const [revoke, setRevoke] = useState("");
  const sequence = useRef(0);
  const running = useRef(false);
  const run = useCallback(
    async (action: string, profile?: string) => {
      if (running.current) return;
      const updating = action !== "status";
      const request = ++sequence.current;
      if (updating) {
        running.current = true;
        setBusy(true);
        setRevoke("");
      }
      try {
        const next = await invoke<Status>("browser_manager", {
          browser,
          action,
          profile: profile ?? null,
        });
        if (request !== sequence.current) return;
        setStatus(next);
        setError("");
        if (action === "install" && next.install_path) {
          setExpired(false);
          setGuide({
            path: next.install_path,
            separate: profile === "isolated",
            expires: Date.now() + 900000,
            before: next.profiles
              .filter((p) => p.connected)
              .map((p) => p.profile),
            openFailed: !!next.open_failed,
          });
        } else {
          setGuide((g) =>
            g &&
            next.profiles.some(
              (p) =>
                p.connected &&
                p.isolated === g.separate &&
                !g.before.includes(p.profile),
            )
              ? undefined
              : g,
          );
        }
      } catch (e) {
        if (request === sequence.current) setError(String(e));
      } finally {
        if (updating) {
          running.current = false;
          setBusy(false);
        }
      }
    },
    [browser],
  );
  useEffect(() => {
    const refresh = () => void run("status");
    refresh();
    window.addEventListener("focus", refresh);
    return () => {
      sequence.current++;
      window.removeEventListener("focus", refresh);
    };
  }, [run]);
  useEffect(() => {
    if (!guide || expired) return;
    const interval = setInterval(() => {
      if (Date.now() >= guide.expires) setExpired(true);
      else if (!document.hidden) void run("status");
    }, 2500);
    return () => clearInterval(interval);
  }, [guide, expired, run]);
  const profiles = status?.profiles ?? [];
  const separate = profiles.find((p) => p.isolated);
  const regular = profiles.filter((p) => !p.isolated);
  const selected = profiles.find((p) => p.profile === status?.selected);
  const install = (separate: boolean) =>
    void run("install", separate ? "isolated" : "personal");
  return (
    <Panel label="Browser extension">
      {!guide && !selected?.connected && (
        <Row
          title={selected ? "Reconnect " + title : "Connect " + title}
          hint={
            selected
              ? "Open the browser and resume compute.rs from its extension. If it was removed, install it again."
              : "Allow compute.rs to read pages and use tabs in your usual browser. Your access settings still apply."
          }
        >
          <button
            className={css.primary}
            disabled={busy || !enabled}
            onClick={() => install(!!selected?.isolated)}
          >
            <Download />
            {busy ? "Preparing…" : "Install in " + title}
          </button>
        </Row>
      )}
      {guide && (
        <>
          <InstallSteps
            browser={browser}
            path={guide.path}
            openFailed={guide.openFailed}
          />
          <Row
            title={expired ? "Setup expired" : "Waiting for " + title}
            hint={
              expired
                ? "Start again to connect this browser."
                : guide.separate
                  ? "Use the separate browser window."
                  : "Connect within 15 minutes."
            }
          >
            <button
              disabled={busy}
              onClick={() => {
                setGuide(undefined);
                setExpired(false);
              }}
            >
              Close
            </button>
            {expired && (
              <button
                className={css.primary}
                disabled={busy}
                onClick={() => install(guide.separate)}
              >
                Start again
              </button>
            )}
          </Row>
        </>
      )}
      {profiles.map((p) => (
        <Row
          key={p.profile}
          title={
            p.isolated
              ? "Separate " + title
              : regular.length === 1
                ? "Your " + title
                : p.profile
          }
          hint={[
            p.connected ? "Connected" : "Offline",
            status?.selected === p.profile ? "In use" : "",
          ]
            .filter(Boolean)
            .join(" · ")}
        >
          {p.isolated && !p.connected && (
            <button
              disabled={busy}
              onClick={() => void run("launch", "isolated")}
            >
              Open
            </button>
          )}
          {status?.selected !== p.profile && (
            <button
              disabled={busy}
              onClick={() => void run("select", p.profile)}
            >
              Use this
            </button>
          )}
          {revoke === p.profile ? (
            <>
              <button
                className={css.danger}
                disabled={busy}
                onClick={() => void run("unpair", p.profile)}
              >
                Confirm disconnect
              </button>
              <button onClick={() => setRevoke("")}>Cancel</button>
            </>
          ) : (
            <button disabled={busy} onClick={() => setRevoke(p.profile)}>
              Disconnect
            </button>
          )}
        </Row>
      ))}
      {!guide && (
        <details className={styles.more}>
          <summary>More options</summary>
          {!separate && (
            <Row
              title={"Separate " + title}
              hint="Open a fresh browser profile with its own cookies and sign-ins for testing."
            >
              <button disabled={busy || !enabled} onClick={() => install(true)}>
                Install separately
              </button>
            </Row>
          )}
          {(selected || profiles.length > 0) && (
            <Row
              title="Another browser profile"
              hint={
                "Install in a different " +
                title +
                " profile or reload the extension."
              }
            >
              <button
                disabled={busy || !enabled}
                onClick={() => install(false)}
              >
                Install in {title}
              </button>
            </Row>
          )}
          <Row title="Connection status">
            <button disabled={busy} onClick={() => void run("status")}>
              <RefreshCw />
              Refresh
            </button>
          </Row>
        </details>
      )}
      {error && (
        <p role="alert" className={css.callout}>
          {error}
        </p>
      )}
    </Panel>
  );
}
