import type { Settings } from "./settings.generated";
export type { Settings, Profile, Provider } from "./settings.generated";
export type Info = {
  settings: Settings;
  updates: boolean;
  platform: string;
  version: string;
};
export const sections = [
  "General",
  "Apps",
  "Permissions",
  "Connections",
] as const;
export type Section = (typeof sections)[number];
export type TokenAction = "keep" | "generate" | "rotate";
export function listener(listen: string) {
  const i = listen.lastIndexOf(":");
  const host = listen.slice(0, i),
    port = listen.slice(i + 1);
  const network = !(host === "[::1]" || host.startsWith("127."));
  const local =
    host === "0.0.0.0" ? "127.0.0.1" : host === "[::]" ? "[::1]" : host;
  return { network, host, port, url: "http://" + local + ":" + port };
}
export function visibleApps(c: Catalog, s: Settings, query: string) {
  const term = query.trim().toLowerCase();
  return Object.values(c.apps)
    .filter(
      (a) =>
        (a.installed ||
          Object.hasOwn(s.apps, a.id) ||
          Object.hasOwn(s.executables, a.id)) &&
        [a.title, a.id, ...a.hosts, ...a.capabilities]
          .join(" ")
          .toLowerCase()
          .includes(term),
    )
    .sort((a, b) => a.title.localeCompare(b.title));
}
export function appName(path: string, c?: Catalog) {
  return (
    Object.values(c?.apps ?? {}).find((a) => a.executable === path)?.title ??
    path
      .split(/[\\/]/)
      .pop()!
      .replace(/\.exe$/i, "")
  );
}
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

export const validName = (name: string) =>
  /^[a-zA-Z0-9_-]{1,70}$/.test(name) &&
  !["__proto__", "constructor", "prototype", "operation"].includes(name);
export function validate(s: Settings) {
  const { port } = listener(s.listen);
  if (!/^\d+$/.test(port) || +port < 1 || +port > 65535)
    return "Choose a port from 1 to 65,535.";
  if (
    !Number.isInteger(s.retention_days) ||
    s.retention_days < 1 ||
    s.retention_days > 3650
  )
    return "Choose a retention period from 1 to 3,650 days.";
  return "";
}
