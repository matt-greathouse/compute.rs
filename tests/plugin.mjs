import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import {
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("../plugins/compute-rs", import.meta.url));
const manifest = JSON.parse(readFileSync(join(root, "mcp.json"), "utf8"));
const server = manifest.mcpServers["compute-rs"];
assert.equal(server.type, "stdio");
assert.equal(server.command, "node");
const expand = (value) => value.replace("${PLUGIN_ROOT}", root);
const cli = resolve(
  process.argv[2] ||
    "target/debug/compute" + (process.platform === "win32" ? ".exe" : ""),
);
const tmp = mkdtempSync(join(tmpdir(), "compute plugin "));
const home = join(tmp, "compute", "config", "v2");
mkdirSync(home, { recursive: true });
const env = { ...process.env, COMPUTE_HOME: home, COMPUTE_LOG: "off" };
// Windows hosts can pass a redirected APPDATA while the OS known folder
// still points at the real user profile. The CLI must follow the registration.
const hostEnv =
  process.platform === "win32"
    ? { ...env, COMPUTE_HOME: undefined, APPDATA: tmp }
    : env;
const options = { env, encoding: "utf8", windowsHide: true, timeout: 20000 };
const registration = join(home, "desktop-cli.json");
const config = join(home, "config.toml");
const request = (id, method, params = {}) =>
  JSON.stringify({ jsonrpc: "2.0", id, method, params });
function launch(...lines) {
  const result = spawnSync(server.command, server.args.map(expand), {
    ...options,
    env: hostEnv,
    cwd: expand(server.cwd),
    input: lines.join("\n") + "\n",
  });
  if (result.error) throw result.error;
  return result;
}

try {
  assert.equal(launch().status, 1, "missing registration");
  writeFileSync(registration, JSON.stringify({ path: cli, sha256: "stale" }));
  assert.equal(launch().status, 1, "changed executable");
  const sha256 = createHash("sha256").update(readFileSync(cli)).digest("hex");
  writeFileSync(registration, JSON.stringify({ path: cli, sha256 }));
  const fresh = launch(request(1, "tools/list"));
  assert.equal(fresh.status, 1);
  assert.equal(fresh.stdout, "");
  assert.match(fresh.stderr, /Choose Full Access or Limited Access/);
  writeFileSync(config, "access='limited'\n");
  const install = spawnSync(
    cli,
    [
      "apps",
      "install",
      join(root, "skills/write-workflow/examples/labels/app.toml"),
    ],
    options,
  );
  assert.equal(install.status, 0, install.stderr);
  const client = launch(
    request("init", "initialize", {
      protocolVersion: "2025-06-18",
      capabilities: {},
      clientInfo: { name: "test", version: "1" },
    }),
    request(undefined, "notifications/initialized"),
    "bad json",
    request(2, "tools/list"),
    request(3, "tools/call", {
      name: "labels.generate",
      arguments: { prefix: "Box", count: 2 },
    }),
    request(4, "ping"),
  );
  assert.equal(client.status, 0, client.stderr);
  const replies = client.stdout.trim().split("\n").map(JSON.parse);
  assert.deepEqual(
    replies.map((r) => r.id),
    ["init", null, 2, 3, 4],
  );
  assert.equal(replies[0].result.serverInfo.name, "compute");
  assert.equal(replies[1].error.code, -32700);
  const names = replies[2].result.tools.map((t) => t.name);
  assert(names.includes("desktop.status") && names.includes("desktop.click"));
  assert(!names.includes("desktop.wait_stable"));
  assert.equal(replies[3].result.structuredContent.text, "Box 1\nBox 2");
  assert.deepEqual(replies[4].result, {});
  const status = spawnSync(cli, ["--json", "server", "status"], options);
  assert.equal(JSON.parse(status.stdout).data.status, "stopped");
  console.log(
    "Local plugin discovery, permissions, stdio and workflow passed.",
  );
} finally {
  spawnSync(cli, ["daemon", "stop"], options);
  rmSync(tmp, { recursive: true, force: true, maxRetries: 5 });
}
