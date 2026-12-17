import { it, expect } from "vitest";
import {
  sections,
  listener,
  validName,
  validate,
  visibleApps,
  appName,
  type Catalog,
  type Settings,
} from "./model";
const s: Settings = {
  theme: "dark",
  start_at_login: false,
  active: "a",
  profiles: {
    a: {
      provider: "local",
      temperature: 1,
      model: "m",
      timeout: 60,
      parameters: {},
    },
  },
  providers: {
    local: { endpoint: "http://localhost:1234", authenticated: false },
  },
  browser: "chrome",
  browser_profile: "default",
  proxy: "",
  apps: {},
  access: "full",
  allowed_apps: [],
  allowed_sites: [],
  disabled_apps: [],
  executables: {},
  listen: "127.0.0.1:8787",
  origins: [],
  recording: false,
  retention_days: 14,
};
it("keeps four primary pages", () =>
  expect(sections).toEqual(["General", "Apps", "Permissions", "Connections"]));
it("uses a reachable local endpoint and preserves explicit interfaces", () => {
  expect(listener("0.0.0.0:7777")).toMatchObject({
    url: "http://127.0.0.1:7777",
    network: true,
  });
  expect(listener("[::]:7777").url).toBe("http://[::1]:7777");
  expect(listener("[::1]:7777").network).toBe(false);
  expect(listener("192.168.2.5:7777").network).toBe(true);
  expect(listener(s.listen).network).toBe(false);
  for (const port of ["", "65536", "0", "1.5"])
    expect(validate({ ...s, listen: "127.0.0.1:" + port })).toContain("port");
});
it("searches installed apps by command and keeps broken registrations repairable", () => {
  const app = {
    id: "zen",
    title: "Zen",
    installed: false,
    capabilities: ["launch"],
    hosts: [],
  };
  const c = {
    apps: {
      zen: app,
      steam: {
        ...app,
        installed: true,
        id: "steam",
        title: "Steam",
        capabilities: ["open_library_page"],
        executable: "/bin/steam",
      },
    },
  } as unknown as Catalog;
  expect(visibleApps(c, s, "").map((a) => a.id)).toEqual(["steam"]);
  expect(visibleApps(c, { ...s, apps: { zen: "lost.lua" } }, "launch")).toEqual(
    [app],
  );
  expect(visibleApps(c, s, "library")).toEqual([c.apps.steam]);
  expect(appName("/bin/steam", c)).toBe("Steam");
  expect(appName("C:/Program Files/Editor.exe")).toBe("Editor");
});
it("rejects unsafe names", () => {
  for (const value of ["../foo", "constructor", "", "__proto__", "operation"])
    expect(validName(value)).toBe(false);
});

it("bounds retention", () =>
  expect(validate({ ...s, retention_days: 0 })).toContain("retention"));

import { settingsReducer, type Draft } from "./hooks/useSettings";

it("keeps unsaved fields and token requests through instant preference changes and undo", () => {
  const state: Draft = {
    draft: { ...s, listen: "localhost:8080" },
    saved: s,
    token: "generate",
  };
  const changed = settingsReducer(state, {
    type: "applied",
    patch: { theme: "light" },
    undoing: false,
  });
  expect(changed.saved.listen).toBe(s.listen);
  expect(changed.draft.listen).toBe(state.draft.listen);
  const undone = settingsReducer(changed, {
    type: "applied",
    patch: changed.undo!,
    undoing: true,
  });
  expect(undone.draft).toEqual(state.draft);
  expect(undone.token).toEqual(state.token);
  expect(undone.undo).toBeUndefined();
  expect(settingsReducer(changed, { type: "discard" })).toEqual({
    draft: changed.saved,
    saved: changed.saved,
    token: "keep",
  });
  expect(
    settingsReducer(state, { type: "saved", settings: state.draft }).token,
  ).toEqual("keep");
});
it("keeps advanced configuration when applying unrelated changes", () => {
  const saved = {
    ...s,
    origins: ["https://example.org"],
    proxy: "socks5://localhost:1234",
    browser_profile: "work",
  };
  const state = settingsReducer(
    { saved, draft: saved, token: "keep" },
    { type: "change", patch: { recording: true } },
  );
  expect(state.draft).toEqual({ ...saved, recording: true });
});
import { hostname, toggleItem, broadens } from "./model";
it("matches explicit HTTPS hosts and rejects URL fragments and wildcards", () => {
  expect(hostname(" Example.Org ")).toBe("example.org");
  for (const value of [
    "*.example.org",
    "example.org/path",
    "user@example.org",
    "http://example.org",
    "example.org:8443",
    "example.org.",
  ])
    expect(hostname(value)).toBe("");
});
it("asks for local confirmation when widening grants", () => {
  const limited: Settings = {
    ...s,
    access: "limited",
    allowed_sites: ["example.org"],
  };
  expect(broadens(limited, s)).toBe(true);
  expect(broadens(limited, { ...limited, allowed_sites: [] })).toBe(false);
  expect(broadens(limited, { ...limited, allowed_apps: ["/opt/chrome"] })).toBe(
    true,
  );
  expect(broadens(s, { ...s, apps: { test: "app.toml" } })).toBe(true);
  expect(toggleItem(["steam"], "steam", true)).toEqual(["steam"]);
  expect(toggleItem(["steam"], "steam", false)).toEqual([]);
});
