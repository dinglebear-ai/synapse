---
title: "synapse API"
created: 2026-05-22
updated: 2026-07-30
---

# synapse API

`synapse` exposes 60 typed MCP tools and equivalent CLI
commands. MCP and CLI are the primary surfaces and expose the full 59-action set.

The REST endpoint at `POST /v1/synapse` is a thin compatibility shim. It routes
only 14 of the 59 actions: `help`, `scout.nodes`, `scout.peek`, `scout.exec`,
`flux.container.list`, and the nine `flux.docker.*` subactions
(`info`, `df`, `images`, `networks`, `volumes`, `pull`, `build`, `rmi`,
`prune`). All other actions return `UnknownAction` over REST. Use MCP or CLI for
the full action set.

All surfaces call the same service layer; where an action is reachable over REST,
it produces the same result as MCP/CLI.

Browser clients can discover their effective authorization with
`GET /capabilities`. The authenticated response contains `scopes` and
`destructive_allowed`; loopback development reports both `synapse:read` and
`synapse:write`, while mounted deployments report the scopes from the validated
credential. `GET /activity` returns the bounded, server-sequenced REST/MCP event
stream and requires read scope on mounted deployments.

## MCP Tools

Discover each operation using `tools/list`. Call its name with only its
own parameters. Do not supply `action` or `subaction` to a named tool.
The old `flux` and `scout` routers are unlisted compatibility aliases.
The examples below are independent calls, one per line.

### `flux` — Docker infrastructure management

The `flux_*` family manages Docker hosts, containers, images, networks, volumes, and
Compose stacks. For operations with optional `host`, omitting it can fan out to multiple hosts. Check each operation's required fields.

#### `docker` — Docker daemon (9 subactions)

```json
{"name":"flux_docker_info","arguments":{}}
{"name":"flux_docker_df","arguments":{}}
{"name":"flux_docker_images","arguments":{}}
{"name":"flux_docker_images","arguments":{"dangling_only":true}}
{"name":"flux_docker_networks","arguments":{}}
{"name":"flux_docker_volumes","arguments":{}}
{"name":"flux_docker_pull","arguments":{"host":"myhost","image":"nginx:latest"}}
{"name":"flux_docker_build","arguments":{"host":"myhost","context":"/srv/app","tag":"myapp:dev"}}
{"name":"flux_docker_rmi","arguments":{"host":"myhost","image":"nginx:old","force":true}}
{"name":"flux_docker_prune","arguments":{"host":"myhost","prune_target":"containers","force":true}}
```

`prune_target` values: `containers`, `images`, `volumes`, `networks`,
`buildcache`, `all`.

#### `container` — Container lifecycle + inspection (14 subactions)

List and search return `count` for all matching containers observed on successful hosts. When the response budget omits matches, `truncated: true` and `returned` describe the returned prefix. `partial` and `errors` still represent host failures; completeness cannot be inferred from a partial result.

```json
{"name":"flux_container_list","arguments":{}}
{"name":"flux_container_list","arguments":{"state":"running","name_filter":"nginx"}}
{"name":"flux_container_inspect","arguments":{"container_id":"abc123"}}
{"name":"flux_container_inspect","arguments":{"container_id":"abc123","summary":true}}
{"name":"flux_container_logs","arguments":{"container_id":"abc123","lines":100}}
{"name":"flux_container_logs","arguments":{"container_id":"abc123","since":"30m","grep":"ERROR"}}
{"name":"flux_container_stats","arguments":{}}
{"name":"flux_container_top","arguments":{"container_id":"abc123"}}
{"name":"flux_container_search","arguments":{"query":"nginx"}}
{"name":"flux_container_start","arguments":{"container_id":"abc123","host":"myhost"}}
{"name":"flux_container_stop","arguments":{"container_id":"abc123","host":"myhost"}}
{"name":"flux_container_restart","arguments":{"container_id":"abc123","host":"myhost"}}
{"name":"flux_container_pause","arguments":{"container_id":"abc123","host":"myhost"}}
{"name":"flux_container_resume","arguments":{"container_id":"abc123","host":"myhost"}}
{"name":"flux_container_pull","arguments":{"container_id":"abc123","host":"myhost"}}
{"name":"flux_container_recreate","arguments":{"container_id":"abc123","host":"myhost"}}
{"name":"flux_container_exec","arguments":{"container_id":"abc123","command":["ls","-la","/var/log"],"host":"myhost"}}
```

`exec` uses execvp semantics — `command` is an argv array; index 0 is the
binary. No shell is involved. Optional `exec_user`, `exec_workdir`,
`exec_timeout_ms` (default 30000, range [1000, 300000]).

`state` values for `list`: `running`, `exited`, `paused`, `restarting`, `all`.
`stream` values for `logs`: `stdout`, `stderr`, `both`.

