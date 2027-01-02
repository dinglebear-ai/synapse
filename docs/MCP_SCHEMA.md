---
title: "synapse MCP Schema Contract"
created: 2026-08-01
updated: 2026-08-01
---

# synapse MCP Schema Contract

Each operation has a typed MCP tool. The legacy routers remain callable but are not listed.

## Advertised tools

- `flux_docker_info`
- `flux_docker_df`
- `flux_docker_images`
- `flux_docker_networks`
- `flux_docker_volumes`
- `flux_docker_pull`
- `flux_docker_build`
- `flux_docker_rmi`
- `flux_docker_prune`
- `flux_container_list`
- `flux_container_inspect`
- `flux_container_logs`
- `flux_container_stats`
- `flux_container_top`
- `flux_container_search`
- `flux_container_start`
- `flux_container_stop`
- `flux_container_restart`
- `flux_container_pause`
- `flux_container_resume`
- `flux_container_pull`
- `flux_container_recreate`
- `flux_container_exec`
- `flux_host_status`
- `flux_host_info`
- `flux_host_uptime`
- `flux_host_resources`
- `flux_host_services`
- `flux_host_network`
- `flux_host_mounts`
- `flux_host_ports`
- `flux_host_doctor`
- `flux_compose_list`
- `flux_compose_status`
- `flux_compose_up`
- `flux_compose_down`
- `flux_compose_restart`
- `flux_compose_recreate`
- `flux_compose_logs`
- `flux_compose_build`
- `flux_compose_pull`
- `flux_compose_refresh`
- `scout_nodes`
- `scout_peek`
- `scout_find`
- `scout_ps`
- `scout_df`
- `scout_delta`
- `scout_exec`
- `scout_emit`
- `scout_beam`
- `scout_zfs_pools`
- `scout_zfs_datasets`
- `scout_zfs_snapshots`
- `scout_logs_syslog`
- `scout_logs_journal`
- `scout_logs_dmesg`
- `scout_logs_auth`
- `flux_help`
- `scout_help`

Run:

```bash
python3 scripts/check-schema-docs.py --write
python3 scripts/check-schema-docs.py --check
```

## Compatibility routers

| Tool | Dispatch parameter | Purpose |
|---|---|---|
| `flux` | `action` | Docker, container, host, and compose operations |
| `scout` | `action` | SSH/local filesystem, process, ZFS, log, and command operations |

## Actions

| Tool | Action | Scope | Description |
|---|---|---|---|
| `flux` | `help` | public | Return the in-tool action reference. Public; no scope required. |
| `scout` | `help` | public | Return the in-tool action reference. Public; no scope required. |
| `flux` | `docker` | `synapse:read` | Docker daemon and image operations. |
| `flux` | `container` | `synapse:read` | Container read and lifecycle operations. |
| `flux` | `host` | `synapse:read` | Host status, resource, service, network, mount, port, and doctor operations. |
| `flux` | `compose` | `synapse:read` | Docker Compose project operations. |
| `scout` | `nodes` | `synapse:read` | List configured hosts. |
| `scout` | `peek` | `synapse:read` | Read a file or directory listing. |
| `scout` | `find` | `synapse:read` | Find files by glob. |
| `scout` | `ps` | `synapse:read` | List processes. |
| `scout` | `df` | `synapse:read` | Report disk usage. |
| `scout` | `delta` | `synapse:read` | Compare files or inline content. |
| `scout` | `exec` | `synapse:write` | Run an allowlisted command. |
| `scout` | `emit` | `synapse:write` | Run an allowlisted command across multiple targets. |
| `scout` | `beam` | `synapse:write` | Transfer a file between hosts. |
| `scout` | `zfs` | `synapse:read` | Read ZFS pools, datasets, and snapshots. |
| `scout` | `logs` | `synapse:read` | Read syslog, journal, dmesg, and auth logs. |

## Drift Rules

- `OPERATION_SPECS` in `src/actions/operations.rs` is the canonical operation, scope, transport, destructiveness, and required-parameter list.
- `src/mcp/schemas.rs` defines the compatibility `flux` and `scout` tool schemas.
- All MCP tool schemas must reject unknown top-level parameters.
- `help` is intentionally public and must have no required scope.
- `README.md`, `docs/API.md`, and `plugins/synapse/skills/synapse/SKILL.md` must mention every shipped action.
- `src/mcp/resources.rs` owns stable resources and must keep `synapse://schema/flux` and `synapse://schema/scout` wired to `tool_definitions()`.
- `src/mcp/prompts.rs` owns stable prompts and must keep `quick_start` covered by prompt tests.

## Resources

| URI | Source | Contract |
|---|---|---|
| `synapse://schema/flux` | `src/mcp/resources.rs` | Returns the `flux` schema from `tool_definitions()` as `application/json`. |
| `synapse://schema/scout` | `src/mcp/resources.rs` | Returns the `scout` schema from `tool_definitions()` as `application/json`. |
| `synapse://files` | `src/mcp/files.rs` | The folder of servers, for the files extension below. Needs `synapse:read`. |

### Files

Synapse offers files through the draft MCP extension
[`io.modelcontextprotocol/resource-operations`](https://github.com/modelcontextprotocol/experimental-ext-filesystems), read only:

- `synapse://files/<server>/<path>` is a file or folder, with each part of the path
  percent-encoded. Folders have the type `inode/directory`.
- `resources/directory/read` lists a folder, at most 500 things at a time, with a cursor for more.
- `resources/stat` says what a file or folder is, with its revision.
- `resources/read` gives a file of up to 7 MiB.
- `resources/write` and `resources/delete` are refused.
- A list that leaves something out says so in `_meta["ai.dinglebear/note"]`, in words for a person. A folder that stands for a
  whole server has `"ai.dinglebear/kind": "server"` in its `_meta`.

Only the folders in `scoutReadRoots` are there. [Security](SECURITY.md#files) says what is refused.

## Prompts

| Prompt | Source | Contract |
|---|---|---|
| `quick_start` | `src/mcp/prompts.rs` | Guides a client to call `scout_nodes` and `flux_host_status`. |

## Input Validation

- Only legacy routers accept `action` and `subaction`. Named tools reject both.
- Unknown top-level parameters are rejected by the schema.
- Destructive operations require `synapse:write` and a service-layer confirmation gate.
