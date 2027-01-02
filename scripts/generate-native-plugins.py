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
NAMES = {"claude": "Claude Code", "codex": "Codex"}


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
        f"# Synapse for {NAMES[client]}\n\n"
        "This plugin starts Synapse on your own computer and teaches your assistant to "
        "use it. It doesn't contain Synapse itself, so "
        "[install it](https://github.com/dinglebear-ai/synapse#install-it) first. Your "
        "terminal must know the command `synapse`.\n\n"
        "It asks for no settings. Synapse finds your servers in `~/.ssh/config` and in "
        "[its own settings](https://github.com/dinglebear-ai/synapse/blob/main/docs/CONFIG.md). "
        "It can change things on them, and asks first where work can be lost.\n\n"
        "To use a Synapse that runs on another computer, take the "
        "[plugin that connects to an address]"
        "(https://github.com/dinglebear-ai/synapse/tree/main/plugins/synapse) instead.\n\n"
        "This folder is made by `scripts/generate-native-plugins.py`. Don't change it by "
        "hand.\n"
    )
