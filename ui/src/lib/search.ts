import type { Section } from "../model";
const index: Record<Section, Record<string, string>> = {
  General: {
    Appearance: "theme light dark system",
    "Launch at login": "startup tray",
    Compute: "version updates",
  },
  Models: {
    Editing: "profiles active",
    Provider: "service",
    "Model ID": "name",
    Connection: "test",
    Temperature: "generation",
    Timeout: "seconds",
    "Maximum output tokens": "limit",
  },
  Providers: {
    Provider: "service",
    "API base URL": "endpoint",
    "Use an API key": "authentication credentials",
  },
  Browser: {
    Browser: "chrome edge firefox brave chromium",
    Profile: "browser profile",
    "Proxy server": "socks network",
  },
  "Server & Apps": {
    "Listen address": "server port http mcp",
    "Bearer token": "security",
    "Allowed origins": "cors",
    "Check configuration": "test apps lua",
  },
  Recording: {
    "Record desktop activity": "screen video",
    Retention: "days",
    "Local recordings": "folder mp4",
  },
  Permissions: {
    Accessibility: "desktop access",
    "Screen capture": "privacy screenshots",
  },
  Advanced: {
    Configuration: "config settings file folder",
    "Server log": "diagnostics",
    "Reload settings": "refresh",
  },
};
export function searchSettings(query: string) {
  const words = query.trim().toLowerCase().split(/\s+/);
  return (Object.keys(index) as Section[]).flatMap((section) =>
    Object.entries(index[section])
      .filter(([label, tags]) =>
        words.every((word) =>
          (section + " " + label + " " + tags).toLowerCase().includes(word),
        ),
      )
      .map(([label]) => ({ section, label })),
  );
}