#### `host` — Host inspection (9 subactions)

```json
{"name":"flux_host_status","arguments":{}}
{"name":"flux_host_info","arguments":{}}
{"name":"flux_host_uptime","arguments":{}}
{"name":"flux_host_resources","arguments":{}}
{"name":"flux_host_services","arguments":{"host":"myhost"}}
{"name":"flux_host_services","arguments":{"host":"myhost","state":"running","service":"nginx"}}
{"name":"flux_host_network","arguments":{}}
{"name":"flux_host_mounts","arguments":{"host":"myhost"}}
{"name":"flux_host_ports","arguments":{"host":"myhost","protocol":"tcp","limit":50}}
{"name":"flux_host_doctor","arguments":{"host":"myhost"}}
{"name":"flux_host_doctor","arguments":{"host":"myhost","checks":"docker,containers,resources"}}
```

#### `compose` — Compose project management (10 subactions)

```json
{"name":"flux_compose_list","arguments":{"host":"myhost"}}
{"name":"flux_compose_status","arguments":{"host":"myhost","project":"mystack"}}
{"name":"flux_compose_up","arguments":{"host":"myhost","project":"mystack"}}
{"name":"flux_compose_down","arguments":{"host":"myhost","project":"mystack"}}
{"name":"flux_compose_down","arguments":{"host":"myhost","project":"mystack","remove_volumes":true,"force":true}}
{"name":"flux_compose_restart","arguments":{"host":"myhost","project":"mystack"}}
{"name":"flux_compose_recreate","arguments":{"host":"myhost","project":"mystack"}}
{"name":"flux_compose_logs","arguments":{"host":"myhost","project":"mystack","lines":200}}
{"name":"flux_compose_build","arguments":{"host":"myhost","project":"mystack"}}
{"name":"flux_compose_pull","arguments":{"host":"myhost","project":"mystack"}}
{"name":"flux_compose_refresh","arguments":{"host":"myhost"}}
```

#### `help` — Flux documentation

```json
{"name":"flux_help","arguments":{}}
{"name":"flux_help","arguments":{"topic":"container:list"}}
{"name":"flux_help","arguments":{"topic":"docker:prune","format":"json"}}
```

---

### `scout` — SSH/local host inspection

The `scout_*` family inspects hosts via SSH or local execution. Destructive ops
(`exec`, `emit`, `beam`) require `synapse:write` scope and go through the
elicitation confirmation gate.

#### `nodes` — List configured hosts

```json
{"name":"scout_nodes","arguments":{}}
```

#### `peek` — Read file/directory

```json
{"name":"scout_peek","arguments":{"host":"myhost","path":"/etc/nginx/nginx.conf"}}
{"name":"scout_peek","arguments":{"host":"myhost","path":"/var/log","tree":true,"depth":3}}
```

#### `find` — Find files by glob

```json
{"name":"scout_find","arguments":{"host":"myhost","path":"/etc","pattern":"*.conf"}}
{"name":"scout_find","arguments":{"host":"myhost","path":"/var/log","pattern":"*.log","depth":5,"limit":100}}
```

#### `ps` — List processes

```json
{"name":"scout_ps","arguments":{"host":"myhost"}}
{"name":"scout_ps","arguments":{"host":"myhost","sort":"mem","grep":"nginx","limit":20}}
```

`sort` values: `cpu`, `mem`, `pid`, `time`.

`truncated` indicates the requested row cap or incomplete transport output. `transport_truncated: true` means the remote result was truncated before filtering; only complete lines are returned, and the result is not exhaustive.

#### `df` — Disk usage

```json
{"name":"scout_df","arguments":{"host":"myhost"}}
{"name":"scout_df","arguments":{"host":"myhost","path":"/var"}}
```

#### `delta` — Compare files/content

```json
{"name":"scout_delta","arguments":{"source_host":"host1","source_path":"/etc/nginx/nginx.conf","target_host":"host2","target_path":"/etc/nginx/nginx.conf"}}
{"name":"scout_delta","arguments":{"source_host":"myhost","source_path":"/etc/hosts","content":"127.0.0.1 localhost\n"}}
```

#### `exec` — Execute allowlisted command (destructive)

```json
{"name":"scout_exec","arguments":{"host":"myhost","command":"hostname"}}
{"name":"scout_exec","arguments":{"host":"myhost","command":"tail","args":["-n","50","/var/log/syslog"]}}
```

Built-in typed commands: `cat`, `head`, `tail`, `grep`, `rg`, `ls`,
`tree`, `wc`, `uniq`, `diff`, `stat`, `file`, `du`, `df`, `pwd`,
`hostname`, `uptime`, `whoami`. `git` is explicitly excluded. Per-host custom
commands can be enabled through `execAllowlist`, but receive a zero-argument
policy until a typed argument policy is registered. Use `scout find` for file search.

