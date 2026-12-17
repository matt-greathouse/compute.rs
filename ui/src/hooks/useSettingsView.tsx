import { useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { invoke } from "@tauri-apps/api/core";
import {
  broadens,
  listener,
  type Catalog,
  validName,
  type Info,
  type Settings,
  type Section,
  type TokenAction,
} from "../model";
import { act } from "../lib/commands";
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
    token,
    undo,
    dispatch,
    dirty,
    problem,
  } = useSettings(info.settings);
  const [tab, select] = useState<Section>(
    saved.access === "unconfigured" ? "Permissions" : "General",
  );
  const [notice, tell] = useState(""),
    [error, warn] = useState(""),
    [busy, work] = useState(false);
  const [modal, ask] = useState<Modal | null>(null),
    [newName, name] = useState("");
  const lastScan = useRef("");
  const [catalog, setCatalog] = useState<Catalog>();
  const [external, setExternal] = useState<Settings>();
  const [refresh, update] = useState(0);
  const { access, setAccess } = usePermissions(
    tab === "Permissions",
    warn,
    refresh,
  );
  const server = useServer();
  const { markRestart, running } = server;
  useEffect(() => {
    document.documentElement.dataset.theme = s.theme;
  }, [s.theme]);
  useEffect(() => {
    const refreshView = () => update((v) => v + 1);
    const events = [
      listen<Section>("navigate", (e) => navigate(e.payload)),
      listen<string>("notice", (e) => warn(e.payload)),
      listen("settings-changed", refreshView),
    ];
    window.addEventListener("focus", refreshView);
    return () => {
      events.forEach((event) => void event.then((f) => f()));
      window.removeEventListener("focus", refreshView);
    };
  }, []);
  useEffect(() => {
    if (busy) return;
    let active = true;
    void invoke<Info>("settings")
      .then(({ settings }) => {
        if (!active) return;
        if (JSON.stringify(settings) === JSON.stringify(saved)) {
          setExternal(undefined);
          return;
        }
        if (
          running &&
          (settings.listen !== saved.listen ||
            JSON.stringify(settings.origins) !== JSON.stringify(saved.origins))
        )
          markRestart(true);
        if (dirty || modal) {
          setExternal(settings);
          return;
        }
        setExternal(undefined);
        dispatch({ type: "saved", settings });
        tell("Settings updated from disk");
        warn("");
      })
      .catch((e) => {
        if (active) warn(String(e));
      });
    return () => {
      active = false;
    };
  }, [refresh, busy, dirty, modal, saved, running, markRestart, dispatch]);
  useEffect(() => {
    if (tab !== "Apps" && tab !== "Permissions") {
      lastScan.current = "";
      return;
    }
    let active = true;
    const scan = tab + refresh;
    const rescan = tab === "Apps" && lastScan.current !== scan;
    lastScan.current = scan;
    void invoke<Catalog>("catalog", { draft: s, refresh: rescan })
      .then((result) => {
        if (active) setCatalog(result);
      })
      .catch((e) => {
        if (active) warn(String(e));
      });
    return () => {
      active = false;
    };
  }, [s, tab, refresh]);

  function change(patch: Partial<Settings>) {
    dispatch({ type: "change", patch });
    tell("");
    warn("");
  }
  function navigate(section: Section) {
    select(section);
    dispatch({ type: "dismiss" });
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
  function executable(id?: string) {
    return task(async () => {
      const { path } = await act("select-executable");
      if (!path) return;
      if (id) change({ executables: { ...s.executables, [id]: path } });
      else change({ allowed_apps: [...new Set([...s.allowed_apps, path])] });
    });
  }
  function commit(
    patch?: Partial<Preference>,
    undoing = false,
    confirmed = false,
  ): Promise<void> {
    if (external) {
      warn("Review changes made outside compute.rs first.");
      return Promise.resolve();
    }
    const network =
      listener(s.listen).network && !listener(saved.listen).network;
    const accessChange = broadens(saved, s);
    const recording =
      s.access === "full" &&
      s.recording &&
      (saved.access !== "full" || !saved.recording);
    if (
      !patch &&
      !confirmed &&
      (accessChange || network || recording || token === "rotate")
    ) {
      const hint = [
        recording
          ? "Recording will save everything visible during commands, including other apps."
          : "",
        accessChange
          ? s.access === "full"
            ? "Connected clients and trusted Lua apps can control your desktop and access local files."
            : "Newly allowed apps, websites or tools will be available to automation. Only enable apps you trust."
          : "",
        network
          ? "Other computers will be able to connect. Protect traffic with TLS. Saving creates a token if needed."
          : "",
        token === "rotate"
          ? "This replaces the saved token shared by your compute.rs profiles. Restart other servers and update each client."
          : "",
      ]
        .filter(Boolean)
        .join(" ");
      ask({
        title: network
          ? "Enable network access?"
          : token === "rotate"
            ? "Regenerate token?"
            : recording && !accessChange
              ? "Enable screen recording?"
              : "Allow this access?",
        hint,
        label: "Confirm and save",
        run: () => void commit(undefined, false, true),
      });
      return Promise.resolve();
    }
    return task(async () => {
      const draft = patch ? { ...saved, ...patch } : s;
      await invoke("save", {
        draft,
        previous: saved,
        tokenAction: patch ? "keep" : token,
      });
      if (patch) dispatch({ type: "applied", patch, undoing });
      else {
        dispatch({ type: "saved", settings: draft });
        if (running && (s.listen !== saved.listen || token !== "keep"))
          markRestart(true);
      }
      tell(
        undoing
          ? "Preference restored"
          : !patch && token !== "keep"
            ? "Token saved. Copy it from Connections."
            : "Saved",
      );
    });
  }
  function discard() {
    if (external) {
      ask({
        title: "Load changes from disk?",
        hint: "This will discard your unsaved edits.",
        label: "Discard and reload",
        danger: true,
        run: () => {
          dispatch({ type: "saved", settings: external });
          setExternal(undefined);
          warn("");
          tell("Settings reloaded");
        },
      });
      return;
    }
    dispatch({ type: "discard" });
    tell("Changes discarded");
    warn("");
  }
  function run(action: string) {
    return task(async () => {
      const r = await act(action);
      if (["start", "stop", "restart"].includes(action)) {
        markRestart(false);
        tell(action === "stop" ? "Server stopped" : "Server is ready");
      } else if (action === "request" || action === "permissions") {
        setAccess(r);
        tell("Access checked");
      } else if (r.message) tell(r.message);
    });
  }
  function checkUpdates() {
    return task(async () => {
      const version = await invoke<string>("update", { install: false });
      if (!version) tell("compute.rs is up to date");
      else
        ask({
          title: "Install version " + version + "?",
          hint: "compute.rs will restart after the signed update is installed.",
          label: "Install and restart",
          run: () =>
            void task(async () => {
              await invoke("update", { install: true });
            }),
        });
    });
  }
  function register(id: string) {
    return task(async () => {
      const { path } = await act("select");
      if (path) change({ apps: { ...s.apps, [id]: path } });
    });
  }
  function add() {
    name("");
    ask({
      title: "Add Lua app",
      name: true,
      hint: "Enter the package ID, then choose app.toml or a trusted Lua file. Full Access lets Lua run with your user permissions.",
      label: "Choose file…",
      used: Object.keys({ ...s.apps, ...catalog?.apps }),
      run: register,
    });
  }
  function remove(id: string) {
    ask({
      title: "Remove " + id + "?",
      hint: "Local files will remain on disk.",
      label: "Remove",
      danger: true,
      run: () => {
        const apps = { ...s.apps };
        delete apps[id];
        change({ apps });
      },
    });
  }
  function setToken(value: TokenAction) {
    dispatch({ type: "token", token: value });
    warn("");
    tell("");
  }
  const invalidName =
    modal?.name && (!validName(newName) || modal.used?.includes(newName));
  return {
    info,
    catalog,
    executable,
    s,
    saved,
    token,
    setToken,
    dirty,
    problem,
    undo,
    ...server,
    tab,
    notice,
    error,
    busy,
    modal,
    newName,
    name,
    access,
    change,
    navigate,
    task,
    commit,
    discard,
    run,
    checkUpdates,
    add,
    remove,
    register,
    invalidName,
    ask,
    tell,
    refresh,
    conflict: !!external,
  };
}
export type View = ReturnType<typeof useSettingsView>;
