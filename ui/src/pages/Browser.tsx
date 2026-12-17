import type { View } from "../hooks/useSettingsView";
import { Panel, Row, Select } from "../components/Controls";

export function Browser({ view }: { view: View }) {
  const { s, change, catalog } = view;
  const basic = ["firefox", "zen"].includes(s.browser);
  return (
    <Panel label="Managed browser">
      <Row
        title="Browser"
        hint={
          basic
            ? "Browser controls only. Verified website workflows require managed Chromium."
            : "Use a dedicated profile for browser tools."
        }
      >
        <Select
          label="Browser"
          value={s.browser}
          options={["chrome", "chromium", "brave", "edge", "firefox", "zen"]}
          onChange={(browser) => change({ browser })}
        />
      </Row>
      <Row
        title="Website workflows"
        hint="Uses an installed Chromium browser. Each site needs its own permission in Limited Access."
      >
        <span>{catalog?.browser ?? "No compatible browser"}</span>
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
          basic
            ? "Managed inspection and proxy options require Chromium."
            : "Optional HTTP, HTTPS or SOCKS5 URL"
        }
      >
        <input
          disabled={basic}
          aria-label="Proxy server"
          value={s.proxy}
          onChange={(e) => change({ proxy: e.target.value })}
        />
      </Row>
    </Panel>
  );
}
