// End-to-end test of the real CLI, daemon and native host without a browser,
// installed manifests, registry writes, personal profiles or desktop input.
import assert from "node:assert/strict";
import { spawn, execFile } from "node:child_process";
import { promisify } from "node:util";
import { mkdtemp, mkdir, copyFile, writeFile, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { once } from "node:events";
const root = await mkdtemp(join(tmpdir(), "compute-bridge-"));
const suffix = process.platform === "win32" ? ".exe" : "";
const bin = resolve("target/debug");
const cli = join(bin, "compute" + suffix);
const sidecar = join(root, "native-host", "bridge" + suffix);
const env = { ...process.env, COMPUTE_HOME: root, COMPUTE_LOG: "off" };
delete env.COMPUTE_TOKEN;
const hosts = new Set();
const timeout = setTimeout(() => {
  throw Error("Bridge test timeout");
}, 30000);
async function run(...args) {
  const { stdout } = await promisify(execFile)(cli, ["--json", ...args], {
    env,
    windowsHide: true,
    timeout: 10000,
  }).catch((e) => e);
  const r = JSON.parse(stdout);
  if (!r.ok) throw Error(r.error.message);
  return r.data;
}
function profile(browser, label) {
  const chromium = browser === "chrome";
  const hello = {
    version: 1,
    profile: crypto.randomUUID(),
    secret: crypto.randomUUID(),
    family: chromium ? "chromium" : "firefox",
  };
  let child, connected, resolveState, resolveConnected;
  let url = "https://example.org/";
  const start = (invitation) => {
    child = spawn(
      sidecar,
      chromium
        ? ["chrome-extension://ghicaamdfhmmcdempaeedkbklkfjeapn/"]
        : ["manifest.json", "browser@compute.rs"],
      { env, windowsHide: true, stdio: ["pipe", "pipe", "inherit"] },
    );
    const instance = child;
    hosts.add(child);
    child.on("exit", () => hosts.delete(instance));
    const send = (msg) => {
      const b = Buffer.from(JSON.stringify(msg));
      const h = Buffer.alloc(4);
      h.writeUInt32LE(b.length);
      instance.stdin.write(Buffer.concat([h, b]));
    };
    let buffer = Buffer.alloc(0);
    connected = new Promise((r) => (resolveConnected = r));
    const first = new Promise((r) => (resolveState = r));
    child.stdout.on("data", (chunk) => {
      buffer = Buffer.concat([buffer, chunk]);
      while (buffer.length >= 4 && buffer.length >= 4 + buffer.readUInt32LE()) {
        const size = buffer.readUInt32LE();
        const q = JSON.parse(buffer.subarray(4, 4 + size));
        buffer = buffer.subarray(4 + size);
        if (q.state) {
          resolveState(q);
          if (q.state === "connected") resolveConnected(q);
          continue;
        }
        const tab = {
          id: 1,
          window: 1,
          index: 0,
          active: true,
          focused: true,
          url,
          title: label,
          bounds: [0, 0, 800, 600],
          zoom: 1,
        };
        const value =
          q.op === "tabs"
            ? [
                tab,
                {
                  ...tab,
                  id: 2,
                  active: false,
                  focused: false,
                  url: "https://blocked.invalid/",
                },
              ]
            : q.op === "records"
              ? {
                  rows: [{ title: { text: q.fields.title } }],
                  truncated: false,
                }
              : label;
        send({ version: 1, id: q.id, ok: true, value });
      }
    });
    send({ ...hello, invitation });
    return first;
  };
  return {
    start,
    redirect: () => {
      url = "https://blocked.invalid/";
    },
    stop: async () => {
      const done = once(child, "exit");
      child.stdin.end();
      await done;
    },
    pair: async () => {
      const { state, code } = await start();
      assert.equal(state, "pending");
      const args = [
        "browser",
        "pair",
        "--browser",
        browser,
        "--profile",
        label,
        "--code",
        code,
      ];
      await assert.rejects(run(...args.slice(0, -1), "wrong"));
      await run(...args);
      assert.equal((await connected).profile, label);
      await assert.rejects(run(...args));
    },
  };
}
try {
  await mkdir(join(root, "native-host"));
  await copyFile(join(bin, "compute-browser-host" + suffix), sidecar);
  const configure = (access) =>
    writeFile(
      join(root, "config.toml"),
      "access='" +
        access +
        "'\nallowed_apps=['" +
        cli +
        "']\nallowed_sites=['example.org']\n[executables]\nchrome='" +
        cli +
        "'\nzen='" +
        cli +
        "'\n",
    );
  await configure("full");
  await run("daemon", "start");
  const personal = profile("chrome", "personal"),
    isolated = profile("chrome", "isolated"),
    zen = profile("zen", "work");
  const inspect = (...args) =>
    run("browser", "inspect", "--op", "title", ...args);
  await assert.rejects(inspect());
  const invite = async (browser = "chrome", name = "personal") =>
    (await run("browser", "invite", "--browser", browser, "--profile", name))
      .invitation;
  const ticket = await invite();
  assert.equal((await personal.start(ticket)).state, "connected");
  assert.equal((await inspect()).value, "personal");
  const replay = profile("chrome", "replay");
  assert.equal((await replay.start(ticket)).state, "pending");
  await replay.stop();
  const wrongFamily = profile("zen", "mismatch");
  assert.equal((await wrongFamily.start(await invite())).state, "pending");
  await wrongFamily.stop();
  assert.equal(
    (await isolated.start(await invite("chrome", "isolated"))).state,
    "connected",
  );
  await zen.pair();
  assert.equal((await inspect()).value, "isolated");
  await run("browser", "select", "--profile", "personal");
  assert.equal(
    (await inspect("--browser", "zen", "--profile", "work")).value,
    "work",
  );
  const first = await inspect();
  assert.equal(first.value, "personal");
  await personal.stop();
  await assert.rejects(inspect());
  assert.equal((await personal.start()).state, "connected");
  await assert.rejects(inspect("--target-id", first.target_id));
  assert.notEqual((await inspect()).target_id, first.target_id);
  const stale = await invite("zen");
  await configure("limited");
  const expired = profile("zen", "stale");
  assert.equal((await expired.start(stale)).state, "pending");
  await expired.stop();
  assert.equal((await inspect()).value, "personal");
  await assert.rejects(inspect("--profile", "isolated"));
  const grouped = await run(
    "browser",
    "inspect",
    "--op",
    "records",
    "--selector",
    "article",
    "--fields",
    JSON.stringify({ title: "h2" }),
  );
  assert.equal(grouped.value.rows[0].title.text, "h2");
  await assert.rejects(
    run("browser", "inspect", "--op", "records", "--selector", "article"),
  );
  await assert.rejects(run("browser", "inspect", "--script", "document.title"));
  const list = await run(
    "integration",
    "invoke",
    "--app",
    "chrome",
    "--action",
    "list_tabs",
  );
  assert.equal(list.tabs.length, 1);
  assert.equal(list.tabs[0].url, "https://example.org/");
  personal.redirect();
  await assert.rejects(inspect());
  await run("browser", "unpair", "--profile", "personal");
  await assert.rejects(inspect());
  await assert.rejects(run("call", "browser.pair"));
  console.log("Native bridge, profiles, permissions and stale targets passed.");
} finally {
  clearTimeout(timeout);
  for (const child of hosts) child.kill();
  await run("daemon", "stop").catch(() => {});
  await rm(root, {
    recursive: true,
    force: true,
    maxRetries: 15,
    retryDelay: 100,
  });
}
