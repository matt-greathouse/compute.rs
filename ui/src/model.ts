import type { Settings } from "./settings.generated";
export type { Settings, Profile, Provider } from "./settings.generated";
export type Info = {
  settings: Settings;
  path: string;
  platform: string;
  version: string;
};
export const sections = {
  General: "appearance theme light dark system startup login updates version",
  Apps: "integrations lua steam discord packages installed catalog",
  Permissions:
    "desktop accessibility screen capture access privacy allowlist websites",
  Browsers: "chrome firefox chromium edge brave zen proxy profile",
  Models: "profiles test active temperature timeout parameters generation",
  Providers: "api keys endpoint ai authentication token connections",
  Server: "http mcp origins port token local",
  Recording: "retention screen video storage",
  Advanced: "config file logs diagnostics folder updates",
};
export type Integration = {
  id: string;
  title: string;
  kind: string;
  enabled: boolean;
  installed: boolean;
  available: boolean;
  executable: string | null;
  capabilities: string[];
  reason: string;
  hosts: string[];
};
export type Catalog = {
  apps: Record<string, Integration>;
  browser: string | null;
};
export function toggleItem(values: string[], key: string, checked: boolean) {
  return checked
    ? [...new Set([...values, key])]
    : values.filter((v) => v !== key);
}
export function hostname(raw: string) {
  const name = raw.trim().toLowerCase();
  if (
    !/^[a-z0-9.-]+$/.test(name) ||
    name.split(".").some((v) => !v || v.startsWith("-") || v.endsWith("-"))
  )
    return "";
  try {
    const u = new URL("https://" + name);
    return u.hostname === name && !/^([0-9.]+)$/.test(name) ? name : "";
  } catch {
    return "";
  }
}
export function broadens(saved: Settings, next: Settings) {
  return (
    (next.access === "full" && saved.access !== "full") ||
    (next.access === "limited" &&
      (next.allowed_apps.some((v) => !saved.allowed_apps.includes(v)) ||
        next.allowed_sites.some((v) => !saved.allowed_sites.includes(v)))) ||
    saved.disabled_apps.some((v) => !next.disabled_apps.includes(v)) ||
    Object.entries(next.apps).some(([k, v]) => saved.apps[k] !== v) ||
    Object.entries(next.executables).some(
      ([k, v]) => saved.executables[k] !== v,
    )
  );
}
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
    if (!validName(name)) return "Choose a valid profile name.";
    if (
      p.temperature < 0 ||
      p.temperature > 2 ||
      !Number.isFinite(p.temperature)
    )
      return "Choose a temperature from 0 to 2.";
    if (!p.model.trim()) return "Enter a model for " + name + ".";
    if (!s.providers[p.provider]) return "Select a provider for " + name + ".";
    if (!Number.isInteger(p.timeout) || p.timeout < 1 || p.timeout > 3600)
      return "Use a timeout from 1 to 3,600 seconds.";
  }
  for (const [name, v] of Object.entries(s.providers)) {
    if (!validName(name)) return "Choose a valid provider name.";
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
