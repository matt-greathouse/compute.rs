import { it, expect } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import { Row, Toggle } from "./Controls";
import { SaveBar } from "./SaveBar";
import { Connections, Guides } from "../pages/Connections";
import { General } from "../pages/General";
import { Sidebar } from "./Sidebar";
import type { View } from "../hooks/useSettingsView";
it("renders accessible searchable preferences", () => {
  const html = renderToStaticMarkup(
    <Row title="Startup">
      <Toggle label="Open at login" value={true} onChange={() => {}} />
    </Row>,
  );
  expect(html).toContain('data-setting="Startup"');
  expect(html).toContain('aria-checked="true"');
});
it("offers undo and blocks invalid drafts", () => {
  const html = renderToStaticMarkup(
    <SaveBar
      view={
        {
          dirty: true,
          undo: { theme: "dark" },
          problem: "Invalid endpoint",
        } as View
      }
    />,
  );
  expect(html).toContain("Invalid endpoint");
  expect(html).toContain("Undo");
  expect(html).toContain("Discard");
  expect(html).toContain("disabled");
});
it("shows readiness and restart instructions", () => {
  const html = renderToStaticMarkup(
    <Connections
      view={
        {
          s: { listen: "127.0.0.1:8080", origins: [], apps: {} },
          saved: { listen: "127.0.0.1:8080", access: "limited" },
          status: "running",
          running: true,
          restart: true,
          token: "keep",
        } as unknown as View
      }
    />,
  );
  expect(html).toContain("Server running");
  expect(html).toContain("Restart to apply");
});

import { Access } from "./Access";
import { Apps } from "../pages/Apps";
it("prompts for setup without preselecting Full Access", () => {
  const s = { access: "unconfigured", allowed_sites: [], allowed_apps: [] };
  const html = renderToStaticMarkup(
    <Access view={{ s, saved: s, inventory: [] } as unknown as View} />,
  );
  expect(html).toContain("Choose an access level");
  expect(html).not.toContain('aria-pressed="true"');
});
it("separates browser and website permissions", () => {
  const s = {
    access: "limited",
    allowed_sites: ["allowed.example"],
    allowed_apps: ["/bin/zen"],
  };
  const html = renderToStaticMarkup(
    <Access view={{ s, saved: s, inventory: [] } as unknown as View} />,
  );
  expect(html).toContain("Browser access covers browser controls only");
  expect(html).toContain("allowed.example");
  expect(html).toContain("/bin/zen");
});
it("hides uninstalled apps and offers manual discovery", () => {
  const s = { apps: {}, disabled_apps: [], executables: {} };
  const catalog = {
    apps: {
      zen: {
        kind: "browser",
        title: "Zen",
        id: "zen",
        reason: "Not installed",
        capabilities: ["launch"],
        hosts: [],
      },
    },
  };
  const html = renderToStaticMarkup(
    <Apps view={{ s, catalog } as unknown as View} />,
  );

  expect(html).not.toContain("Zen");
  expect(html).toContain("Add app");
});
it("offers token instructions only for authenticated assistants", () => {
  for (const authenticated of [true, false]) {
    const html = renderToStaticMarkup(
      <Guides url="http://127.0.0.1:2345/mcp" authenticated={authenticated} />,
    );
    expect(html.includes("COMPUTE_MCP_TOKEN")).toBe(authenticated);
    expect(html).toContain("Secure MCP Tunnel");
    expect(html).toContain("2345/mcp");
  }
});
it("shows retention only for active full access recording and hides unsigned updates", () => {
  for (const access of ["full", "limited"]) {
    for (const recording of [false, true]) {
      const html = renderToStaticMarkup(
        <General
          view={
            {
              info: { version: "test", updates: false },
              s: { theme: "light", access, recording, retention_days: 14 },
            } as unknown as View
          }
        />,
      );
      expect(html.includes("Retention in days")).toBe(
        access === "full" && recording,
      );
      expect(html).not.toContain("Check for updates");
    }
  }
});
it("offers conflict recovery without silently discarding edits", () => {
  const html = renderToStaticMarkup(
    <SaveBar view={{ conflict: true, dirty: true } as View} />,
  );
  expect(html).toContain("Reload");
  expect(html).toContain("disabled");
});
it("keeps navigation compact with a current page and live server status", () => {
  const html = renderToStaticMarkup(
    <Sidebar view={{ tab: "General", status: "running" } as View} />,
  );
  expect(html).toContain('aria-current="page"');
  expect(html).toContain("Server running");
  expect(html).not.toMatch(/Search settings|Providers|Models|Active profile/);
});
it("disambiguates duplicate application names", () => {
  const s = {
    access: "limited",
    allowed_apps: ["/one/editor", "/two/editor"],
    allowed_sites: [],
  };
  const html = renderToStaticMarkup(
    <Access view={{ s, saved: s } as unknown as View} />,
  );
  expect(html).toContain("<small>/one/editor</small>");
  expect(html).toContain("<small>/two/editor</small>");
});
