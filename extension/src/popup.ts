const api: typeof chrome = (globalThis as any).browser ?? chrome;
const get = (id: string) => document.getElementById(id)!;
async function refresh(action = "status") {
  const data = await api.runtime.sendMessage(action);
  const live = data.state === "connected",
    pending = data.state === "pending";
  get("state").textContent = data.state;
  get("state").dataset.live = String(live);
  get("detail").textContent = live
    ? data.profile === "isolated"
      ? "Separate browser"
      : "Connected to compute.rs"
    : pending
      ? "Finish installing"
      : data.state === "paused"
        ? "Browser control is paused"
        : "Allow browser control";
  get("manual").hidden = !pending;
  document.querySelector("code")!.textContent = data.code ?? "";
  get("hint").textContent = live
    ? data.enabled
      ? data.access === "full"
        ? "Full Access"
        : "Limited Access"
      : "Disabled in compute.rs"
    : pending
      ? "In compute.rs, choose Install again under Apps. Load the files it opens and choose Connect here."
      : data.state === "paused"
        ? "Resume when you want to use this browser again."
        : "Connect this browser to compute.rs on this computer. You can pause or disconnect at any time.";
  get("site").textContent = live ? data.site : "";
  get("connect").hidden = live;
  get("connect").textContent = data.state === "paused" ? "Resume" : "Connect";
  get("pause").hidden = !live;
  get("disconnect").hidden = !live && !pending;
}
for (const el of document.querySelectorAll("button"))
  el.addEventListener("click", () => void refresh(el.id));
void refresh();
setInterval(() => void refresh(), 1000);
