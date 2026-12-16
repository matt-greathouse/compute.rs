import { useEffect, useState, useRef, type ReactNode } from "react";
import { createRoot } from "react-dom/client";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import * as Switch from "@radix-ui/react-switch";
import * as Dialog from "@radix-ui/react-dialog";
import {
  Settings2,
  Boxes,
  Plug,
  Globe,
  Network,
  Video,
  ShieldCheck,
  SlidersHorizontal,
  Search,
  Sun,
  Moon,
  Monitor,
  ArrowUpRight,
  Check,
  Plus,
  Trash2,
  FolderOpen,
  LoaderCircle,
  AlertCircle,
  RefreshCw,
  ChevronRight,
  Play,
  Square,
  X,
} from "lucide-react";
import {
  filter,
  profilesFor,
  validate,
  validName,
  type Info,
  type Settings,
  type Section,
} from "./model";
import mark from "../mark.svg";
import css from "./settings.module.css";
const icons = {
  General: Settings2,
  Models: Boxes,
  Providers: Plug,
  Browser: Globe,
  "Server & Apps": Network,
  Recording: Video,
  Permissions: ShieldCheck,
  Advanced: SlidersHorizontal,
};
const subtitles: Record<Section, string> = {
  General: "Make Compute feel at home on your desktop.",
  Models: "Choose a model and set defaults for each workflow.",
  Providers: "Manage the services your models connect to.",
  Browser: "Choose a separate browser profile for automations.",
  "Server & Apps": "Decide which apps clients can use and how they connect.",
  Recording: "Control when Compute saves video of your desktop.",
  Permissions: "Review what Compute can see and control.",
  Advanced: "Inspect configuration and troubleshoot local services.",
};
function Row({
  title,
  hint,
  children,
}: {
  title: string;
  hint?: ReactNode;
  children: ReactNode;
}) {
  return (
    <div className={css.row}>
      <div>
        <strong>{title}</strong>
        {hint && <p>{hint}</p>}
      </div>
      <div className={css.control}>{children}</div>
    </div>
  );
}
function Panel({ label, children }: { label: string; children: ReactNode }) {
  return (
    <section>
      <h2>{label}</h2>
      <div className={css.panel}>{children}</div>
    </section>
  );
}
function Toggle({
  label,
  value,
  onChange,
}: {
  label: string;
  value: boolean;
  onChange: (v: boolean) => void;
}) {
  return (
    <Switch.Root
      aria-label={label}
      className={css.toggle}
      checked={value}
      onCheckedChange={onChange}
    >
      <Switch.Thumb />
    </Switch.Root>
  );
}
function Select({
  label,
  value,
  options,
  onChange,
}: {
  label: string;
  value: string;
  options: string[];
  onChange: (v: string) => void;
}) {
  return (
    <select
      aria-label={label}
      value={value}
      onChange={(e) => onChange(e.target.value)}
    >
      {options.map((k) => (
        <option key={k}>{k}</option>
      ))}
    </select>
  );
}
type Modal = {
  title: string;
  hint: string;
  label: string;
  name?: boolean;
  used?: string[];
  danger?: boolean;
  run: (value: string) => void;
};
const act = (name: string) =>
  invoke<{
    path?: string;
    message?: string;
    running: boolean;
    accessibility: boolean;
    screenCapture: boolean | null;
    portalRequired?: boolean;
  }>("action", { name });
