---
title: "Every tool"
created: 2026-05-22
updated: 2027-01-02
---

# Every tool

Synapse can do 59 things. Your AI app sees them as 60 tools, because `flux` and `scout` each
have their own help. The command line can do the same 59.

Release 1.0.0 shows 2 tools, `flux` and `scout`, instead. There, pass the rest of the name as
`action` and `subaction`, next to the arguments below:

```json
{"name":"flux","arguments":{"action":"container","subaction":"list","state":"running"}}
```

Newer versions still answer calls like that, but no longer list these 2 tools. With the
separate tools, leave `action` and `subaction` out.

Each line below is a call of its own. Tools marked *asks first* show a question in your app
before they do something, and refuse if the app can't show it.

**Which server?** `host` is the name of a server from `scout_nodes`. Where you may leave it
out, Synapse asks all your servers at once.

**What comes back?** Text that is easy to read. For JSON, add `"response_format":"json"`.

## Docker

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

`build`, `rmi` and `prune` *ask first*. `rmi` and `prune` also need `force`. `build` takes a
`dockerfile` and `no_cache` too.

`prune_target` is what to clean up: `containers`, `images`, `volumes`, `networks`,
`buildcache` or `all`. `containers` deletes every stopped one, `images` those
without a name, and the others what nothing uses. With `volumes`, data is lost. This is for the whole server, not for one project.

## Containers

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

- `stop`, `recreate` and `exec` *ask first*.
- `container_id` can be the ID or the name.
- `state` is `running`, `exited`, `paused`, `restarting` or `all`.
- `logs` also takes `until`, and `stream`: `stdout`, `stderr` or `both`.
- `recreate` downloads the newest image first, unless you pass `"pull":false`.
- `exec` runs the command as it is, without a shell. The first item of `command` is the
  program. You can add `exec_user`, `exec_workdir` and `exec_timeout_ms`, from 1,000 to
  300,000. The default is 30,000.

`list` and `search` give a `count` of everything they found. If the answer got too long, the
labels are left out first, and it has `labels_omitted: true`. If it is still too long, it has
`truncated: true`, and `returned` says how many are in it. `partial` and `errors` say that
a server didn't answer, so the list isn't complete.

## The server itself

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

`protocol` is `tcp` or `udp`. `ports` also takes `offset`, to get the next part of a long list.

## Compose projects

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

- `down`, `restart` and `recreate` *ask first*.
- `down` with `remove_volumes` deletes the project's data, and also needs `force`.
- `status`, `logs`, `build` and `pull` take a `service`, to work on one part of the project.
- `refresh` looks for your projects again, after you added or moved one.

## Help for flux

```json
{"name":"flux_help","arguments":{}}
{"name":"flux_help","arguments":{"topic":"container:list"}}
{"name":"flux_help","arguments":{"topic":"docker:prune","format":"json"}}
```

## Files and programs

`nodes` shows the servers that Synapse knows:

```json
{"name":"scout_nodes","arguments":{}}
```

`peek` reads a file or lists a folder:

```json
{"name":"scout_peek","arguments":{"host":"myhost","path":"/etc/nginx/nginx.conf"}}
{"name":"scout_peek","arguments":{"host":"myhost","path":"/var/log","tree":true,"depth":3}}
```

`find` looks for files by name. `*` stands for anything:

```json
{"name":"scout_find","arguments":{"host":"myhost","path":"/etc","pattern":"*.conf"}}
{"name":"scout_find","arguments":{"host":"myhost","path":"/var/log","pattern":"*.log","depth":5,"limit":100}}
```

`ps` shows the programs that are running. `sort` is `cpu`, `mem`, `pid` or `time`:

```json
{"name":"scout_ps","arguments":{"host":"myhost"}}
{"name":"scout_ps","arguments":{"host":"myhost","sort":"mem","grep":"nginx","limit":20}}
```

`truncated` says that there are more. `transport_truncated: true` says that the list was cut
off before Synapse filtered it, so something may be missing.

`df` shows how full the disks are:

```json
{"name":"scout_df","arguments":{"host":"myhost"}}
{"name":"scout_df","arguments":{"host":"myhost","path":"/var"}}
```

`delta` compares a file with one on another server, or with a text:

```json
{"name":"scout_delta","arguments":{"source_host":"host1","source_path":"/etc/nginx/nginx.conf","target_host":"host2","target_path":"/etc/nginx/nginx.conf"}}
{"name":"scout_delta","arguments":{"source_host":"myhost","source_path":"/etc/hosts","content":"127.0.0.1 localhost\n"}}
```

