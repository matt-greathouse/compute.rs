import { useState } from "react";
import { ShieldCheck, Monitor, Check, Plus, X } from "lucide-react";
import { hostname, toggleItem } from "../model";
import { Panel, Row, Toggle } from "./Controls";
import type { View } from "../hooks/useSettingsView";
import css from "../settings.module.css";

export function Access({ view }: { view: View }) {
  const { s, saved, change, inventory, catalog, executable } = view;
  const [raw, setRaw] = useState(""),
    [find, filter] = useState("");
  const host = hostname(raw);
  const options = Object.values(catalog?.apps ?? {}).filter(
    (a) => a.executable,
  );
  const files = [
    ...new Set([
      ...s.allowed_apps,
      ...options.map((a) => a.executable!),
      ...inventory,
    ]),
  ].filter((p) => p.toLowerCase().includes(find.toLowerCase()));
  const add = () => {
    if (host) {
      change({ allowed_sites: toggleItem(s.allowed_sites, host, true) });
      setRaw("");
    }
  };
  return (
    <>
      {saved.access === "unconfigured" && (
        <p className={css.callout} role="status">
          Choose an access level and save it to start using Compute. The server
          stays off until you start it.
        </p>
      )}
      <section data-setting="Access level">
        <h2>Access level</h2>
        <div className={css.levels}>
          {(["limited", "full"] as const).map((level) => {
            const Icon = level === "full" ? Monitor : ShieldCheck;
            return (
              <button
                key={level}
                aria-pressed={s.access === level}
                onClick={() => change({ access: level })}
              >
                <span>
                  <Icon />
                  {level === "full" ? "Full Access" : "Limited Access"}
                  {s.access === level && <Check />}
                </span>
                <small>
                  {level === "full"
                    ? "Control the entire desktop and run trusted Lua with your user permissions."
                    : "Only control selected apps and websites. Lua runs with restricted APIs."}
                </small>
              </button>
            );
          })}
        </div>
      </section>
      {s.access === "limited" && (
        <>
          <Panel label={"Applications · " + s.allowed_apps.length + " allowed"}>
            <div className={css.toolbar}>
              <input
                type="search"
                aria-label="Find an application"
                placeholder="Find an application"
                value={find}
                onChange={(e) => filter(e.target.value)}
              />
              <button onClick={() => executable()}>
                <Plus />
                Choose executable…
              </button>
            </div>
            <p>
              Browser access covers browser controls only. Allow each website
              separately. Only select apps you trust. Terminals can run
              programs.
            </p>
            <div className={css.inventory}>
              {files.map((path) => {
                const label =
                  options.find((a) => a.executable === path)?.title ??
                  path.split(/[\\/]/).pop()!;
                return (
                  <Row key={path} title={label} hint={path}>
                    <Toggle
                      label={"Allow " + path}
                      value={s.allowed_apps.includes(path)}
                      onChange={(enabled) =>
                        change({
                          allowed_apps: toggleItem(
                            s.allowed_apps,
                            path,
                            enabled,
                          ),
                        })
                      }
                    />
                  </Row>
                );
              })}
              {!files.length && (
                <p>No matches. Choose an executable to add it.</p>
              )}
            </div>
          </Panel>
          <Panel label="Websites">
            <Row
              title="Allow an HTTPS website"
              hint="Enter an exact hostname. Subdomains have their own permissions."
            >
              <input
                aria-label="Website hostname"
                placeholder="example.com"
                value={raw}
                onChange={(e) => setRaw(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter") add();
                }}
              />
              <button
                disabled={!host || s.allowed_sites.includes(host)}
                onClick={add}
              >
                Add
              </button>
            </Row>
            {raw && !host && (
              <p role="alert" className={css.error}>
                Use a hostname without a path, port or protocol.
              </p>
            )}
            {s.allowed_sites.map((site) => (
              <Row key={site} title={site}>
                <button
                  aria-label={"Remove " + site}
                  onClick={() =>
                    change({
                      allowed_sites: toggleItem(s.allowed_sites, site, false),
                    })
                  }
                >
                  <X />
                </button>
              </Row>
            ))}
            <p className={css.note}>
              Allowed sites can use{" "}
              {catalog?.browser ?? "an installed Chromium browser"} in a
              separate managed profile without general browser access.
            </p>
          </Panel>
          <p>
            Whole-screen captures, recording and clipboard access are disabled.
            Compute stops an action if it cannot verify its target.
          </p>
        </>
      )}
    </>
  );
}