function SettingsApp({ info }: { info: Info }) {
  const [saved, setSaved] = useState(info.settings),
    [s, set] = useState(saved),
    [tab, select] = useState<Section>("General"),
    [q, search] = useState(""),
    [keys, setKeys] = useState<Record<string, string>>({}),
    [notice, tell] = useState(""),
    [error, warn] = useState(""),
    [busy, work] = useState(false),
    [modal, ask] = useState<Modal | null>(null),
    [newName, name] = useState(""),
    [selected, pick] = useState(s.active),
    [provider, choose] = useState(s.profiles[s.active].provider),
    [running, start] = useState(false),
    [access, setAccess] = useState<Awaited<ReturnType<typeof act>>>(),
    [restart, markRestart] = useState(false);
  const finder = useRef<HTMLInputElement>(null);
  const profile = s.profiles[selected] ?? s.profiles[s.active],
    connection = s.providers[provider] ?? s.providers[profile.provider];
  const dirty =
    JSON.stringify(s) !== JSON.stringify(saved) ||
    Object.values(keys).some(Boolean);
  const problem = validate(s);
  function change(patch: Partial<Settings>) {
    set({ ...s, ...patch });
    tell("");
    warn("");
  }
  function navigate(section: Section) {
    select(section);
    search("");
    warn("");
    tell("");
  }
  async function task(fn: () => Promise<void>) {
    if (busy) return;
    work(true);
    warn("");
    tell("");
    try {
      await fn();
    } catch (e) {
      warn(String(e));
    } finally {
      work(false);
    }
  }
  useEffect(() => {
    document.documentElement.dataset.theme = s.theme;
  }, [s.theme]);
  useEffect(() => {
    const nav = listen<Section>("navigate", (e) => navigate(e.payload)),
      msg = listen<string>("notice", (e) => warn(e.payload));
    const key = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        finder.current?.focus();
      }
    };
    window.addEventListener("keydown", key);
    return () => {
      void nav.then((f) => f());
      void msg.then((f) => f());
      window.removeEventListener("keydown", key);
    };
  }, []);
  useEffect(() => {
    if (tab === "Permissions")
      void act("permissions")
        .then(setAccess)
        .catch((e) => warn(String(e)));
    if (tab !== "Server & Apps") return;
    const poll = () =>
      void act("status")
        .then((r) => start(r.running))
        .catch((e) => warn(String(e)));
    poll();
    const id = setInterval(poll, 2000);
    return () => clearInterval(id);
  }, [tab]);
  function commit(patch?: Partial<Settings>) {
    return task(async () => {
      const draft = patch
        ? { ...saved, ...patch }
        : { ...s, origins: s.origins.map((o) => o.trim()).filter(Boolean) };
      const credentials = patch
        ? {}
        : Object.fromEntries(Object.entries(keys).filter(([, v]) => v));
      await invoke("save", { draft, previous: saved, keys: credentials });
      setSaved(draft);
      if (patch) set({ ...s, ...patch });
      else {
        set(draft);
        setKeys({});
        if (
          running &&
          (s.listen !== saved.listen ||
            JSON.stringify(s.apps) !== JSON.stringify(saved.apps) ||
            JSON.stringify(s.origins) !== JSON.stringify(saved.origins) ||
            keys["server-token"])
        )
          markRestart(true);
      }
      tell("Saved");
    });
  }
  function discard() {
    set(saved);
    setKeys({});
    pick(saved.active);
    choose(saved.profiles[saved.active].provider);
    tell("Changes discarded");
    warn("");
  }
  function model(update: Partial<typeof profile>) {
    change({
      profiles: { ...s.profiles, [selected]: { ...profile, ...update } },
    });
  }
  function updateProvider(update: Partial<typeof connection>) {
    change({
      providers: { ...s.providers, [provider]: { ...connection, ...update } },
    });
  }
  function secret(id: string) {
    return (
      <input
        type="password"
        aria-label={id === "server-token" ? "Server token" : "API key"}
        autoComplete="new-password"
        placeholder="Enter a new secret"
        value={keys[id] ?? ""}
        onChange={(e) => setKeys({ ...keys, [id]: e.target.value })}
      />
    );
  }
  function test(id: string) {
    return task(async () =>
      tell(
        await invoke<string>("test_profile", {
          draft: s,
          profile: id,
          key: keys["key-" + s.profiles[id].provider] || null,
        }),
      ),
    );
  }
  function run(action: string) {
    return task(async () => {
      const result = await act(action);
      if (["start", "stop", "restart"].includes(action)) {
        start(result.running);
        markRestart(false);
        tell(action === "stop" ? "Server stopped" : "Server process started");
      } else if (action === "request" || action === "permissions") {
        setAccess(result);
        tell("Access checked");
      } else if (result.message) tell(result.message);
    });
  }
  function checkUpdates() {
    return task(async () => {
      const version = await invoke<string>("update", { install: false });
      if (!version) tell("Compute is up to date");
      else
        ask({
          title: "Install version " + version + "?",
          hint: "Compute will restart after the signed update is installed.",
          label: "Install and restart",
          run: () =>
            void task(async () => {
              await invoke("update", { install: true });
            }),
        });
    });
  }
  function add(kind: "profile" | "provider" | "app") {
    name("");
    ask({
      name: true,
      title: "Add " + kind,
      hint:
        kind === "app"
          ? "Choose a stable name, then select a trusted Lua file. Apps run with your user permissions."
          : "Use letters, numbers, underscores and hyphens.",
      label: kind === "app" ? "Choose file…" : "Add " + kind,
      used: Object.keys(
        kind === "app"
          ? s.apps
          : kind === "provider"
            ? s.providers
            : s.profiles,
      ),
      run: (n) => {
        if (kind === "profile") {
          change({
            profiles: { ...s.profiles, [n]: { ...profile, provider } },
          });
          pick(n);
        }
        if (kind === "provider") {
          change({
            providers: {
              ...s.providers,
              [n]: { endpoint: "", authenticated: true },
            },
          });
          choose(n);
        }
        if (kind === "app")
          void task(async () => {
            const r = await act("select");
            if (r.path) change({ apps: { ...s.apps, [n]: r.path } });
          });
      },
    });
  }
  function remove(kind: "profiles" | "providers" | "apps", id: string) {
    ask({
      title: "Remove " + id + "?",
      hint: "You can discard this change before saving. Local files will remain on disk.",
      label: "Remove",
      danger: true,
      run: () => {
        const list = { ...s[kind] };
        delete list[id];
        change({ [kind]: list });
        if (kind === "profiles") pick(s.active);
        if (kind === "providers") {
          choose(s.profiles[s.active].provider);
          const next = { ...keys };
          delete next["key-" + id];
          setKeys(next);
        }
      },
    });
  }
  const linked = profilesFor(s, provider),
    results = filter(q),
    invalidName =
      modal?.name && (!validName(newName) || modal.used?.includes(newName));
  const themeIcons = { system: Monitor, light: Sun, dark: Moon };
  return (
    <div className={css.shell}>
      <aside>
        <div className={css.brand}>
          <img src={mark} alt="" />
          Compute
        </div>
        <div className={css.find}>
          <Search size={15} />
          <input
            ref={finder}
            aria-label="Search settings"
            placeholder="Search settings"
            value={q}
            onChange={(e) => search(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter" && results[0]) navigate(results[0]);
              if (e.key === "Escape") search("");
            }}
          />
          {q ? (
            <button aria-label="Clear search" onClick={() => search("")}>
              <X />
            </button>
          ) : (
            <kbd>{info.platform === "macos" ? "⌘" : "Ctrl "}K</kbd>
          )}
        </div>
        <nav>
          {results.map((title) => {
            const Icon = icons[title];
            return (
              <button
                key={title}
                aria-current={title === tab ? "page" : undefined}
                onClick={() => navigate(title)}
              >
                <Icon />
                {title}
              </button>
            );
          })}
          {!results.length && <p>No matching settings</p>}
        </nav>
        <div className={css.identity}>
          <span>{s.active.charAt(0).toUpperCase()}</span>
          <div>
            <small>Active profile</small>
            <strong>{saved.active}</strong>
          </div>
          <button
            aria-label="View active profile"
            onClick={() => {
              pick(saved.active in s.profiles ? saved.active : s.active);
              navigate("Models");
            }}
          >
            <ChevronRight />
          </button>
        </div>
      </aside>
      <main>
        <article key={tab}>
          <header>
            <h1>{tab}</h1>
            <p>{subtitles[tab]}</p>
          </header>
          <fieldset disabled={busy}>
            {tab === "General" && (
              <>
                <section>
                  <h2>Appearance</h2>
                  <div className={css.themes}>
                    {(["system", "light", "dark"] as const).map((mode) => {
                      const Icon = themeIcons[mode];
                      return (
                        <button
                          key={mode}
                          aria-pressed={s.theme === mode}
                          onClick={() => void commit({ theme: mode })}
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
                  <Row
                    title="Launch at login"
                    hint="Start quietly in the system tray."
                  >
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
            )}
            {tab === "Models" && (
              <>
                <Panel label="Model profile">
                  <Row
                    title="Editing"
                    hint={
                      s.active === selected
                        ? "Active profile"
                        : "Separate settings for a workflow"
                    }
                  >
                    <Select
                      label="Model profile"
                      options={Object.keys(s.profiles)}
                      value={selected}
                      onChange={pick}
                    />
                    <button onClick={() => add("profile")}>
                      <Plus />
                      New
                    </button>
                  </Row>
                  <Row title="Provider">
                    <Select
                      label="Model provider"
                      value={profile.provider}
                      options={Object.keys(s.providers)}
                      onChange={(provider) => model({ provider })}
                    />
                    <button
                      aria-label="Configure provider"
                      onClick={() => {
                        choose(profile.provider);
                        navigate("Providers");
                      }}
                    >
                      <ArrowUpRight />
                    </button>
                  </Row>
                  <Row title="Model ID">
                    <input
                      aria-label="Model ID"
                      value={profile.model}
                      onChange={(e) => model({ model: e.target.value })}
                    />
                  </Row>
                  <Row
                    title="Connection"
                    hint="Sends a short test message to the selected provider."
                  >
                    <button onClick={() => test(selected)} disabled={!!problem}>
                      Test profile
                    </button>
                  </Row>
                </Panel>
                <Panel label="Generation">
                  <Row
                    title="Temperature"
                    hint="Lower values favor consistency."
                  >
                    <input
                      aria-label="Temperature"
                      type="range"
                      min="0"
                      max="2"
                      step=".05"
                      value={profile.temperature}
                      onChange={(e) => model({ temperature: +e.target.value })}
                    />
                    <output>{profile.temperature.toFixed(2)}</output>
                  </Row>
                  <Row title="Timeout" hint="Seconds to wait for a response">
                    <input
                      aria-label="Timeout"
                      type="number"
                      min="1"
                      max="3600"
                      value={profile.timeout}
                      onChange={(e) => model({ timeout: +e.target.value })}
                    />
                  </Row>
                  <Row
                    title="Maximum output tokens"
                    hint="Leave blank for the provider default."
                  >
                    <input
                      aria-label="Maximum output tokens"
                      type="number"
                      min="1"
                      value={String(profile.parameters.max_tokens ?? "")}
                      onChange={(e) => {
                        const parameters = { ...profile.parameters };
                        if (e.target.value)
                          parameters.max_tokens = Number(e.target.value);
                        else delete parameters.max_tokens;
                        model({ parameters });
                      }}
                    />
                  </Row>
                </Panel>
                {selected !== s.active && (
                  <div className={css.actions}>
                    <button onClick={() => remove("profiles", selected)}>
                      <Trash2 />
                      Remove
                    </button>
                    <button onClick={() => change({ active: selected })}>
                      Set as active
                    </button>
                  </div>
                )}
              </>
            )}
            {tab === "Providers" && (
              <>
                <Panel label="Connection">
                  <Row title="Provider">
                    <Select
                      label="Provider"
                      value={provider}
                      options={Object.keys(s.providers)}
                      onChange={choose}
                    />
                    <button onClick={() => add("provider")}>
                      <Plus />
                      New
                    </button>
                  </Row>
                  <Row title="API base URL" hint="OpenAI-compatible endpoint">
                    <input
                      aria-label="API base URL"
                      placeholder="https://…/v1"
                      value={connection.endpoint}
                      onChange={(e) =>
                        updateProvider({ endpoint: e.target.value })
                      }
                    />
                  </Row>
                  <Row title="Use an API key">
                    <Toggle
                      label="Use an API key"
                      value={connection.authenticated}
                      onChange={(authenticated) =>
                        updateProvider({ authenticated })
                      }
                    />
                  </Row>
                  {connection.authenticated && (
                    <Row
                      title="API key"
                      hint="Saved in the system credential store. Leave blank to keep the current key."
                    >
                      {secret("key-" + provider)}
                    </Row>
                  )}
                </Panel>
                <Panel label="Linked profiles">
                  {linked.map((k) => (
                    <Row key={k} title={k} hint={s.profiles[k].model}>
                      <button disabled={!!problem} onClick={() => test(k)}>
                        Test profile
                      </button>
                    </Row>
                  ))}
                  {!linked.length && (
                    <Row
                      title="No profiles yet"
                      hint="Add a profile to test this provider."
                    >
                      <button
                        onClick={() => {
                          navigate("Models");
                          add("profile");
                        }}
                      >
                        Add profile
                      </button>
                    </Row>
                  )}
                </Panel>
                <button
                  disabled={!!linked.length}
                  title={linked.length ? "Reassign linked profiles first" : ""}
                  onClick={() => remove("providers", provider)}
                >
                  <Trash2 />
                  Remove provider
                </button>
              </>
            )}
            {tab === "Browser" && (
              <Panel label="Managed browser">
                <Row title="Browser">
                  <Select
                    label="Browser"
                    value={s.browser}
                    options={["chrome", "chromium", "brave", "edge", "firefox"]}
                    onChange={(browser) => change({ browser })}
                  />
                </Row>
                <Row
                  title="Profile"
                  hint="Stored separately from your personal browsing data."
                >
                  <input
                    aria-label="Browser profile"
                    value={s.browser_profile}
                    onChange={(e) =>
                      change({ browser_profile: e.target.value })
                    }
                  />
                </Row>
                <Row
                  title="Proxy server"
                  hint={
                    s.browser === "firefox"
                      ? "Managed inspection and proxy options require Chromium."
                      : "Optional HTTP, HTTPS or SOCKS5 URL"
                  }
                >
                  <input
                    disabled={s.browser === "firefox"}
                    aria-label="Proxy server"
                    value={s.proxy}
                    onChange={(e) => change({ proxy: e.target.value })}
                  />
                </Row>
              </Panel>
            )}
            {tab === "Server & Apps" && (
              <>
                <Panel label="Local server">
                  <Row
                    title={
                      running ? "Server process running" : "Server stopped"
                    }
                    hint={
                      restart
                        ? "Restart to apply saved changes."
                        : "HTTP /v1 · MCP /mcp"
                    }
                  >
                    {running && (
                      <button onClick={() => run("stop")}>
                        <Square />
                        Stop
                      </button>
                    )}
                    <button
                      disabled={dirty}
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
                      onChange={(e) =>
                        change({ origins: e.target.value.split("\n") })
                      }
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
                            origins: s.origins
                              .map((o) => o.trim())
                              .filter(Boolean),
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
            )}
            {tab === "Recording" && (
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
                    onChange={(e) =>
                      change({ retention_days: +e.target.value })
                    }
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
            )}
            {tab === "Permissions" && (
              <>
                <Panel label="Desktop access">
                  {(["accessibility", "screenCapture"] as const).map((k) => (
                    <Row
                      key={k}
                      title={
                        k === "accessibility"
                          ? "Accessibility"
                          : "Screen capture"
                      }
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
                  <button onClick={() => run("test-capture")}>
                    Test capture
                  </button>
                  {info.platform === "macos" && (
                    <button onClick={() => run("request")}>
                      Request access
                    </button>
                  )}
                </div>
              </>
            )}
            {tab === "Advanced" && (
              <Panel label="Local files">
                <Row title="Configuration" hint={info.path}>
                  <button onClick={() => run("config")}>
                    <FolderOpen />
                    Show folder
                  </button>
                </Row>
                <Row
                  title="Server log"
                  hint="Review startup and connection errors."
                >
                  <button onClick={() => run("logs")}>Open log</button>
                </Row>
                <Row
                  title="Reload settings"
                  hint="Read changes made outside Compute."
                >
                  <button
                    disabled={dirty}
                    onClick={() => window.location.reload()}
                  >
                    Reload
                  </button>
                </Row>
              </Panel>
            )}
          </fieldset>
        </article>
        {(busy || dirty || notice || error) && (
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
                  {notice}
                </>
              )}
            </div>
            {dirty && (
              <>
                <button disabled={busy} onClick={discard}>
                  Discard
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
        )}
      </main>
      <Dialog.Root
        open={!!modal}
        onOpenChange={(o) => {
          if (!o) ask(null);
        }}
      >
        <Dialog.Portal>
          <Dialog.Overlay className={css.overlay} />
          <Dialog.Content className={css.modal}>
            <Dialog.Title>{modal?.title}</Dialog.Title>
            <Dialog.Description>{modal?.hint}</Dialog.Description>
            <form
              onSubmit={(e) => {
                e.preventDefault();
                if (!invalidName) {
                  ask(null);
                  modal?.run(newName);
                }
              }}
            >
              {modal?.name && (
                <>
                  <input
                    aria-label="Name"
                    placeholder="Name"
                    value={newName}
                    onChange={(e) => name(e.target.value)}
                  />
                  {invalidName && newName && (
                    <p className={css.error}>Choose a valid, unique name.</p>
                  )}
                </>
              )}
              <div className={css.actions}>
                <Dialog.Close asChild>
                  <button type="button">Cancel</button>
                </Dialog.Close>
                <button
                  className={modal?.danger ? css.danger : css.primary}
                  disabled={!!invalidName}
                >
                  {modal?.label}
                </button>
              </div>
            </form>
          </Dialog.Content>
        </Dialog.Portal>
      </Dialog.Root>
    </div>
  );
}
function Root() {
  const [info, set] = useState<Info>(),
    [error, warn] = useState("");
  useEffect(() => {
    void invoke<Info>("settings")
      .then(set)
      .catch((e) => warn(String(e)));
  }, []);
  if (error)
    return (
      <article>
        <h1>Unable to load settings</h1>
        <p>{error}</p>
        <button onClick={() => window.location.reload()}>Try again</button>
        <button onClick={() => act("config")}>Show folder</button>
      </article>
    );
  return info ? (
    <SettingsApp info={info} />
  ) : (
    <div className={css.loading}>Opening Compute…</div>
  );
}
createRoot(document.getElementById("root")!).render(<Root />);