#### `emit` — Multi-host execution (destructive)

```json
{"name":"scout_emit","arguments":{"targets":[{"host":"host1"},{"host":"host2"}],"command":"uptime"}}
```

#### `beam` — File transfer (destructive)

```json
{"name":"scout_beam","arguments":{"source_host":"host1","source_path":"/srv/config/nginx.conf","dest_host":"host2","dest_path":"/srv/config/nginx.conf"}}
```

Both paths must be beneath the respective host's configured `scoutReadRoots` or
`composeSearchPaths`. Sensitive paths and symlink traversal are rejected. One
transfer is capped at 64 MiB and uses the configured SSH topology rather than
ambient `scp` settings.

#### `zfs` — ZFS introspection (3 subactions)

```json
{"name":"scout_zfs_pools","arguments":{"host":"myhost"}}
{"name":"scout_zfs_pools","arguments":{"host":"myhost","pool":"tank"}}
{"name":"scout_zfs_datasets","arguments":{"host":"myhost","pool":"tank","recursive":true}}
{"name":"scout_zfs_datasets","arguments":{"host":"myhost","dataset_type":"filesystem"}}
{"name":"scout_zfs_snapshots","arguments":{"host":"myhost","dataset":"tank/data","limit":50}}
```

`dataset_type` values: `filesystem`, `volume`, `snapshot`, `bookmark`, `all`.

#### `logs` — Log retrieval (4 subactions)

```json
{"name":"scout_logs_syslog","arguments":{"host":"myhost","lines":100}}
{"name":"scout_logs_journal","arguments":{"host":"myhost","unit":"docker","priority":"err"}}
{"name":"scout_logs_journal","arguments":{"host":"myhost","since":"-1h","until":"now","lines":200}}
{"name":"scout_logs_dmesg","arguments":{"host":"myhost","grep":"error"}}
{"name":"scout_logs_auth","arguments":{"host":"myhost","lines":50}}
```

`lines` is clamped to [1, 500]; default 100. All log subactions support
`grep` (applied locally after retrieval, injection-safe).

#### `help` — Scout documentation

```json
{"name":"scout_help","arguments":{}}
{"name":"scout_help","arguments":{"topic":"zfs:pools"}}
{"name":"scout_help","arguments":{"topic":"exec","format":"json"}}
```

---

## CLI Parity

Every MCP action is also reachable from the CLI. Use the family, action and optional subaction as separate CLI arguments.

```bash
# flux docker
synapse flux docker info
synapse flux docker images
synapse flux docker pull --host myhost --image nginx:latest

# flux container
synapse flux container list
synapse flux container list --state running
synapse flux container logs --container-id abc123 --lines 100
synapse flux container exec --host myhost --container-id abc123 --command ls -la /var/log

# flux host
synapse flux host status
synapse flux host resources
synapse flux host services --host myhost

# flux compose
synapse flux compose list --host myhost
synapse flux compose status --host myhost --project mystack

# scout simple
synapse scout nodes
synapse scout peek --host myhost --path /etc/nginx/nginx.conf
synapse scout exec --host myhost --command hostname

# scout zfs
synapse scout zfs pools --host myhost
synapse scout zfs datasets --host myhost --pool tank

# scout logs
synapse scout logs syslog --host myhost
synapse scout logs journal --host myhost --unit docker --priority err
```

---

## REST Endpoint

`POST /v1/synapse`

```json
{
  "action": "flux.docker.info",
  "params": {}
}
```

REST is a thin compatibility surface. MCP and CLI are the primary supported
surfaces. Some write-scope actions are not available over REST.

---

## Security Rules

| Rule | Detail |
|---|---|
| `help` actions | Public — no auth required |
| Read actions | Require `synapse:read` scope |
| Write / destructive actions | Require `synapse:write` scope |
| `synapse:write` satisfies read | Yes — write ⊇ read |
| Command execution | Allowlist-based; no shell; execvp semantics |
| Path validation | Absolute paths only; no `..`, `~`, `$`; no local symlinks |
| Response size | Token budget enforced before returning to MCP clients |

---

## Parity Verification

`tests/parity.rs` asserts every action in
`../synapse-mcp/docs/INVENTORY.md` is covered by synapse's `OPERATION_SPECS`
and help map. Run with:

```bash
cargo test --test parity -- --nocapture
```

Expected output: `synapse-mcp parity: 61 rows parsed → 61 matched, 0 missing`

**Note:** `tests/parity.rs` silently skips when `../synapse-mcp/docs/INVENTORY.md`
is absent (the sibling repo must be checked out alongside synapse for the test to
run). CI does not currently enforce the sibling repo's presence, so the parity
guarantee may not run in practice. See `tests/parity.rs:55-72`.
