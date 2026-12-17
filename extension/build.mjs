import { build } from "vite";
import { readFile, writeFile, cp, mkdir } from "node:fs/promises";
import { createHash } from "node:crypto";
for (const family of ["chromium", "firefox"]) {
  const outDir = "dist/" + family;
  const spec = JSON.parse(
    await readFile("manifests/" + family + ".json", "utf8"),
  );
  if (spec.key) {
    const id = createHash("sha256")
      .update(Buffer.from(spec.key, "base64"))
      .digest("hex")
      .slice(0, 32)
      .replace(/./g, (s) => String.fromCharCode(97 + parseInt(s, 16)));
    if (id !== "ghicaamdfhmmcdempaeedkbklkfjeapn")
      throw Error("Native host extension ID mismatch");
  }
  const icons = { 32: "32x32.png", 64: "64x64.png", 128: "128x128.png" };
  const manifest = {
    icons,
    manifest_version: 3,
    name: "compute.rs",
    version: "0.3.0",
    description: "Connect this profile to your local compute.rs desktop.",
    permissions: ["storage", "nativeMessaging", "tabs", "scripting", "alarms"],
    host_permissions: ["http://*/*", "https://*/*"],
    action: {
      default_icon: icons,
      default_popup: "popup.html",
      default_title: "compute.rs",
    },
    ...spec,
  };
  await mkdir(outDir, { recursive: true });
  for (const entry of ["background", "popup"])
    await build({
      configFile: false,
      define: { __FAMILY__: JSON.stringify(family) },
      build: {
        outDir,
        emptyOutDir: entry === "background",
        minify: false,
        target: "es2022",
        lib: {
          entry: "src/" + entry + ".ts",
          formats: ["iife"],
          name: "Compute",
          fileName: () => entry + ".js",
        },
      },
    });
  await writeFile(outDir + "/manifest.json", JSON.stringify(manifest, null, 2));
  await cp("src/popup.html", outDir + "/popup.html");
  await writeFile(outDir + "/connect.json", "{}");
  for (const icon of Object.values(icons))
    await cp("../crates/desktop/icons/" + icon, outDir + "/" + icon);
}
