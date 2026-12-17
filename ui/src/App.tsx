import { General } from "./pages/General";
import { Models } from "./pages/Models";
import { Providers } from "./pages/Providers";
import { Browser } from "./pages/Browser";
import { Server } from "./pages/Server";
import { Recording } from "./pages/Recording";
import { Permissions } from "./pages/Permissions";
import { Advanced } from "./pages/Advanced";
import type { Info, Section } from "./model";
import { useSettingsView } from "./hooks/useSettingsView";
import { Sidebar } from "./components/Sidebar";
import { SaveBar } from "./components/SaveBar";
import { ConfirmDialog } from "./components/ConfirmDialog";
import css from "./settings.module.css";
const subtitles: Record<Section, string> = {
  General: "Make Compute feel at home on your desktop.",
  Models: "Choose a model and set defaults for each workflow.",
  Providers: "Manage the services your models connect to.",
  Browser: "Choose a separate browser profile for automations.",
  "Server & Apps": "Decide which apps clients can use and how they connect.",
  Recording: "Control when Compute saves video of your desktop.",
  Permissions: "Review what Compute can see and control.",
  Advanced: "Inspect configuration and troubleshoot local services.",
};

const pages = {
  General: General,
  Models: Models,
  Providers: Providers,
  Browser: Browser,
  "Server & Apps": Server,
  Recording: Recording,
  Permissions: Permissions,
  Advanced: Advanced,
};
export function SettingsApp({ info }: { info: Info }) {
  const view = useSettingsView(info);
  const { busy, tab, dirty, error, notice, undo } = view;
  const Page = pages[tab];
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
        {(busy || dirty || notice || error || undo) && <SaveBar view={view} />}
      </main>
      <ConfirmDialog view={view} />
    </div>
  );
}
