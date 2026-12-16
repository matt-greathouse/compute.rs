export type Profile = {
  provider: string;
  model: string;
  temperature: number;
  timeout: number;
  parameters: Record<string, unknown>;
};
export type Provider = { endpoint: string; authenticated: boolean };
export type Settings = {
  theme: "system" | "light" | "dark";
  start_at_login: boolean;
  active: string;
  profiles: Record<string, Profile>;
  providers: Record<string, Provider>;
  browser: string;
  browser_profile: string;
  proxy: string;
  listen: string;
  origins: string[];
  apps: Record<string, string>;
  recording: boolean;
  retention_days: number;
};
export type Info = {
  settings: Settings;
  path: string;
  platform: string;
  version: string;
};
export const sections = {
  General: "appearance theme light dark system startup login updates version",
  Models: "profiles test active temperature timeout parameters generation",
  Providers: "api keys endpoint ai authentication token connections",
  Browser: "chrome firefox chromium edge brave proxy profile",
  "Server & Apps": "http mcp origins port token lua registered local",
  Recording: "retention screen video storage",
  Permissions: "desktop accessibility screen capture access privacy",
  Advanced: "config file logs diagnostics folder updates",
};
export type Section = keyof typeof sections;
export function filter(query: string) {
  return (Object.keys(sections) as Section[]).filter((k) =>
    (k + " " + sections[k]).toLowerCase().includes(query.toLowerCase().trim()),
  );
}
export const validName = (name: string) =>
  /^[a-zA-Z0-9_-]{1,70}$/.test(name) &&
  !["__proto__", "constructor", "prototype", "operation"].includes(name);
export const profilesFor = (s: Settings, provider: string) =>
  Object.keys(s.profiles).filter((k) => s.profiles[k].provider === provider);
export function validate(s: Settings) {
  if (!s.profiles[s.active]) return "Choose an existing active model.";
  for (const [name, p] of Object.entries(s.profiles)) {
    if (!p.model.trim()) return "Enter a model for " + name + ".";
    if (!s.providers[p.provider]) return "Select a provider for " + name + ".";
    if (!Number.isInteger(p.timeout) || p.timeout < 1 || p.timeout > 3600)
      return "Use a timeout from 1 to 3,600 seconds.";
  }
  for (const [name, v] of Object.entries(s.providers)) {
    try {
      const u = new URL(v.endpoint);
      if (
        u.username ||
        u.password ||
        u.search ||
        u.hash ||
        !(
          u.protocol === "https:" ||
          (u.protocol === "http:" &&
            ["127.0.0.1", "localhost", "[::1]"].includes(u.hostname))
        )
      )
        throw Error();
    } catch {
      return (
        "Use HTTPS or a localhost URL without credentials for " + name + "."
      );
    }
  }
  if (!validName(s.browser_profile))
    return "Use letters, numbers, underscores or hyphens for the browser profile.";
  if (
    !Number.isInteger(s.retention_days) ||
    s.retention_days < 1 ||
    s.retention_days > 3650
  )
    return "Choose a retention period from 1 to 3,650 days.";
  return "";
}
