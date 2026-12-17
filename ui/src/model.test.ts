import { it, expect } from "vitest";
import {
  filter,
  validName,
  validate,
  profilesFor,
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
  listen: "127.0.0.1:8787",
  origins: [],
  recording: false,
  retention_days: 14,
};
it("finds settings by intent", () => {
  expect(filter("API key")).toEqual(["Providers"]);
  expect(filter("screen")).toEqual(["Recording", "Permissions"]);
  expect(filter("MCP")).toEqual(["Server & Apps"]);
});
it("protects linked providers and active models", () => {
  expect(profilesFor(s, "local")).toEqual(["a"]);
  expect(validate({ ...s, profiles: {} })).toContain("active");
  expect(validate({ ...s, providers: {} })).toContain("provider");
});
it("rejects unsafe names", () => {
  for (const value of ["../foo", "constructor", "", "__proto__", "operation"])
    expect(validName(value)).toBe(false);
});
it("rejects exposed credentials and insecure remote endpoints", () => {
  expect(validate(s)).toBe("");
  for (const endpoint of [
    "http://localhost.evil",
    "https://name:key@host",
    "https://example.com?key=x",
  ]) {
    expect(
      validate({
        ...s,
        providers: { local: { endpoint, authenticated: true } },
      }),
    ).toContain("HTTPS");
  }
});
it("bounds retention", () =>
  expect(validate({ ...s, retention_days: 0 })).toContain("retention"));

import { settingsReducer, type Draft } from "./hooks/useSettings";
import { searchSettings } from "./lib/search";
it("keeps unsaved fields and secrets through instant preference changes and undo", () => {
  const state: Draft = {
    draft: { ...s, listen: "localhost:8080" },
    saved: s,
    keys: { "server-token": "temporary" },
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
  expect(undone.keys).toEqual(state.keys);
  expect(undone.undo).toBeUndefined();
  expect(settingsReducer(changed, { type: "discard" })).toEqual({
    draft: changed.saved,
    saved: changed.saved,
    keys: {},
  });
  expect(
    settingsReducer(state, { type: "saved", settings: state.draft }).keys,
  ).toEqual({});
});
it("searches individual rows using keywords", () => {
  expect(searchSettings("mcp port")).toEqual([
    { section: "Server & Apps", label: "Listen address" },
  ]);
  expect(searchSettings("temp")[0].label).toBe("Temperature");
  expect(searchSettings("unknown")).toEqual([]);
});
