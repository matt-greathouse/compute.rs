import { it, expect, vi } from "vitest";
it("starts only on opt-in, authenticates, ignores private windows, pauses and reconnects", async () => {
  const stored: Record<string, unknown> = {};
  const onMessage = vi.fn(),
    onDisconnect = vi.fn(),
    onAlarm = vi.fn(),
    nativeMessage = vi.fn(),
    postMessage = vi.fn(),
    disconnect = vi.fn();
  const connectNative = vi.fn(() => ({
    postMessage,
    disconnect,
    onDisconnect: { addListener: onDisconnect },
    onMessage: { addListener: nativeMessage },
  }));
  const storage = {
    get: async () => stored,
    set: async (v: object) => Object.assign(stored, v),
    remove: async (k: string) => delete stored[k],
  };
  const invite = vi.fn(async () => ({
    ok: true,
    json: async () => ({ invitation: "from-desktop" }),
  }));
  vi.stubGlobal("fetch", invite);
  vi.stubGlobal("__FAMILY__", "chromium");
  vi.stubGlobal("chrome", {
    storage: { local: storage },
    runtime: {
      connectNative,
      onMessage: { addListener: onMessage },
      getURL: (s: string) => s,
      onStartup: { addListener: vi.fn() },
    },
    action: { setBadgeText: vi.fn() },
    alarms: { create: vi.fn(), onAlarm: { addListener: onAlarm } },
    windows: {
      getAll: async () => [
        {
          id: 1,
          focused: true,
          tabs: [
            { active: true, id: 4, index: 0, url: "https://example.org/" },
          ],
        },
        { id: 2, incognito: true, tabs: [{ id: 5 }] },
      ],
    },
    tabs: {
      getZoom: async () => 1,
      query: async () => [{ url: "https://example.org/" }],
    },
  });
  await import("../src/background");
  const send = onMessage.mock.calls[0][0];
  const popup = (action: string) =>
    new Promise((resolve) => send(action, { url: "popup.html" }, resolve));
  expect(connectNative).not.toHaveBeenCalled();
  expect(
    send("connect", { url: "https://example.org/" }, vi.fn()),
  ).toBeUndefined();
  await popup("connect");
  expect(postMessage).toHaveBeenCalledWith(
    expect.objectContaining({
      version: 1,
      family: "chromium",
      secret: expect.any(String),
      profile: expect.any(String),
    }),
  );
  const hello = postMessage.mock.calls[0][0];
  expect(hello.invitation).toBe("from-desktop");
  expect(stored.identity as object).not.toHaveProperty("invitation");
  expect(invite).toHaveBeenCalledTimes(1);
  const message = nativeMessage.mock.calls[0][0];
  await message({
    state: "connected",
    access: "limited",
    enabled: true,
    sites: ["example.org"],
  });
  expect(await popup("status")).toMatchObject({
    site: "example.org · Allowed",
  });
  await message({ version: 1, op: "tabs", id: "query" });
  expect(postMessage).toHaveBeenLastCalledWith(
    expect.objectContaining({
      ok: true,
      id: "query",
      value: [expect.objectContaining({ id: 4 })],
    }),
  );
  await popup("pause");
  expect(disconnect).toHaveBeenCalled();
  await popup("connect");
  expect(postMessage).toHaveBeenLastCalledWith(hello);
  // A retry may reuse the saved identity but must not claim another install.
  const reads = invite.mock.calls.length;
  postMessage.mockClear();
  onDisconnect.mock.calls.at(-1)![0]();
  onAlarm.mock.calls[0][0]();
  await vi.waitFor(() => expect(postMessage).toHaveBeenCalledOnce());
  expect(postMessage).toHaveBeenCalledWith(stored.identity);
  expect(postMessage.mock.calls[0][0]).not.toHaveProperty("invitation");
  expect(invite).toHaveBeenCalledTimes(reads);
  await popup("disconnect");
  expect(stored.identity).toBeUndefined();
});
