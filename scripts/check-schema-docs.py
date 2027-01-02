#!/usr/bin/env python3
"""Generate and verify MCP schema/action documentation drift."""

from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
SCHEMAS_RS = ROOT / "src/mcp/schemas.rs"
ACTION_RS = ROOT / "src/actions/operations.rs"
HELP_RS = ROOT / "src/mcp/help.rs"
PROMPTS_RS = ROOT / "src/mcp/prompts.rs"
RESOURCES_RS = ROOT / "src/mcp/resources.rs"
README = ROOT / "README.md"
SKILL = ROOT / "plugins/synapse/skills/synapse/SKILL.md"
DOC = ROOT / "docs/MCP_SCHEMA.md"

FLUX_ACTIONS = {"help", "docker", "container", "host", "compose"}
SCOUT_ACTIONS = {
    "help",
    "nodes",
    "peek",
    "find",
    "ps",
    "df",
    "delta",
    "exec",
    "emit",
    "beam",
    "zfs",
    "logs",
}


def read(path: Path) -> str:
    return path.read_text(encoding="utf-8")


def extract_actions() -> list[str]:
    text = read(ACTION_RS)
    actions: list[str] = []
    for action in re.findall(r'operation!\(\s*"[^"]+"\s*,\s*\w+\s*,\s*"([^"]+)"', text):
        if action not in actions:
            actions.append(action)
    return actions


def extract_scope_for_actions() -> dict[str, str]:
    text = read(ACTION_RS)
    scopes: dict[str, str] = {}
    pattern = re.compile(
        r'operation!\(\s*"[^"]+"\s*,\s*\w+\s*,\s*"([^"]+)"\s*,\s*'
        r'(?:None|Some\("[^"]+"\))\s*,\s*(None|Some\((?:READ_SCOPE|WRITE_SCOPE)\))',
        re.S,
    )
    for name, scope_expr in pattern.findall(text):
        if scope_expr == "None":
            scope = "public"
        elif scope_expr == "Some(READ_SCOPE)":
            scope = "`synapse:read`"
        elif scope_expr == "Some(WRITE_SCOPE)":
            scope = "`synapse:write`"
        else:
            scope = "`synapse:__deny__`"
        current = scopes.get(name)
        if current is None or scope in {"public", "`synapse:read`"}:
            scopes[name] = scope
    return scopes


def action_description(action: str) -> str:
    descriptions = {
        "help": "Return the in-tool action reference. Public; no scope required.",
        "docker": "Docker daemon and image operations.",
        "container": "Container read and lifecycle operations.",
        "host": "Host status, resource, service, network, mount, port, and doctor operations.",
        "compose": "Docker Compose project operations.",
        "nodes": "List configured hosts.",
        "peek": "Read a file or directory listing.",
        "find": "Find files by glob.",
        "ps": "List processes.",
        "df": "Report disk usage.",
        "delta": "Compare files or inline content.",
        "exec": "Run an allowlisted command.",
        "emit": "Run an allowlisted command across multiple targets.",
        "beam": "Transfer a file between hosts.",
        "zfs": "Read ZFS pools, datasets, and snapshots.",
        "logs": "Read syslog, journal, dmesg, and auth logs.",
    }
    return descriptions.get(action, "TEMPLATE: document this action.")


def action_tools(action: str) -> list[str]:
    tools: list[str] = []
    if action in FLUX_ACTIONS:
        tools.append("flux")
    if action in SCOUT_ACTIONS:
        tools.append("scout")
    return tools


