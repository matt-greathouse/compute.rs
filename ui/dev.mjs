import { createServer } from "vite";
import { spawn, execFileSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { delimiter, join } from "node:path";
import { homedir } from "node:os";
import { once } from "node:events";

// IDEs can find Rust through their toolchain settings without passing it on PATH.
const cargoHome = process.env.CARGO_HOME || join(homedir(), ".cargo");
process.env.PATH = [process.env.PATH, join(cargoHome, "bin")]
  .filter(Boolean)
  .join(delimiter);

const { target_directory } = JSON.parse(
  execFileSync("cargo", ["metadata", "--no-deps", "--format-version", "1"], {
    encoding: "utf8",
  }),
);
const server = await createServer({
  root: fileURLToPath(new URL(".", import.meta.url)),
  server: { host: "localhost", port: 5173, strictPort: true },
});
await server.listen();
try {
  const exe =
    process.platform === "win32" ? "compute-desktop.exe" : "compute-desktop";
  const app = spawn(join(target_directory, "debug", exe), { stdio: "inherit" });
  process.once("SIGINT", () => app.kill());
  const [code] = await once(app, "exit");
  process.exitCode = code ?? 1;
} finally {
  await server.close();
}
