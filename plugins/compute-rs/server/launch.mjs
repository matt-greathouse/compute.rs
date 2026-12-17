import { spawn } from "node:child_process";
import { createHash } from "node:crypto";
import { createReadStream, readFileSync } from "node:fs";
import { homedir } from "node:os";
import { basename, isAbsolute, join } from "node:path";

// Match compute_core::home() and directories::ProjectDirs. Never search the
// current project or PATH for a program that will receive desktop access.
function profile() {
  const { COMPUTE_HOME, APPDATA, XDG_CONFIG_HOME } = process.env;
  if (COMPUTE_HOME) return COMPUTE_HOME;
  if (process.platform === "win32") {
    return join(
      APPDATA || join(homedir(), "AppData", "Roaming"),
      "compute",
      "config",
      "v2",
    );
  }
  if (process.platform === "darwin") {
    return join(homedir(), "Library", "Application Support", "compute", "v2");
  }
  const config = isAbsolute(XDG_CONFIG_HOME || "")
    ? XDG_CONFIG_HOME
    : join(homedir(), ".config");
  return join(config, "compute", "v2");
}

async function executable(home) {
  if (!isAbsolute(home)) throw new Error("Invalid profile");
  const { path, sha256 } = JSON.parse(
    readFileSync(join(home, "desktop-cli.json"), "utf8"),
  );
  const name = process.platform === "win32" ? "compute.exe" : "compute";
  if (!isAbsolute(path) || basename(path) !== name)
    throw new Error("Invalid executable");
  const hash = createHash("sha256");
  for await (const chunk of createReadStream(path)) hash.update(chunk);
  if (hash.digest("hex") !== sha256) throw new Error("Executable changed");
  return path;
}

function failed() {
  console.error(
    "Open the updated compute.rs desktop app, save an access level in Permissions, then reconnect the plugin.",
  );
  process.exitCode = 1;
}

try {
  // A host can filter environment variables or redirect its profile. Bind
  // the CLI to the same directory that supplied its registration and grants.
  const home = profile();
  const child = spawn(await executable(home), ["server", "stdio"], {
    env: { ...process.env, COMPUTE_HOME: home },
    stdio: "inherit",
    windowsHide: true,
  });
  child.on("error", failed);
  child.on("exit", (code) => {
    process.exitCode = code ?? 1;
  });
  for (const signal of ["SIGTERM", "SIGINT"]) {
    process.once(signal, () => child.kill(signal));
  }
} catch {
  failed();
}
