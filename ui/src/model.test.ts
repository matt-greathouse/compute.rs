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
