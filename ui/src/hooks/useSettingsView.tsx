import { useState, useRef, useEffect } from "react";
import { listen } from "@tauri-apps/api/event";
import { invoke } from "@tauri-apps/api/core";
import {
  filter,
  broadens,
  type Catalog,
  profilesFor,
  validName,
  type Info,
  type Settings,
  type Section,
} from "../model";
import { act } from "../lib/commands";
import { searchSettings } from "../lib/search";
import { useSettings, type Preference } from "./useSettings";
import { usePermissions } from "./usePermissions";
import { useServer } from "./useServer";
type Modal = {
  title: string;
  hint: string;
  label: string;
  name?: boolean;
  used?: string[];
  danger?: boolean;
  run: (value: string) => void;
};
export function useSettingsView(info: Info) {
  const {
    saved,
    draft: s,
    keys,
    undo,
    dispatch,
    dirty,
    problem,
  } = useSettings(info.settings);
  const setKeys = (keys: Record<string, string>) =>
    dispatch({ type: "keys", keys });
  const { status, running, restart, markRestart } = useServer();
  const [focus, setFocus] = useState<{ label: string }>();
  const [tab, select] = useState<Section>(
      info.settings.access === "unconfigured" ? "Permissions" : "General",
    ),
    [q, search] = useState(""),
    [notice, tell] = useState(""),
    [error, warn] = useState(""),
    [busy, work] = useState(false),
    [modal, ask] = useState<Modal | null>(null),
    [newName, name] = useState(""),
    [selected, pick] = useState(s.active),
    [provider, choose] = useState(s.profiles[s.active].provider),
    [connectionStatus, report] = useState<Record<string, string>>({});
  const { access, setAccess } = usePermissions(tab === "Permissions", warn);
  const [catalog, setCatalog] = useState<Catalog>();
  const [refresh, setRefresh] = useState(0);
  const [inventory, setInventory] = useState<string[]>([]);
  useEffect(() => {
    if (tab !== "Apps" && tab !== "Permissions" && tab !== "Browsers") return;
    let active = true;
    void invoke<Catalog>("catalog", { draft: s, refresh: false })
      .then((c) => {
        if (active) setCatalog(c);
      })
      .catch((e) => {
        if (active) warn(String(e));
      });
    return () => {
      active = false;
    };
  }, [s, tab, refresh]);
  useEffect(() => {
    if (tab === "Permissions" && s.access === "limited")
      void invoke<string[]>("inventory")
        .then(setInventory)
        .catch((e) => warn(String(e)));
  }, [tab, s.access, refresh]);
  function refreshApps() {
    return task(async () => {
      await invoke("catalog", { draft: s, refresh: true });
      setRefresh((v) => v + 1);
      tell("App list refreshed");
    });
  }
  function executable(id?: string) {
    return task(async () => {
      const { path } = await act("select-executable");
      if (!path) return;
      if (id) change({ executables: { ...s.executables, [id]: path } });
      else change({ allowed_apps: [...new Set([...s.allowed_apps, path])] });
    });
  }
  const finder = useRef<HTMLInputElement>(null);
  const profile = s.profiles[selected] ?? s.profiles[s.active],
    connection = s.providers[provider] ?? s.providers[profile.provider];

  function change(patch: Partial<Settings>) {
    dispatch({ type: "change", patch });
    report({});
    tell("");
    warn("");
  }
  function navigate(section: Section, label?: string) {
    setFocus(label ? { label } : undefined);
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
    if (!focus) return;
    const row = Array.from(
      document.querySelectorAll<HTMLElement>("[data-setting]"),
    ).find((el) => el.dataset.setting === focus.label);
    const item = row?.querySelector<HTMLElement>(
      "input:enabled,select:enabled,textarea:enabled,button:enabled",
    );
    item?.focus();
    row?.scrollIntoView({ block: "center" });
  }, [focus]);
  function commit(
    patch?: Partial<Preference>,
    undoing = false,
    confirmed = false,
  ): Promise<void> {
    if (!patch && !confirmed && broadens(saved, s)) {
      ask({
        title: "Allow this access?",
        hint:
          s.access === "full"
            ? "Compute tools and trusted Lua apps can control your desktop and access local files. Connected clients can run enabled apps."
            : "Selected apps and websites will become available to automation. Review the list before saving.",
        label: "Allow and save",
        run: () => void commit(undefined, false, true),
      });
      return Promise.resolve();
    }
    return task(async () => {
      const draft = patch
        ? { ...saved, ...patch }
        : { ...s, origins: s.origins.map((o) => o.trim()).filter(Boolean) };
      const credentials = patch
        ? {}
        : Object.fromEntries(Object.entries(keys).filter(([, v]) => v));
      await invoke("save", { draft, previous: saved, keys: credentials });
      if (patch) dispatch({ type: "applied", patch, undoing });
      else {
        dispatch({ type: "saved", settings: draft });
        if (
          running &&
          (s.listen !== saved.listen ||
            JSON.stringify(s.origins) !== JSON.stringify(saved.origins) ||
            keys["server-token"])
        )
          markRestart(true);
      }
      tell(undoing ? "Preference restored" : "Saved");
    });
  }
  function discard() {
    dispatch({ type: "discard" });
    report({});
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
        onChange={(e) => {
          setKeys({ ...keys, [id]: e.target.value });
          report({});
        }}
      />
    );
  }
  function test(id: string) {
    return task(async () => {
      try {
        const message = await invoke<string>("test_profile", {
          draft: s,
          profile: id,
          key: keys["key-" + s.profiles[id].provider] || null,
        });
        report({ ...connectionStatus, [id]: message });
        tell(message);
      } catch (e) {
        report({ ...connectionStatus, [id]: String(e) });
        throw e;
      }
    });
  }
  function run(action: string) {
    return task(async () => {
      const result = await act(action);
      if (["start", "stop", "restart"].includes(action)) {
        markRestart(false);
        tell(action === "stop" ? "Server stopped" : "Server is ready");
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
          ? "Choose the package ID, then select its app.toml or a trusted Lua file. In Full Access these run with your user permissions."
          : "Use letters, numbers, underscores and hyphens.",
      label: kind === "app" ? "Choose file…" : "Add " + kind,
      used: Object.keys(
        kind === "app"
          ? { ...s.apps, ...catalog?.apps }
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
    results = q.trim()
      ? searchSettings(q)
      : filter("").map((section) => ({ section, label: "" })),
    invalidName =
      modal?.name && (!validName(newName) || modal.used?.includes(newName));

  return {
    info,
    catalog,
    inventory,
    refreshApps,
    executable,
    s,
    saved,
    keys,
    dirty,
    problem,
    undo,
    connectionStatus,
    status,
    tab,
    q,
    notice,
    error,
    busy,
    modal,
    newName,
    name,
    selected,
    pick,
    provider,
    choose,
    running,
    access,
    restart,
    finder,
    profile,
    connection,
    change,
    navigate,
    task,
    search,
    commit,
    discard,
    model,
    updateProvider,
    secret,
    test,
    run,
    checkUpdates,
    add,
    remove,
    linked,
    results,
    invalidName,
    ask,
    tell,
  };
}
export type View = ReturnType<typeof useSettingsView>;
