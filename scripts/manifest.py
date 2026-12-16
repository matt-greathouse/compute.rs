"""Stage a Tauri static update manifest. Publication is a separate manual action."""

import json
import tomllib
from pathlib import Path
from urllib.parse import quote

root = Path(__file__).resolve().parents[1]
dist = root / "dist"
package = tomllib.loads((root / "Cargo.toml").read_text())["workspace"]["package"]
version = package["version"]
config = json.loads((root / "crates/desktop/tauri.conf.json").read_text())
if config["version"] != version:
    raise SystemExit("The desktop and workspace version must match")
platforms = {}
for platform, suffix in {
    "windows-x86_64": ".msi",
    "darwin-aarch64": ".app.tar.gz",
    "linux-x86_64": ".AppImage",
}.items():
    artifact, = dist.glob("*" + suffix)
    signature = artifact.with_name(artifact.name + ".sig").read_text().strip()
    if not signature:
        raise SystemExit(f"Missing signature for {platform}")
    platforms[platform] = {
        "signature": signature,
        "url": f"{package['repository']}/releases/download/v{version}/{quote(artifact.name)}",
    }
(dist / "latest.json").write_text(json.dumps({"version": version, "platforms": platforms}, indent=2) + "\n")
