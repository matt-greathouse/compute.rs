import { BrowserConnection } from "../components/BrowserConnection";
import { useState } from "react";
import * as Dialog from "@radix-ui/react-dialog";
import {
  Plus,
  ChevronRight,
  X,
  ArrowLeft,
  Blocks,
  FolderOpen,
  Check,
} from "lucide-react";
import type { View } from "../hooks/useSettingsView";
import { Panel, Row, Toggle } from "../components/Controls";
import { AppIcon } from "../components/AppIcon";
import { type Integration, toggleItem, visibleApps } from "../model";
import css from "../settings.module.css";

const groups = {
  desktop: "Desktop",
  browser: "Browsers",
  native: "Applications",
  website: "Websites",
  lua: "Local Lua apps",
};
function status(a: Integration) {
  if (!a.installed) return "Needs repair";
  if (!a.enabled) return "Disabled";
  if (a.available) return "Enabled";
  return a.reason === "Needs access" ? "Needs access" : "Unavailable";
}
export function Details({
  view,
  app: a,
  select,
}: {
  view: View;
  app: Integration;
  select: (id: string) => void;
}) {
  const { s, catalog, change, navigate, register, remove, executable } = view;
  const custom = Object.hasOwn(s.apps, a.id);
  const path = custom ? s.apps[a.id] : (a.executable ?? s.executables[a.id]);

  const preferred = catalog?.apps[s.browser];
  return (
    <>
      <button className={css.back} onClick={() => select("")}>
        <ArrowLeft />
        All apps
      </button>
      <div className={css.heading}>
        <AppIcon app={a} />
        <h2>{a.title}</h2>
        <span className={css.badge}>{status(a)}</span>
      </div>
      {a.reason && a.reason !== "Disabled" && a.reason !== "Needs access" && (
        <p className={css.callout}>
          {a.reason}.
          {a.kind !== "website" &&
            " Check the selected file or install the required application."}
        </p>
      )}
      {a.kind === "browser" && !custom && a.installed && (
        <BrowserConnection key={a.id} browser={a.id} enabled={a.enabled} />
      )}
      <Panel label="Availability">
        <Row
          title="Enable tools"
          hint="Expose these tools to connected assistants when permitted. This does not grant access."
        >
          <Toggle
            label={"Enable " + a.title}
            value={!s.disabled_apps.includes(a.id)}
            onChange={(value) =>
              change({
                disabled_apps: toggleItem(s.disabled_apps, a.id, !value),
              })
            }
          />
        </Row>
        <Row
          title="Permissions"
          hint={
            s.access === "unconfigured"
              ? "Choose an access level first."
              : s.access === "full"
                ? "Full Access"
                : a.hosts.length
                  ? "Required websites · " + a.hosts.join(", ")
                  : a.executable
                    ? s.allowed_apps.includes(a.executable)
                      ? "Allowed in Limited Access"
                      : "Application access required"
                    : "Restricted to your allowed applications and websites."
          }
        >
          <button onClick={() => navigate("Permissions")}>Review access</button>
        </Row>
        {a.kind === "browser" && !custom && (
          <>
            <Row
              title="Preferred browser"
              hint={
                "Selected for browser controls · " +
                (preferred?.title ?? s.browser)
              }
            >
              {s.browser === a.id ? (
                <span className={css.badge}>
                  <Check /> Preferred
                </span>
              ) : (
                <button
                  disabled={!a.installed || !a.enabled}
                  onClick={() => change({ browser: a.id })}
                >
                  Use {a.title}
                </button>
              )}
            </Row>
          </>
        )}
      </Panel>
      {!!a.capabilities.length && (
        <Panel label="Supported commands">
          <div className={css.commands}>
            {a.capabilities.map((command) => (
              <code key={command}>{command}</code>
            ))}
          </div>
        </Panel>
      )}
      {a.kind === "website" && !custom && (
        <Panel label="Browser connection">
          <Row
            title={preferred?.title ?? s.browser}
            hint="Connect the extension in your preferred browser. Amazon uses the selected profile."
          >
            <button onClick={() => select(s.browser)}>Browser settings</button>
          </Row>
          {s.access === "limited" &&
            !a.capabilities.includes("add_to_cart") && (
              <p className={css.note}>
                Allow the preferred browser in Permissions to enable Add to
                Cart.
              </p>
            )}
        </Panel>
      )}
      {a.kind !== "desktop" && (a.kind !== "website" || custom) && (
        <Panel label="Installation">
          <Row
            title={custom ? "Lua package or script" : "Application file"}
            hint={path ?? "Choose the installed application."}
          >
            <button
              onClick={() => (custom ? register(a.id) : executable(a.id))}
            >
              {a.installed ? "Change file…" : "Locate…"}
            </button>
            {custom && (
              <button className={css.danger} onClick={() => remove(a.id)}>
                Remove
              </button>
            )}
          </Row>
        </Panel>
      )}
    </>
  );
}
export function Apps({ view }: { view: View }) {
  const { catalog, s, add, executable } = view;
  const [term, search] = useState(""),
    [id, select] = useState(""),
    [adding, open] = useState(false);
  const selected = catalog?.apps[id];
  if (selected) return <Details view={view} app={selected} select={select} />;
  const rows = catalog ? visibleApps(catalog, s, term) : [];
  const missing = Object.values(catalog?.apps ?? {}).filter(
    (a) => !a.installed && !Object.hasOwn(s.apps, a.id),
  );
  return (
    <>
      <div className={css.toolbar}>
        <input
          type="search"
          aria-label="Search apps"
          placeholder="Search apps or commands"
          value={term}
          onChange={(e) => search(e.target.value)}
        />
        <Dialog.Root open={adding} onOpenChange={open}>
          <Dialog.Trigger asChild>
            <button className={css.primary} disabled={!catalog}>
              <Plus />
              Add app
            </button>
          </Dialog.Trigger>
          <Dialog.Portal>
            <Dialog.Overlay className={css.overlay} />
            <Dialog.Content className={css.modal}>
              <Dialog.Close className={css.close} aria-label="Close">
                <X />
              </Dialog.Close>
              <Dialog.Title>Add app</Dialog.Title>
              <Dialog.Description>
                compute.rs finds supported apps automatically. You can also
                register a workflow or locate an app manually.
              </Dialog.Description>
              <button
                className={css.item}
                onClick={() => {
                  open(false);
                  add();
                }}
              >
                <Blocks />
                Add Lua app
                <ChevronRight />
              </button>
              {missing.map((a) => (
                <button
                  className={css.item}
                  key={a.id}
                  onClick={() => {
                    open(false);
                    void executable(a.id);
                  }}
                >
                  <AppIcon app={a} />
                  <strong>Locate {a.title}</strong>
                  <FolderOpen />
                </button>
              ))}
            </Dialog.Content>
          </Dialog.Portal>
        </Dialog.Root>
      </div>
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
            {apps.map((a) => (
              <button
                className={css.item}
                key={a.id}
                onClick={() => select(a.id)}
              >
                <AppIcon app={a} />
                <strong>{a.title}</strong>
                <span className={css.state} data-ready={a.available}>
                  {kind === "browser" &&
                  !Object.hasOwn(s.apps, a.id) &&
                  a.available
                    ? "Extension & settings"
                    : status(a)}
                </span>
                <ChevronRight />
              </button>
            ))}
          </Panel>
        );
      })}
    </>
  );
}