Synapse only reads files in the folders you allow. [Add your
servers](../README.md#add-your-servers) says how.

## Run a command

`exec` *asks first*. It runs one command on one server:

```json
{"name":"scout_exec","arguments":{"host":"myhost","command":"hostname"}}
{"name":"scout_exec","arguments":{"host":"myhost","command":"tail","args":["-n","50","/var/log/syslog"]}}
```

`emit` *asks first*. It runs the same command on several:

```json
{"name":"scout_emit","arguments":{"targets":[{"host":"host1"},{"host":"host2"}],"command":"uptime"}}
```

Both only know these commands: `cat`, `head`, `tail`, `grep`, `rg`, `ls`, `tree`, `wc`,
`uniq`, `diff`, `stat`, `file`, `du`, `df`, `pwd`, `hostname`, `uptime` and `whoami`. Put
options in `args`. There is no shell, and no `git`. To look for files, use `find` above.

You can allow more commands for a server with `execAllowlist`. Those run without any
arguments. `timeout_secs` says how long a command may take.

## Copy a file

`beam` *asks first*. It copies one file, up to 64 MiB, from one server to another:

```json
{"name":"scout_beam","arguments":{"source_host":"host1","source_path":"/srv/config/nginx.conf","dest_host":"host2","dest_path":"/srv/config/nginx.conf"}}
```

Both places must be in `scoutReadRoots` or `composeSearchPaths` of their server. Keys, `.env`
files and links to other places are refused.

## ZFS

```json
{"name":"scout_zfs_pools","arguments":{"host":"myhost"}}
{"name":"scout_zfs_pools","arguments":{"host":"myhost","pool":"tank"}}
{"name":"scout_zfs_datasets","arguments":{"host":"myhost","pool":"tank","recursive":true}}
{"name":"scout_zfs_datasets","arguments":{"host":"myhost","dataset_type":"filesystem"}}
{"name":"scout_zfs_snapshots","arguments":{"host":"myhost","dataset":"tank/data","limit":50}}
```

`dataset_type` is `filesystem`, `volume`, `snapshot`, `bookmark` or `all`.

## Logs

```json
{"name":"scout_logs_syslog","arguments":{"host":"myhost","lines":100}}
{"name":"scout_logs_journal","arguments":{"host":"myhost","unit":"docker","priority":"err"}}
{"name":"scout_logs_journal","arguments":{"host":"myhost","since":"-1h","until":"now","lines":200}}
{"name":"scout_logs_dmesg","arguments":{"host":"myhost","grep":"error"}}
{"name":"scout_logs_auth","arguments":{"host":"myhost","lines":50}}
```

You get 100 lines, unless you ask for another number with `lines`, from 1 to 500. All four
take `grep`, which keeps the lines with that text. `syslog` reads `/var/log/syslog` or
`/var/log/messages`, and `auth` reads `/var/log/auth.log` or `/var/log/secure`.

## Help for scout

```json
{"name":"scout_help","arguments":{}}
{"name":"scout_help","arguments":{"topic":"zfs:pools"}}
{"name":"scout_help","arguments":{"topic":"exec","format":"json"}}
```

## On the command line

Write the parts of the name as separate words, and the arguments as options, with `-` for
each `_`:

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

Here, a change shows a warning and then happens. Nothing asks first.

## For scripts, without MCP

`POST /v1/synapse` takes a call as plain JSON:

```bash
curl -s http://127.0.0.1:40080/v1/synapse \
  -H "Content-Type: application/json" \
  -d '{"action":"flux.docker.info","params":{"host":"local"}}'
```

It knows 14 of the 59 actions: `help`, `scout.nodes`, `scout.peek`, `scout.exec`,
`flux.container.list`, and the 9 of `flux.docker`: `info`, `df`, `images`, `networks`,
`volumes`, `pull`, `build`, `rmi` and `prune`. Others give an error. Nobody can answer a
question here, so what *asks first* is refused, unless you start Synapse on your own computer
with `SYNAPSE_MCP_ALLOW_DESTRUCTIVE=true`.

| Address | What it is for |
|---|---|
| `GET /health` | Says that Synapse runs |
| `GET /ready` | Says that it could read your list of servers. It doesn't try to reach them |
| `GET /status` | The name and version |
| `GET /capabilities` | What you may do with your password or sign-in |
| `GET /activity` | The last calls |
| `GET /openapi.json` | A description of all this for other programs |

The first three need no password. The last three do, if Synapse has one.

## Pages for your app

Apps can also read `synapse://hosts`, `synapse://compose/projects`, `synapse://status` and
`synapse://activity`, and a description of the tools.

## Permissions

`help` needs none. Tools that look need `synapse:read`. Tools that change something need
`synapse:write`, which also allows looking. [Who can use it](../README.md#who-can-use-it)
says who has which.
