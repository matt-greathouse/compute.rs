import type { View } from "../hooks/useSettingsView";
import { FolderOpen } from "lucide-react";
import { Panel, Row } from "../components/Controls";

export function Advanced({ view }: { view: View }) {
  const { info, dirty, run } = view;
  return (
    <Panel label="Local files">
      <Row title="Configuration" hint={info.path}>
        <button onClick={() => run("config")}>
          <FolderOpen />
          Show folder
        </button>
      </Row>
      <Row title="Server log" hint="Review startup and connection errors.">
        <button onClick={() => run("logs")}>Open log</button>
      </Row>
      <Row title="Reload settings" hint="Read changes made outside Compute.">
        <button disabled={dirty} onClick={() => window.location.reload()}>
          Reload
        </button>
      </Row>
    </Panel>
  );
}
