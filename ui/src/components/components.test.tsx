import { it, expect } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import { Row, Toggle } from "./Controls";
import { SaveBar } from "./SaveBar";
import { Server } from "../pages/Server";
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
    <Server
      view={
        {
          s: { listen: "127.0.0.1:8080", origins: [], apps: {} },
          status: "running",
          running: true,
          restart: true,
          secret: () => null,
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
it("describes unavailable integrations and offers manual discovery", () => {
  const s = { apps: {}, disabled_apps: [] };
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
  expect(html).toContain("Not installed");
  expect(html).toContain("Locate");
  expect(html).toContain("Enable Zen");
});
