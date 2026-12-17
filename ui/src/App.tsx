import { useLayoutEffect } from "react";
import { Apps } from "./pages/Apps";
import { General } from "./pages/General";
import { Connections } from "./pages/Connections";
import { Permissions } from "./pages/Permissions";

import type { Info, Section } from "./model";
import { useSettingsView } from "./hooks/useSettingsView";
import { Sidebar } from "./components/Sidebar";
import { SaveBar } from "./components/SaveBar";
import { ConfirmDialog } from "./components/ConfirmDialog";
import css from "./settings.module.css";
const subtitles: Record<Section, string> = {
  General: "Personalize how compute.rs works on your desktop.",
  Apps: "Choose which tools your assistants can use.",
  Permissions: "Choose what compute.rs can see and control.",
  Connections: "Connect an assistant to compute.rs.",
};
const pages = { General, Apps, Permissions, Connections };
export function SettingsApp({ info }: { info: Info }) {
  const view = useSettingsView(info);
  const { busy, tab, dirty, error, notice, undo } = view;
  const Page = pages[tab];
  const showBar = !!(view.conflict || busy || dirty || notice || error || undo);
  useLayoutEffect(() => {
    const field = document.activeElement;
    if (showBar && field instanceof HTMLElement && field.closest("article")) {
      field.scrollIntoView({ block: "nearest" });
    }
  }, [showBar, dirty, view.conflict, error, view.problem]);
  return (
    <div className={css.shell}>
      <Sidebar view={view} />
      <main>
        <article key={tab}>
          <header>
            <h1>{tab}</h1>
            <p>{subtitles[tab]}</p>
          </header>
          <fieldset disabled={busy}>
            <Page view={view} />
          </fieldset>
        </article>
        {showBar && <SaveBar view={view} />}
      </main>
      <ConfirmDialog view={view} />
    </div>
  );
}
