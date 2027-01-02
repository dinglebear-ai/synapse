![Synapse](https://raw.githubusercontent.com/dinglebear-ai/synapse/main/assets/brand/banner.png)

# synapse

Lets your AI app look after your servers: Docker, Compose, SSH, logs, ZFS and files.

Ask your assistant "which containers keep restarting?", "how full are my disks?" or
"restart the media stack on the NAS". Synapse does it on this computer, and on your other
servers over SSH. You can do the same things by hand with the `synapse` command.

Synapse is an MCP server: a program that gives an AI app new tools. MCP is the standard
that apps such as Claude and Codex use to talk to them.

**It can change your servers.** 21 of the 59 things it can do change something. The 12 that
can lose work, such as stopping a container or cleaning up images, ask you first. The other
9, such as restarting a container, work at once. Read [Keep it safe](#keep-it-safe) first.

It can't open a shell on your servers, and it never asks for passwords or keys in a tool. It
uses the SSH settings you already have.

## Contents

- [Install it](#install-it)
- [Try it](#try-it)
- [Connect it to your AI app](#connect-it-to-your-ai-app)
- [Add your servers](#add-your-servers)
- [What it can do](#what-it-can-do)
- [Use the command line](#use-the-command-line)
- [Settings](#settings)
- [Who can use it](#who-can-use-it)
- [Keep it safe](#keep-it-safe)
- [Run it all the time](#run-it-all-the-time)
- [When something goes wrong](#when-something-goes-wrong)
- [How it works](#how-it-works)
- [Work on the code](#work-on-the-code)
- [Names](#names)
- [Related servers](#related-servers)
- [More docs](#more-docs)
- [License](#license)

## Install it

Pick one way. If you have Node.js, `npx` is the quickest: it downloads Synapse and runs it.

| Way | Command | Good for |
|---|---|---|
| npx | `npx -y @dinglebear/synapse --help` | Trying it out, and AI apps on your own computer |
| npm | `npm i -g @dinglebear/synapse` | Having the `synapse` command everywhere |
| Install script | `curl -fsSL https://raw.githubusercontent.com/dinglebear-ai/synapse/main/install.sh \| bash` | A computer without Node.js |
| Docker | See [With Docker](#with-docker) | One server that several apps share |
| From source | `cargo build --release` | Working on the code, and Macs for now |

> **The newest release is 1.0.0, and this README is a little ahead of it.** In 1.0.0 your AI
> app sees 2 tools, `flux` and `scout`, and you say what you want with `action` and
> `subaction`. The next release has one tool for each thing, 60 in all. Both can do the same.
> The ready-made download of 1.0.0 only works on Linux (x64). From the next release on it also
> works on Macs with Apple Silicon.

The install script puts `synapse` in `~/.local/bin`. Set `SYNAPSE_INSTALL_DIR` to use another
folder, and `SYNAPSE_VERSION` to pick a release, such as `v1.0.0`. If you had an older
version, it stays there as `synapse.previous`. Both the script and npx compare the download
with its checksum.

On a Mac, Synapse can look after your other servers. It can't read files or run commands on
the Mac itself yet, and says so.

### Build it from source

You need Rust 1.99.1 or newer.

```bash
git clone https://github.com/dinglebear-ai/synapse
cd synapse
cargo build --release
./target/release/synapse --help
```

To use it from anywhere, run `./target/release/synapse setup install`. It copies Synapse into
`~/.local/bin`.

## Try it

You don't have to set anything up. Synapse already knows this computer, which it calls
`local`, and the servers in your `~/.ssh/config`.

```bash
npx -y @dinglebear/synapse scout nodes
npx -y @dinglebear/synapse flux host resources --host local
npx -y @dinglebear/synapse flux container list --host local
```

The first shows the servers it knows. The second shows how busy this computer is. The third
shows its containers, if it has Docker. All three only look.

## Connect it to your AI app

There are 2 ways to connect:

- **On the same computer (stdio).** The app starts Synapse itself and talks to it directly.
  This is the simplest way, and it can do everything.
- **Over the network (HTTP).** You start Synapse once, and one or more apps connect to its
  address.

### Claude Code, on the same computer

```bash
claude mcp add synapse -- npx -y @dinglebear/synapse mcp
```

Or put it in a project's `.mcp.json`:

```json
{
  "mcpServers": {
    "synapse": {
      "command": "npx",
      "args": ["-y", "@dinglebear/synapse", "mcp"]
    }
  }
}
```

### Claude Code, over the network

Start Synapse first. It only answers apps on the same computer, and needs no password:

```bash
npx -y @dinglebear/synapse serve
```

Check that it runs, then connect to it:

```bash
curl -sf http://127.0.0.1:40080/health
claude mcp add --transport http synapse http://127.0.0.1:40080/mcp
```

If Synapse asks for a password, send it along. With a password, apps can only look:

```json
{
  "mcpServers": {
    "synapse": {
      "type": "http",
      "url": "http://192.168.1.5:40080/mcp",
      "headers": {
        "Authorization": "Bearer ${SYNAPSE_MCP_TOKEN}"
      }
    }
  }
}
```

### Codex

```bash
codex mcp add synapse -- npx -y @dinglebear/synapse mcp
```

Or in Codex's `config.toml`:

```toml
[mcp_servers.synapse]
command = "npx"
args = ["-y", "@dinglebear/synapse", "mcp"]
```

### Other apps

Most apps accept settings like these, with Synapse installed on your computer:

```json
{
  "command": "synapse",
  "args": ["mcp"]
}
```

To share one Synapse between several apps, you can also add it to
[Labby](https://github.com/dinglebear-ai/labby) as an HTTP server.

### Use the plugin

There are plugins for Claude Code, Codex and Gemini CLI. They add the tools and a skill that
teaches your assistant to use them well. Use a plugin or add the server by hand, not both, or
you get every tool twice. The [plugin page](https://github.com/dinglebear-ai/synapse/blob/main/plugins/README.md) helps you pick one.

### Without an app

You can call a tool by hand to see what it returns:

```bash
curl -s -X POST http://127.0.0.1:40080/mcp \
  -H "Content-Type: application/json" \
  -H "Accept: application/json, text/event-stream" \
  -d '{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"scout","arguments":{"action":"nodes"}}}'
```

## Add your servers

Synapse reaches other servers with SSH, the way you do in a terminal. Every server in
`~/.ssh/config` is added by itself, except names with `*` and the addresses of GitHub, GitLab
and Bitbucket.

For each server:

1. Connect once by hand, with `ssh <name>`, and accept its key. Synapse refuses servers it has
   never seen. It can't type a password either, so set up an SSH key.
2. Make sure Python 3 is installed there, which Synapse needs to read files safely. For
   Compose, the server also needs Docker with the Compose plugin.

To say more about a server, such as which folders Synapse may read, write a file
`~/.config/synapse-mcp/config.json`:

```json
{
  "hosts": [
    {
      "name": "nas",
      "host": "192.168.1.20",
      "sshUser": "admin",
      "scoutReadRoots": ["/var/log", "/mnt/user/appdata"],
      "composeSearchPaths": ["/mnt/user/compose"]
    }
  ]
}
```

| Field | What it is |
|---|---|
| `name`, `host` | What you call it, and its address. Both are needed |
| `protocol` | `ssh`, unless you say `local` for this computer |
| `sshUser`, `sshPort`, `sshKeyPath`, `sshConfigPath` | How to sign in, if it isn't in `~/.ssh/config` |
| `dockerSocketPath` | Where Docker listens, if it isn't `/var/run/docker.sock` |
| `scoutReadRoots` | The folders Synapse may read and copy files in |
| `composeSearchPaths` | The folders it looks for Compose projects in. It may read those too |
| `execAllowlist` | Extra commands that `scout exec` may run, without any arguments |
| `tags` | Your own labels |

**Synapse can't read files until you say where.** On other servers it can read no folder at
all, and on this computer only `/tmp`, until you set `scoutReadRoots` or
`composeSearchPaths`. Don't add `/` or `/etc`: see [Keep it safe](#keep-it-safe).

### Look through the files in your app

Apps that can show folders, such as Labby, get a folder for each server with the folders in its
`scoutReadRoots`. You can open them and read files of up to 7 MB. Nothing can be changed or
deleted this way. The folders in `composeSearchPaths` aren't shown, and neither is `/tmp` of a
computer that you wrote no settings for. Files that usually hold secrets are left out of the
list, and the app is told how many.

## What it can do

There are 2 groups. `flux` is for Docker and the computer it runs on. `scout` is for files,
programs, logs and ZFS. A tool's name is the group and what it does, such as
`flux_container_list` and `scout_logs_journal`.

Something in **bold** asks you first. The rest of the second column works at once.

| Tools | You can see | You can change |
|---|---|---|
| `flux_docker_*` | `info`, `df`, `images`, `networks`, `volumes` | `pull`, **`build`**, **`rmi`**, **`prune`** |
| `flux_container_*` | `list`, `inspect`, `logs`, `stats`, `top`, `search` | `start`, `restart`, `pause`, `resume`, `pull`, **`stop`**, **`recreate`**, **`exec`** |
| `flux_host_*` | `status`, `info`, `uptime`, `resources`, `services`, `network`, `mounts`, `ports`, `doctor` | |
| `flux_compose_*` | `list`, `status`, `logs`, `refresh` | `up`, `build`, `pull`, **`down`**, **`restart`**, **`recreate`** |
| `scout_*` | `nodes`, `peek`, `find`, `ps`, `df`, `delta` | **`exec`**, **`emit`**, **`beam`** |
| `scout_zfs_*` | `pools`, `datasets`, `snapshots` | |
| `scout_logs_*` | `syslog`, `journal`, `dmesg`, `auth` | |

A few names that don't explain themselves:

- `docker rmi` deletes an image. `docker prune` cleans up what nothing uses: stopped
  containers, leftover images, networks, volumes or the build cache.
- `container recreate` downloads the newest image and makes the container again with it.
- `compose refresh` looks for your Compose projects again. It changes nothing.
- `scout peek` reads a file or lists a folder. `scout delta` compares 2 files, also on
  different servers.
- `scout exec` runs one command on a server, and `scout emit` runs it on several.
- `scout beam` copies one file, up to 64 MiB, from one server to another.

`flux_help` and `scout_help` explain each one. That makes 60 tools. [Every tool](https://github.com/dinglebear-ai/synapse/blob/main/docs/API.md)
has an example of each.

### Say yes to a change

Before something in bold, your AI app shows a question and waits up to 10 seconds for your
yes. If the app can't show questions, Synapse refuses.

`docker rmi` and `docker prune` also need `force: true` in the call, and so does
`compose down` when it deletes volumes.

### Commands it may run

`scout exec` and `scout emit` only run these 18 commands, and only with options that read:
`cat`, `head`, `tail`, `grep`, `rg`, `ls`, `tree`, `wc`, `uniq`, `diff`, `stat`, `file`, `du`,
`df`, `pwd`, `hostname`, `uptime` and `whoami`. There is no shell, so `|`, `>` and `$VAR`
don't work.

`container exec` is different. It runs any command inside a container.

### What to call from your AI app

In 1.0.0, pass `action` and `subaction` to the 2 tools:

```json
{"name":"flux","arguments":{"action":"container","subaction":"list","state":"running"}}
{"name":"scout","arguments":{"action":"logs","subaction":"journal","host":"nas","unit":"docker"}}
```

From the next release on, the tool's name says it all. The old way keeps working for apps that
were set up with it:

```json
{"name":"flux_container_list","arguments":{"state":"running"}}
{"name":"scout_logs_journal","arguments":{"host":"nas","unit":"docker"}}
```

Most tools that only look ask all your servers if you leave `host` out. Everything that
changes something needs a `host`.

### Coming from synapse-mcp

Synapse is a new version, in Rust, of the older
[synapse-mcp](https://github.com/dinglebear-ai/synapse-mcp). These things are different:

| In synapse-mcp | Here |
|---|---|
| Sends Docker events and new log lines to the chat (`claude/channel`) | Not there |
| Pages for one server, stack or container, such as `synapse://hosts/{host}` and `synapse://stacks` | Only `synapse://hosts`, `synapse://compose/projects`, `synapse://status` and `synapse://activity` |
| Asks before it signs in as `root` | Doesn't ask |
| Keeps its own list of server keys, and accepts a new server the first time | Uses your `~/.ssh/known_hosts`, and refuses a server that isn't in it |
| `SYNAPSE_EXCLUDE_HOSTS` leaves servers out | Not there |
| `SYNAPSE_MCP_ALLOW_YOLO` skips all questions | `SYNAPSE_MCP_ALLOW_DESTRUCTIVE`, and only on your own computer |
| `SYNAPSE_DEBUG_ERRORS` shows the full error | Not there. Look in the log |
| `scout exec` may run `git` | It may not |

## Use the command line

```bash
synapse scout nodes
synapse flux docker info
synapse flux container list --state running
synapse flux container logs --container-id my-app --host nas --lines 50
synapse flux compose list --host nas
synapse scout logs journal --host nas --unit docker
synapse scout zfs pools --host nas
synapse scout exec --host nas --command hostname

synapse flux --help                     # everything `flux` can do
synapse scout --help                    # everything `scout` can do
synapse serve                           # start the server on port 40080
synapse mcp                             # for an app that starts Synapse itself (stdio)
synapse watch [--url URL] [--interval N] [--quiet-until-up]  # say when a Synapse server goes up or down
synapse doctor [--json]                 # check your settings
synapse setup check                     # look only: is everything in place?
synapse setup repair                    # create the settings folder and file
synapse setup install                   # copy synapse into ~/.local/bin
synapse setup plugin-hook [--no-repair]
```

**The command line doesn't ask before a change.** It shows a warning and does it.

`setup repair` changes only its own settings in `~/.synapse/.env` and leaves your other lines
alone. `setup plugin-hook` is left from an older plugin. It copies Synapse into `~/.local/bin`, runs the check, and repairs
if that is needed. With `--no-repair` it copies and only looks.

## Settings

Synapse works without any settings on your own computer. To change something, use environment
variables, or put them in `~/.synapse/.env`, or `/data/.env` in a container, one `NAME=value`
per line. A variable that is already set wins over that file.

The most important ones:

| Setting | Default | What it is |
|---|---|---|
| `SYNAPSE_MCP_HOST` | `127.0.0.1` | Where it listens. `127.0.0.1` is only this computer, `0.0.0.0` is every network |
| `SYNAPSE_MCP_PORT` | `40080` | The port it listens on |
| `SYNAPSE_MCP_TOKEN` | empty | The password apps must send. It only lets them look |
| `SYNAPSE_MCP_ALLOWED_HOSTS` | empty | The names or addresses other computers use to reach Synapse, separated by commas, such as `192.168.1.5,myserver`. Without it only `localhost` and the public address work |
| `SYNAPSE_MCP_AUTH_MODE` | `bearer` | `oauth` turns on [sign-in with Google](https://github.com/dinglebear-ai/synapse/blob/main/docs/AUTH.md) |
| `SYNAPSE_NOAUTH` | `false` | `true` lets everyone in if there is no password or sign-in. See [Who can use it](#who-can-use-it) |
| `SYNAPSE_MCP_ALLOW_DESTRUCTIVE` | `false` | `true` skips the questions before a change. Leave it off |
| `SYNAPSE_CONFIG_FILE` | empty | A file with your servers, if it isn't `~/.config/synapse-mcp/config.json` |
| `SYNAPSE_HOSTS_CONFIG` | empty | The same list of servers as JSON, without a file. It wins over the file |
| `RUST_LOG` | `info` for the server | How much Synapse writes to its log |

[All settings](https://github.com/dinglebear-ai/synapse/blob/main/docs/CONFIG.md) has the rest, and
[`config.example.toml`](https://github.com/dinglebear-ai/synapse/blob/main/config.example.toml) shows them as a file.

## Who can use it

Anyone who can reach Synapse can see your servers, and may be able to change them. Decide who
that is:

| How you run it | Who gets in | What they can do |
|---|---|---|
| `synapse mcp` | The app that started it. It runs as you | Everything |
| `SYNAPSE_MCP_HOST=127.0.0.1`, the default | Any program on this computer, without a password. This is so even if you set `SYNAPSE_MCP_TOKEN` | Everything |
| `SYNAPSE_MCP_TOKEN` is set | Apps that send the header `Authorization: Bearer <token>` | Only look |
| `SYNAPSE_MCP_AUTH_MODE=oauth` | People who sign in with an allowed Google account | What the app asked for at sign-in |
| `SYNAPSE_NOAUTH=true`, without a password or sign-in | Everyone who can reach it. Only do this behind a proxy that asks for a password itself | Everything |

There are 2 permissions. `synapse:read` is enough to look. Changes need `synapse:write`, which
also allows looking. The password only gives `synapse:read`, so a change is refused with
`requires scope: synapse:write`. To change things over a network, use
[sign-in](https://github.com/dinglebear-ai/synapse/blob/main/docs/AUTH.md), or a proxy that checks who gets in.

On a network, Synapse won't start without a password, sign-in or `SYNAPSE_NOAUTH=true`.

`/health`, `/ready` and `/status` never need a password. They show that Synapse runs and its
version, and nothing about your servers.

## Keep it safe

- Whoever can use Docker on a computer can do anything on it. So treat Synapse like a key to
  every server it knows.
- Check what your app is about to do before you say yes. `compose down` with its volumes, and
  `docker prune`, can delete data for good.
- Only let it read the folders it needs. Synapse blocks files that usually hold secrets, such as
  SSH keys, `.env` files, certificates' keys and saved passwords. It goes by their names, so it
  doesn't know every secret: a password inside an ordinary settings file is shown.
- Everyone who can use Synapse sees the same files. It has no folders for one person only.
- Before you open Synapse to other computers, put a reverse proxy with TLS (an `https://`
  address) in front of it. Never put a proxy in front of a Synapse that listens on
  `127.0.0.1`: everyone who reaches the proxy gets in without a password.
- Leave `SYNAPSE_MCP_ALLOW_DESTRUCTIVE` off. It only works on your own computer.

[Security](https://github.com/dinglebear-ai/synapse/blob/main/docs/SECURITY.md) explains what Synapse checks.

## Run it all the time

### With Docker

You need the files of this repo and Docker. The image on GitHub can't be downloaded without
signing in yet, so build it first.

1. Find the number of your `docker` group, and make a password:

   ```bash
   getent group docker | cut -d: -f3
   openssl rand -hex 32
   ```

2. Copy `.env.example` to `.env`. Put the number in `DOCKER_GID` and the password in
   `SYNAPSE_MCP_TOKEN`.
3. Create the Docker network and the settings folder once. Then build and start:

   ```bash
   docker network create mcp
   install -d -m 700 "$HOME/.synapse"
   docker compose up -d --build
   curl -sf http://127.0.0.1:40080/health
   ```

The container can use Docker on this computer, and it reads your `~/.ssh`, so it knows the same
servers. Put your list of servers where the container can see it: save it as
`~/.synapse/hosts.json` and set `SYNAPSE_CONFIG_FILE=/data/hosts.json` in `.env`. In a
container, `local` means the container, not your computer. Docker is the exception: it shows
the containers of your computer.

It only answers this computer. To let others in, set `SYNAPSE_MCP_BIND_HOST` to this
computer's address and add that address to `SYNAPSE_MCP_ALLOWED_HOSTS`.

| Setting for Docker | Default | What it is |
|---|---|---|
| `DOCKER_GID` | empty | Required. The number of your `docker` group |
| `SYNAPSE_MCP_BIND_HOST` | `127.0.0.1` | The address of this computer that it listens on |
| `SYNAPSE_MCP_HOST_PORT` | `40080` | The port on this computer |
| `SYNAPSE_VERSION` | `latest` | Which image to run, for `docker-compose.prod.yml` |
| `DOCKER_NETWORK` | `mcp` | Which Docker network to use |
| `PUID`, `PGID` | `1000` | The user and group that own `~/.synapse` |

### With systemd

On Linux, install Synapse in `~/.local/bin`, then save this as
`~/.config/systemd/user/synapse.service`:

```ini
[Unit]
Description=Synapse MCP server
After=network.target

[Service]
ExecStart=%h/.local/bin/synapse serve
Restart=on-failure
RestartSec=5
EnvironmentFile=-%h/.synapse/.env

[Install]
WantedBy=default.target
```

```bash
systemctl --user daemon-reload
systemctl --user enable --now synapse.service
journalctl --user -u synapse.service -f
```

### Go back to the version before

The install script keeps the old program:

```bash
mv -f ~/.local/bin/synapse.previous ~/.local/bin/synapse
systemctl --user restart synapse.service
```

With Docker, set `SYNAPSE_VERSION` to a fixed version instead of `latest`, and change it back if
the new one doesn't work.

### Coming from Synapse2

The settings folder is now `~/.synapse`, the server is called `synapse`, and the web address
for simple calls is `/v1/synapse`. Stop the old one first, then copy its folder:

```bash
cp -a ~/.synapse2 ~/.synapse
```

If a file in there names `.synapse2`, such as `docker-compose.env.yml`, change that too.

## When something goes wrong

Start with `synapse doctor`, which checks your settings, and `synapse scout nodes`, which shows
the servers Synapse knows.

| What you see | Why | What to do |
|---|---|---|
| A server is missing | It isn't in `~/.ssh/config` or your list | [Add it](#add-your-servers) |
| Errors from SSH | The server isn't reachable, or Synapse hasn't seen its key | Run `ssh <name>` by hand and accept the key |
| `path is outside configured scout read roots` | Synapse may not read that folder | Add it to `scoutReadRoots` |
| `symlinks not permitted` | The path, or a file it found, is a link to another place | Use the real path |
| `the client does not support elicitation` | Your app can't show a question, so Synapse refuses the change | Use another app, or the command line |
| `requires scope: synapse:write` | The password only lets apps look | See [Who can use it](#who-can-use-it) |
| `Refusing to bind MCP server...` | Synapse won't open to a network without a password | Set `SYNAPSE_MCP_TOKEN`, or `SYNAPSE_MCP_HOST=127.0.0.1` for this computer only |
| `401` from `/mcp` | The password is missing or wrong | Compare `SYNAPSE_MCP_TOKEN` with the header your app sends |
| `Host header is not allowed` | You use a name or address that Synapse doesn't know | Add it to `SYNAPSE_MCP_ALLOWED_HOSTS` |
| `429` | More than 50 calls at once | Wait a moment, or raise `SYNAPSE_MCP_MAX_CONCURRENCY` |
| An answer ends early | Synapse cuts long answers at about 40,000 characters | Ask for less: fewer lines, one server, or a filter |
| The port is in use | Something else listens on `40080` | Stop it, or set `SYNAPSE_MCP_PORT` |

## How it works

```text
FluxService   (src/flux_service/)   Docker, containers, Compose and the computer
ScoutService  (src/scout_service/)  files, programs, logs, ZFS, and commands over SSH
      |
SynapseService (src/app.rs)         puts the two together
      |
MCP shim      (src/mcp/tools.rs)    JSON args -> service -> Value
CLI shim      (src/cli.rs)          argv -> service -> stdout
REST shim     (src/api.rs)          POST /v1/synapse -> service -> JSON
```

Your AI app, the command line and the web address use the same service, so they follow the
same rules. `src/actions/operations.rs` is the list of everything Synapse can do. [Where
things are](https://github.com/dinglebear-ai/synapse/blob/main/docs/ARCHITECTURE.md) has more.

The server answers at `/mcp`, where AI apps connect. `/v1/synapse` is for scripts, and knows 14
of the 59 actions. Open `http://127.0.0.1:40080/` in a browser for a [small web
page](https://github.com/dinglebear-ai/synapse/blob/main/docs/WEB.md).

## Work on the code

```bash
just dev                # start it from the code, for this computer only
just verify             # formatting, lint and tests
just validate-plugin
npm --prefix packages/synapse-rmcp run check
```

None of these need a server to look after. [Tests](https://github.com/dinglebear-ai/synapse/blob/main/docs/TESTING.md) says more.

- `Cargo.toml`, `Cargo.lock`, `packages/synapse-rmcp/package.json`,
  `.release-please-manifest.json` and `server.json` must have the same version.
- A GitHub release holds the program that the npm package downloads.
- `plugins/synapse/` has no hooks. `scripts/validate-plugin-layout.sh` fails if a `hooks/`
  folder comes back.
- The README is copied into the npm package. After a change, copy it to
  `packages/synapse-rmcp/README.md`.

## Names

| What | Name |
|---|---|
| Repository | `dinglebear-ai/synapse` |
| Command and Rust package | `synapse` |
| npm package | `@dinglebear/synapse`, in the folder `packages/synapse-rmcp` |
| MCP registry | `ai.dinglebear/synapse` |
| Tools | `flux_*` and `scout_*` |
| Settings folder | `~/.synapse`, or `/data` in containers |
| Settings | `SYNAPSE_*`, `SYNAPSE_MCP_*`, and `SYNAPSE_RMCP_*` for the npm package |

## Related servers

More MCP servers from Dinglebear:

- [labby](https://github.com/dinglebear-ai/labby): puts all your MCP servers behind one address.
- [rapprise](https://github.com/dinglebear-ai/rapprise): sends notifications through Apprise, to Slack, email, Telegram and many more.
- [rgotify](https://github.com/dinglebear-ai/rgotify): sends push notifications through Gotify.
- [runifi](https://github.com/dinglebear-ai/runifi): looks after a UniFi network.
- [rtailscale](https://github.com/dinglebear-ai/rtailscale): manages the devices, users and keys of a Tailscale network.
- [unraid](https://github.com/dinglebear-ai/unraid): looks after an Unraid server.
- [rarcane](https://github.com/dinglebear-ai/rarcane): manages Docker containers through Arcane.
- [yarr](https://github.com/dinglebear-ai/yarr): works with Sonarr, Radarr, Prowlarr, Plex and other media apps.
- [ytdl-rmcp](https://github.com/dinglebear-ai/rytdl): downloads videos and their details.
- [cortex](https://github.com/dinglebear-ai/cortex): collects and searches the logs of your computers.
- [axon](https://github.com/dinglebear-ai/axon): reads websites and searches what it found.
- [lumen](https://github.com/dinglebear-ai/lumen): searches code by meaning, on your own computer.
- [soma](https://github.com/dinglebear-ai/soma): the base for building servers like these.

## More docs

- [All docs](https://github.com/dinglebear-ai/synapse/blob/main/docs/README.md)
- [Get started](https://github.com/dinglebear-ai/synapse/blob/main/docs/QUICKSTART.md), step by step.
- [Every tool](https://github.com/dinglebear-ai/synapse/blob/main/docs/API.md), with examples.
- [Security](https://github.com/dinglebear-ai/synapse/blob/main/docs/SECURITY.md): what Synapse checks, and what you should.
- [The skill](https://github.com/dinglebear-ai/synapse/blob/main/plugins/synapse/skills/synapse/SKILL.md) that teaches an assistant to use it.

## License

The parts written by Dinglebear are licensed under [AGPL-3.0-only](https://github.com/dinglebear-ai/synapse/blob/main/LICENSE). If your
organization needs other terms, you can get a separate commercial license. Code from
others keeps its own license. See
[LICENSING.md](https://github.com/dinglebear-ai/synapse/blob/main/LICENSING.md).
