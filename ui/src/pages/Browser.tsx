import type { View } from "../hooks/useSettingsView";
import { Panel, Row, Select } from "../components/Controls";

export function Browser({ view }: { view: View }) {
  const { s, change } = view;
  return (
    <Panel label="Managed browser">
      <Row title="Browser">
        <Select
          label="Browser"
          value={s.browser}
          options={["chrome", "chromium", "brave", "edge", "firefox"]}
          onChange={(browser) => change({ browser })}
        />
      </Row>
      <Row
        title="Profile"
        hint="Stored separately from your personal browsing data."
      >
        <input
          aria-label="Browser profile"
          value={s.browser_profile}
          onChange={(e) => change({ browser_profile: e.target.value })}
        />
      </Row>
      <Row
        title="Proxy server"
        hint={
          s.browser === "firefox"
            ? "Managed inspection and proxy options require Chromium."
            : "Optional HTTP, HTTPS or SOCKS5 URL"
        }
      >
        <input
          disabled={s.browser === "firefox"}
          aria-label="Proxy server"
          value={s.proxy}
          onChange={(e) => change({ proxy: e.target.value })}
        />
      </Row>
    </Panel>
  );
}
