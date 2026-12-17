import type { BrowserRequest, Hello, Tab } from "./protocol.generated";
import { inspectPage } from "./inspect";
declare const __FAMILY__: string;
const api: typeof chrome = (globalThis as any).browser ?? chrome;
const host = "com.mattgreathouse.compute";
let port: chrome.runtime.Port | undefined;
let state: Record<string, unknown> = { state: "offline" };
let opening = false;
async function tabs(): Promise<Tab[]> {
  const windows = await api.windows.getAll({
    populate: true,
    windowTypes: ["normal"],
  });
  const result: Tab[] = [];
  for (const w of windows) {
    if (w.incognito || w.id === undefined) continue;
    for (const t of w.tabs ?? []) {
      if (t.incognito || t.id === undefined) continue;
      result.push({
        id: t.id,
        window: w.id,
        index: t.index,
        active: t.active,
        focused: w.focused && t.active,
        url: t.pendingUrl ? "" : (t.url || "").slice(0, 8192),
        title: t.pendingUrl ? "" : (t.title || "").slice(0, 512),
        bounds: [w.left ?? 0, w.top ?? 0, w.width ?? 0, w.height ?? 0],
        zoom: t.active ? await api.tabs.getZoom(t.id) : 1,
      });
    }
  }
  return result;
}
async function answer(q: BrowserRequest) {
  if (q.version !== 1 || state.state !== "connected" || !state.enabled)
    throw Error("Not connected");
  if (q.op === "tabs") return tabs();
  if (q.tab === null) throw Error("Missing tab");
  const before = await api.tabs.get(q.tab);
  if (
    before.incognito ||
    !before.url ||
    before.url !== q.expected_url ||
    !/^https?:/.test(before.url) ||
    before.pendingUrl
  )
    throw Error("Not a web page");
  const [result] = await api.scripting.executeScript({
    target: { tabId: q.tab, frameIds: [0] },
    func: inspectPage,
    args: [q],
  });
  const after = await api.tabs.get(q.tab);
  if (
    after.url !== before.url ||
    after.pendingUrl ||
    result?.result === undefined ||
    (q.op === "guard" && (!after.active || after.status === "loading"))
  )
    throw Error("Page changed");
  return result.result;
}
function update(next: Record<string, unknown>) {
  state = next;
  void api.action.setBadgeText({
    text:
      next.state === "connected" ? "ON" : next.state === "pending" ? "?" : "",
  });
}
async function connect(explicit = false) {
  if (opening || port) return;
  opening = true;
  try {
    const stored = await api.storage.local.get(["mode", "identity"]);
    if (stored.mode !== "connect") {
      update({ state: stored.mode || "offline" });
      return;
    }
    const hello: Hello = (stored.identity as Hello | undefined) ?? {
      version: 1,
      family: __FAMILY__,
      profile: crypto.randomUUID(),
      secret: crypto.randomUUID(),
    };
    if (!stored.identity) await api.storage.local.set({ identity: hello });
    const p = api.runtime.connectNative(host);
    port = p;
    p.onDisconnect.addListener(() => {
      void api.runtime.lastError;
      if (port !== p) return;
      port = undefined;
      update({ state: "offline" });
      void api.alarms.create("reconnect", { delayInMinutes: 1 });
    });
    p.onMessage.addListener(async (msg) => {
      if (port !== p) return;
      if (msg.state === "revoked") {
        await stop("offline");
        return;
      }
      if (msg.state === "connected" || msg.state === "pending") {
        update(msg);
        return;
      }
      const reply = { id: msg.id, version: 1 };
      try {
        const value = await answer(msg);
        if (port === p) p.postMessage({ ...reply, ok: true, value });
      } catch {
        if (port === p) p.postMessage({ ...reply, ok: false });
      }
    });
    // A desktop install creates a one-time local invitation. A service worker
    // restart, alarm or browser startup must never accept one for the user.
    let invitation: string | undefined;
    if (explicit) {
      try {
        const response = await fetch(api.runtime.getURL("connect.json"), {
          cache: "no-store",
        });
        if (response.ok) invitation = (await response.json()).invitation;
      } catch {
        /* Standalone ZIPs support the CLI code flow. */
      }
    }
    if (port === p)
      p.postMessage(invitation ? { ...hello, invitation } : hello);
  } catch {
    update({ state: "offline" });
  } finally {
    opening = false;
  }
}
async function stop(mode: string) {
  const old = port;
  port = undefined;
  update({ state: mode });
  old?.disconnect();
  await api.storage.local.set({ mode });
}
async function popup(command: string) {
  if (command === "connect") {
    await api.storage.local.set({ mode: "connect" });
    if (state.state === "pending") {
      const previous = port;
      port = undefined;
      previous?.disconnect();
    }
    await connect(true);
  }
  if (command === "pause") await stop("paused");
  if (command === "disconnect") {
    if (port && state.state === "connected")
      port.postMessage({ disconnect: true });
    await api.storage.local.remove("identity");
    await stop("offline");
  }
  const [t] = await api.tabs.query({ active: true, currentWindow: true });
  let site = "Unavailable";
  if (t?.url && !t.incognito && /^https?:/.test(t.url)) {
    const u = new URL(t.url);
    const allowed =
      state.enabled &&
      (state.access === "full" ||
        (state.access === "limited" &&
          u.protocol === "https:" &&
          !u.port &&
          !u.username &&
          !u.password &&
          Array.isArray(state.sites) &&
          state.sites.includes(u.hostname)));
    site = u.hostname + " · " + (allowed ? "Allowed" : "Blocked");
  }
  return { ...state, site };
}
api.runtime.onMessage.addListener((message, sender, respond) => {
  if (sender.url !== api.runtime.getURL("popup.html")) return;
  void popup(message).then(respond);
  return true;
});
api.runtime.onStartup.addListener(() => void connect());
api.alarms.onAlarm.addListener(() => void connect());
void connect();
