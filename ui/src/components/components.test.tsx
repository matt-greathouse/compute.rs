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
