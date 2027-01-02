---
title: "Plugin packages"
created: 2026-05-22
updated: 2027-01-02
---

# Plugin packages

This page is for people who change the plugins. To use one, read
[the plugins README](../plugins/README.md).

There are 3 folders:

| Folder | For | What it does |
|---|---|---|
| `plugins/synapse/` | Claude Code, Codex and Gemini | Connects to a Synapse that is already running, at an address you fill in |
| `plugins/synapse/claude/` | Claude Code | Starts `synapse mcp` on your own computer. Has no settings |
| `plugins/synapse/codex/` | Codex | The same, for Codex |

The last two are made by `python3 scripts/generate-native-plugins.py`, from the skill of the
first one. Don't change them by hand. Change the skill or the script, and run it again. None of
them contains the `synapse` program.

## Files in `plugins/synapse/`

| File | What it is for |
|---|---|
| `.claude-plugin/plugin.json` | Claude Code: name, skills, monitor and the settings it asks for |
| `.codex-plugin/plugin.json` | Codex: name, skills, and the texts and icon in its list |
| `mcp.json`, `.mcp.json` | Claude Code and Codex: the address of the server and the password |
| `gemini-extension.json` | Gemini: name, settings, and the address of the server |
| `skills/synapse/SKILL.md` | Tells the AI how to use the tools. All apps share it |
| `monitors/monitors.json` | Claude Code: runs `synapse watch`, to say when the server goes down or comes back |
| `assets/icon.png` | The icon |

## How settings arrive

`server_url` and `api_token` go into the address and the password. In Claude Code and Codex
that is `${user_config.server_url}/mcp`, and in Gemini `${settings.server_url}/mcp`.

The other settings in the Claude Code plugin, such as `auth_mode` and `synapse_hosts_config`,
don't reach the server. They belong to a server that you start yourself, so set them there:

| Setting in the plugin | On the server |
|---|---|
| `api_token` | `SYNAPSE_MCP_TOKEN` |
| `no_auth` | `SYNAPSE_MCP_NO_AUTH` |
| `auth_mode` | `SYNAPSE_MCP_AUTH_MODE` |
| `public_url` | `SYNAPSE_MCP_PUBLIC_URL` |
| `google_client_id`, `google_client_secret` | `SYNAPSE_MCP_GOOGLE_CLIENT_ID`, `SYNAPSE_MCP_GOOGLE_CLIENT_SECRET` |
| `auth_admin_email` | `SYNAPSE_MCP_AUTH_ADMIN_EMAIL` |
| `synapse_hosts_config` | `SYNAPSE_HOSTS_CONFIG` |
| `synapse_config_file` | `SYNAPSE_CONFIG_FILE` |

The monitor watches the server on this computer, at the port in your settings. It can't use
`server_url`, because Claude Code doesn't allow plugin settings in the command of a monitor.
It says nothing until that server was up once, so it stays quiet if yours is on another
computer.

## Rules

- No `version` in any plugin file. The marketplace uses the commit, and a version would list the
  plugin twice.
- No hooks: no `hooks/` folder and no `hooks` field. Nothing may run by itself when a session
  starts, except the monitor.
- Mark passwords with `"sensitive": true` in Claude Code and Gemini.
- The texts must say that Synapse can change things. It can.
- There is one skill for all apps. Change it together with the tools.

## Setup

People run setup themselves:

```bash
synapse setup check     # only looks
synapse setup repair    # makes the folder and the settings file
```

Other programs can use the command that all Dinglebear servers have:

```bash
<binary> setup plugin-hook
<binary> setup plugin-hook --no-repair
```

It copies Synapse to `~/.local/bin`, looks, and repairs only what stops Synapse from working.
With `--no-repair` it repairs nothing. It answers in JSON:

| Field | What it says |
|---|---|
| `exit_policy` | `success`, `advisory_failure` or `blocking_failure` |
| `blocking_failures` | What stops Synapse from working, such as a missing folder. The command fails |
| `advisory_failures` | What you should know, such as a port that is already in use. The command succeeds |
| `ran_repair`, `no_repair` | Whether it repaired something, and whether you told it not to |

## Check your change

```bash
just validate-plugin
python3 scripts/generate-native-plugins.py   # then `git status` must show nothing new
cargo test --test plugin_contract
```

They check that the files can be read and agree with each other, that passwords are marked as
secret, and that there are no versions and no hooks.