def render() -> str:
    actions = extract_actions()
    scopes = extract_scope_for_actions()
    lines = [
        "---",
        'title: "synapse MCP Schema Contract"',
        "created: 2026-08-01",
        "updated: 2026-08-01",
        "---",
        "",
        "# synapse MCP Schema Contract",
        "",
        "Each operation has a typed MCP tool. The legacy routers remain callable but are not listed.",
        "",
        "## Advertised tools",
        "",
        *[f"- `{name.replace('.', '_')}`" for name in re.findall(r'operation!\(\s*"(flux\.[^"]+|scout\.[^"]+)"', read(ACTION_RS))],
        "- `flux_help`",
        "- `scout_help`",
        "",
        "Run:",
        "",
        "```bash",
        "python3 scripts/check-schema-docs.py --write",
        "python3 scripts/check-schema-docs.py --check",
        "```",
        "",
        "## Compatibility routers",
        "",
        "| Tool | Dispatch parameter | Purpose |",
        "|---|---|---|",
        "| `flux` | `action` | Docker, container, host, and compose operations |",
        "| `scout` | `action` | SSH/local filesystem, process, ZFS, log, and command operations |",
        "",
        "## Actions",
        "",
        "| Tool | Action | Scope | Description |",
        "|---|---|---|---|",
    ]
    for action in actions:
        scope = scopes[action]
        for tool in action_tools(action):
            lines.append(f"| `{tool}` | `{action}` | {scope} | {action_description(action)} |")
    lines.extend(
        [
            "",
            "## Drift Rules",
            "",
            "- `OPERATION_SPECS` in `src/actions/operations.rs` is the canonical operation, scope, transport, destructiveness, and required-parameter list.",
            "- `src/mcp/schemas.rs` defines the compatibility `flux` and `scout` tool schemas.",
            "- All MCP tool schemas must reject unknown top-level parameters.",
            "- `help` is intentionally public and must have no required scope.",
            "- `README.md`, `docs/API.md`, and `plugins/synapse/skills/synapse/SKILL.md` must mention every shipped action.",
            "- `src/mcp/resources.rs` owns stable resources and must keep `synapse://schema/flux` and `synapse://schema/scout` wired to `tool_definitions()`.",
            "- `src/mcp/prompts.rs` owns stable prompts and must keep `quick_start` covered by prompt tests.",
            "",
            "## Resources",
            "",
            "| URI | Source | Contract |",
            "|---|---|---|",
            "| `synapse://schema/flux` | `src/mcp/resources.rs` | Returns the `flux` schema from `tool_definitions()` as `application/json`. |",
            "| `synapse://schema/scout` | `src/mcp/resources.rs` | Returns the `scout` schema from `tool_definitions()` as `application/json`. |",
            "| `synapse://files` | `src/mcp/files.rs` | The folder of servers, for the files extension below. Needs `synapse:read`. |",
            "",
            "### Files",
            "",
            "Synapse offers files through the draft MCP extension",
            "[`io.modelcontextprotocol/resource-operations`](https://github.com/modelcontextprotocol/experimental-ext-filesystems), read only:",
            "",
            "- `synapse://files/<server>/<path>` is a file or folder, with each part of the path",
            "  percent-encoded. Folders have the type `inode/directory`.",
            "- `resources/directory/read` lists a folder, at most 500 things at a time, with a cursor for more.",
            "- `resources/stat` says what a file or folder is, with its revision.",
            "- `resources/read` gives a file of up to 7 MiB.",
            "- `resources/write` and `resources/delete` are refused.",
            "- A list that leaves something out says so in `_meta[\"ai.dinglebear/note\"]`, in words for a person. A folder that stands for a",
            "  whole server has `\"ai.dinglebear/kind\": \"server\"` in its `_meta`.",
            "",
            "Only the folders in `scoutReadRoots` are there. [Security](SECURITY.md#files) says what is refused.",
            "",
            "## Prompts",
            "",
            "| Prompt | Source | Contract |",
            "|---|---|---|",
            "| `quick_start` | `src/mcp/prompts.rs` | Guides a client to call `scout_nodes` and `flux_host_status`. |",
            "",
            "## Input Validation",
            "",
            "- Only legacy routers accept `action` and `subaction`. Named tools reject both.",
            "- Unknown top-level parameters are rejected by the schema.",
            "- Destructive operations require `synapse:write` and a service-layer confirmation gate.",
            "",
        ]
    )
    return "\n".join(lines)


def check_mentions(actions: list[str]) -> list[str]:
    failures: list[str] = []
    surfaces = {
        "README.md": read(README),
        "plugins/synapse/skills/synapse/SKILL.md": read(SKILL),
        "src/mcp/help.rs": read(HELP_RS),
    }
    for label, text in surfaces.items():
        for action in actions:
            if action not in text:
                failures.append(f"{label} does not mention action `{action}`")
    return failures


def check_scope(actions: list[str]) -> list[str]:
    failures: list[str] = []
    scopes = extract_scope_for_actions()
    if set(scopes) != set(actions):
        failures.append("OPERATION_SPECS action names and scope entries are out of sync")
    if scopes.get("help") != "public":
        failures.append("help must be public")
    for action in set(actions) - {"help"}:
        if scopes.get(action) == "public":
            failures.append(f"action `{action}` must declare a required scope")
    schema_text = read(SCHEMAS_RS)
    if '"name": "flux"' not in schema_text or '"name": "scout"' not in schema_text:
        failures.append("src/mcp/schemas.rs must expose flux and scout tool schemas")
    if schema_text.count('"additionalProperties": false') < 2:
        failures.append("src/mcp/schemas.rs must reject unknown top-level properties for both tools")
    resources_text = read(RESOURCES_RS)
    if (
        "synapse://schema/flux" not in resources_text
        or "synapse://schema/scout" not in resources_text
        or "tool_definitions()" not in resources_text
    ):
        failures.append("src/mcp/resources.rs must expose flux and scout schema resources from tool_definitions()")
    prompts_text = read(PROMPTS_RS)
    if "quick_start" not in prompts_text:
        failures.append("src/mcp/prompts.rs must expose quick_start prompt")
    return failures


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write", action="store_true", help="Rewrite docs/MCP_SCHEMA.md.")
    parser.add_argument("--check", action="store_true", help="Fail if docs or action surfaces drift.")
    args = parser.parse_args()
    if not args.write and not args.check:
        args.check = True

    rendered = render()
    if args.write:
        DOC.write_text(rendered, encoding="utf-8")
        print(f"wrote {DOC.relative_to(ROOT)}")

    failures: list[str] = []
    if args.check:
        if not DOC.exists():
            failures.append("docs/MCP_SCHEMA.md is missing; run --write")
        elif read(DOC) != rendered:
            failures.append("docs/MCP_SCHEMA.md is stale; run --write")
        actions = extract_actions()
        failures.extend(check_mentions(actions))
        failures.extend(check_scope(actions))

    if failures:
        for failure in failures:
            print(f"FAIL: {failure}", file=sys.stderr)
        return 1
    if args.check:
        print("schema docs are current")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
