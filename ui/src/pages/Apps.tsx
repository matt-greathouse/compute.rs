import { useState } from "react";
import {
  Plus,
  RefreshCw,
  Trash2,
  Globe,
  Monitor,
  Blocks,
  AppWindow,
  Chrome,
  Gamepad2,
  MessagesSquare,
  ExternalLink,
} from "lucide-react";
import type { View } from "../hooks/useSettingsView";
import { Panel, Toggle } from "../components/Controls";
import { toggleItem } from "../model";
import css from "../settings.module.css";

const groups = {
  desktop: "Desktop",
  browser: "Browsers",
  native: "Applications",
  website: "Websites",
  lua: "Local Lua apps",
};
export function Apps({ view }: { view: View }) {
  const { catalog, change, s, refreshApps, add, remove, executable, navigate } =
    view;
  const [filter, search] = useState("");
  const rows = Object.values(catalog?.apps ?? {}).filter((a) =>
    [a.title, a.id, a.kind, ...a.capabilities]
      .join(" ")
      .toLowerCase()
      .includes(filter.toLowerCase()),
  );
  return (
    <>
      <div className={css.toolbar} data-setting="Installed integrations">
        <input
          type="search"
          aria-label="Filter apps"
          placeholder="Find apps or commands"
          value={filter}
          onChange={(e) => search(e.target.value)}
        />
        <button onClick={() => refreshApps()}>
          <RefreshCw />
          Refresh
        </button>
        <button onClick={() => add("app")}>
          <Plus />
          Add Lua app
        </button>
      </div>
      <p>
        Enabled tools appear on the shared server when access is granted.
        Turning off a tool leaves desktop permissions unchanged.
      </p>
      {!catalog ? (
        <p role="status">Checking applications…</p>
      ) : (
        !rows.length && <p role="status">No matching apps.</p>
      )}
      {Object.entries(groups).map(([kind, label]) => {
        const apps = rows.filter((a) => a.kind === kind);
        if (!apps.length) return null;
        return (
          <Panel label={label} key={kind}>
            {apps.map((a) => {
              const Icon =
                a.id === "discord"
                  ? MessagesSquare
                  : a.id === "steam"
                    ? Gamepad2
                    : a.id === "chrome"
                      ? Chrome
                      : kind === "browser" || kind === "website"
                        ? Globe
                        : kind === "desktop"
                          ? Monitor
                          : kind === "lua"
                            ? Blocks
                            : AppWindow;
              return (
                <div key={a.id} className={css.catalogRow}>
                  <span className={css.appIcon}>
                    <Icon />
                  </span>
                  <div>
                    <strong>{a.title}</strong>
                    <p>
                      {a.available ? "Available" : a.reason}
                      {a.hosts.length > 0 ? " · " + a.hosts.join(", ") : ""}
                    </p>
                    {a.capabilities.length > 0 && (
                      <details>
                        <summary>{a.capabilities.length} commands</summary>
                        <p>{a.capabilities.join(", ")}</p>
                      </details>
                    )}
                    {a.executable && (
                      <p className={css.filePath}>{a.executable}</p>
                    )}
                  </div>
                  <div className={css.toolbar}>
                    {a.reason === "Needs access" && (
                      <button onClick={() => navigate("Permissions")}>
                        Access
                        <ExternalLink />
                      </button>
                    )}
                    {a.id in s.apps ? (
                      <button
                        aria-label={"Remove " + a.title}
                        onClick={() => remove("apps", a.id)}
                      >
                        <Trash2 />
                      </button>
                    ) : (
                      kind !== "desktop" && (
                        <button onClick={() => executable(a.id)}>
                          {a.installed ? "Change path" : "Locate…"}
                        </button>
                      )
                    )}
                    <Toggle
                      label={"Enable " + a.title}
                      value={!s.disabled_apps.includes(a.id)}
                      onChange={(enabled) =>
                        change({
                          disabled_apps: toggleItem(
                            s.disabled_apps,
                            a.id,
                            !enabled,
                          ),
                        })
                      }
                    />
                  </div>
                </div>
              );
            })}
          </Panel>
        );
      })}
    </>
  );
}
