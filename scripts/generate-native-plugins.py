#!/usr/bin/env python3
"""Generate native, local-only Agent Plugin packs; retain legacy remote config."""
from pathlib import Path
import json
import shutil

base = Path(__file__).resolve().parent.parent
root = base / "plugins/synapse"
manifest = {
    "name": "synapse",
    "description": "Synapse infrastructure administration skills and MCP integration.",
    "repository": "https://github.com/dinglebear-ai/synapse",
    "author": {"name": "dinglebear-ai"},
    "license": "AGPL-3.0-only",
}
mcp = {"mcpServers": {"synapse": {
    "type": "stdio", "command": "synapse", "args": ["mcp"],
}}}
def write(path, value):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value, indent=2) + "\n")

for client, hidden in (("claude", ".claude"), ("codex", ".agents")):
    pack = root / client
    write(pack / "plugin.json", {"$schema": "https://agent-plugins.org/schemas/1.0.0/plugin.schema.json", **manifest})
    write(pack / "mcp.json", {"$schema": "https://agent-plugins.org/schemas/1.0.0/mcp.schema.json", **mcp})
    native_manifest = {**manifest, "skills": "./skills", "mcpServers": "./.mcp.json"}
    if client == "claude":
        native_manifest["$schema"] = "https://json.schemastore.org/claude-code-plugin-manifest.json"
    write(pack / f".{client}-plugin/plugin.json", native_manifest)
    write(pack / ".mcp.json", mcp)
    for dest in (pack / "skills/synapse", pack / hidden / "skills/synapse"):
        shutil.copytree(root / "skills/synapse", dest, dirs_exist_ok=True)
    shutil.copyfile(base / "LICENSE", pack / "LICENSE")
    (pack / "README.md").write_text(
        f"# Synapse for {client}\n\n"
        "Self-contained Agent Plugin for local stdio using an existing native "
        "Synapse binary on PATH. Install the platform-appropriate binary and "
        "configure its existing appdata before loading this plugin. "
        "No hooks, monitors, secrets or automatic setup are bundled in this pack. "
        "For a configured remote Synapse server, use the legacy remote plugin "
        "or configure the HTTP connector explicitly in the client. Do not replace "
        "a remote server connection with local stdio without choosing that change.\n\n"
        "Generated from plugins/synapse/skills using scripts/generate-native-plugins.py.\n"
    )
