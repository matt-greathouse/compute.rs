import { useState, useEffect } from "react";
import * as Dialog from "@radix-ui/react-dialog";
import { invoke } from "@tauri-apps/api/core";
import {
  ShieldCheck,
  Monitor,
  Check,
  Plus,
  X,
  Globe,
  FolderOpen,
} from "lucide-react";
import { appName, hostname, toggleItem } from "../model";
import { Panel } from "./Controls";
import { AppIcon } from "./AppIcon";
import type { View } from "../hooks/useSettingsView";
import css from "../settings.module.css";

function ApplicationPicker({ view }: { view: View }) {
  const { s, change, executable, catalog } = view;
  const [open, show] = useState(false),
    [query, search] = useState("");
  const [files, setFiles] = useState<string[]>(),
    [error, warn] = useState("");
  useEffect(() => {
    if (!open) return;
    let active = true;
    warn("");
    void invoke<string[]>("inventory")
      .then((list) => {
        if (active) setFiles(list);
      })
      .catch((e) => {
        if (active) warn(String(e));
      });
    return () => {
      active = false;
    };
  }, [open]);
  const options = Object.values(catalog?.apps ?? {}).flatMap((a) =>
    a.executable ? [a.executable] : [],
  );
  const paths = [...new Set([...options, ...(files ?? [])])]
    .filter(
      (path) =>
        !s.allowed_apps.includes(path) &&
        (appName(path, catalog) + " " + path)
          .toLowerCase()
          .includes(query.trim().toLowerCase()),
    )
    .sort((a, b) => appName(a, catalog).localeCompare(appName(b, catalog)));
  return (
    <Dialog.Root
      open={open}
      onOpenChange={(o) => {
        show(o);
        search("");
      }}
    >
      <Dialog.Trigger asChild>
        <button className={css.add}>
          <Plus />
          Add application
        </button>
      </Dialog.Trigger>
      <Dialog.Portal>
        <Dialog.Overlay className={css.overlay} />
        <Dialog.Content className={css.modal}>
          <Dialog.Close className={css.close} aria-label="Close">
            <X />
          </Dialog.Close>
          <Dialog.Title>Allow an application</Dialog.Title>
          <Dialog.Description>
            Choose an app you trust. Terminals can run other programs. Browsers
            still need separate site permissions.
          </Dialog.Description>
          <input
            type="search"
            aria-label="Find an application"
            placeholder="Search applications"
            value={query}
            onChange={(e) => search(e.target.value)}
          />
          <div className={css.inventory}>
            {paths.map((path) => (
              <button
                key={path}
                className={css.item}
                onClick={() => {
                  change({
                    allowed_apps: toggleItem(s.allowed_apps, path, true),
                  });
                  show(false);
                  search("");
                }}
              >
                <AppIcon path={path} />
                <span>
                  <strong>{appName(path, catalog)}</strong>
                  <small>{path}</small>
                </span>
                <Plus />
              </button>
            ))}
            {error ? (
              <p role="alert">{error}</p>
            ) : !files ? (
              <p role="status">Finding applications…</p>
            ) : (
              !paths.length && <p>No more matches. Choose a file instead.</p>
            )}
          </div>
          <button
            onClick={() => {
              show(false);
              void executable();
            }}
          >
            <FolderOpen />
            Choose executable…
          </button>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
export function Access({ view }: { view: View }) {
  const { s, saved, change, catalog } = view;
  const [raw, setRaw] = useState(""),
    [adding, show] = useState(false);
  const host = hostname(raw);
  const browser = catalog?.apps[catalog.browser ?? ""]?.title;
  const add = () => {
    if (host && !s.allowed_sites.includes(host)) {
      change({ allowed_sites: toggleItem(s.allowed_sites, host, true) });
      setRaw("");
      show(false);
    }
  };
  const names = s.allowed_apps.map((p) => appName(p, catalog));
  return (
    <>
      {saved.access === "unconfigured" && (
        <p className={css.callout} role="status">
          Choose an access level and save it to start using compute.rs. The
          server stays off until you start it.
        </p>
      )}
      <section>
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
          <Panel label="Allowed applications">
            {s.allowed_apps.map((path, i) => (
              <div className={css.item} key={path} title={path}>
                <AppIcon path={path} />
                <span>
                  <strong>{names[i]}</strong>
                  {names.indexOf(names[i]) !== names.lastIndexOf(names[i]) && (
                    <small>{path}</small>
                  )}
                </span>
                <button
                  className={css.iconButton}
                  aria-label={"Remove " + names[i]}
                  onClick={() =>
                    change({
                      allowed_apps: toggleItem(s.allowed_apps, path, false),
                    })
                  }
                >
                  <X />
                </button>
              </div>
            ))}
            <ApplicationPicker view={view} />
            <p className={css.note}>
              Browser access covers browser controls only. Allow each website
              separately.
            </p>
          </Panel>
          <Panel label="Allowed websites">
            {s.allowed_sites.map((site) => (
              <div className={css.item} key={site}>
                <Globe />
                <strong>{site}</strong>
                <button
                  className={css.iconButton}
                  aria-label={"Remove " + site}
                  onClick={() =>
                    change({
                      allowed_sites: toggleItem(s.allowed_sites, site, false),
                    })
                  }
                >
                  <X />
                </button>
              </div>
            ))}
            {adding ? (
              <form
                onSubmit={(e) => {
                  e.preventDefault();
                  add();
                }}
              >
                <div className={css.toolbar}>
                  <input
                    aria-label="Website hostname"
                    placeholder="example.com"
                    value={raw}
                    onChange={(e) => setRaw(e.target.value)}
                  />
                  <button
                    type="submit"
                    disabled={!host || s.allowed_sites.includes(host)}
                  >
                    Add
                  </button>
                  <button
                    type="button"
                    onClick={() => {
                      show(false);
                      setRaw("");
                    }}
                  >
                    Cancel
                  </button>
                </div>
                {raw && !host && (
                  <p role="alert" className={css.error}>
                    Enter a hostname without a path, port or protocol.
                  </p>
                )}
                {host && s.allowed_sites.includes(host) && (
                  <p role="status">Already allowed.</p>
                )}
              </form>
            ) : (
              <button className={css.add} onClick={() => show(true)}>
                <Plus />
                Add website
              </button>
            )}
            <p className={css.note}>
              Only exact HTTPS hostnames are allowed.{" "}
              {browser
                ? "Sites use a separate " +
                  browser +
                  " profile without granting general browser access."
                : "Install or enable a Chromium browser for verified website access."}
            </p>
          </Panel>
          <p className={css.note}>
            Full-screen captures, recording and clipboard access are blocked.
            compute.rs stops when it cannot verify the target.
          </p>
        </>
      )}
    </>
  );
}
