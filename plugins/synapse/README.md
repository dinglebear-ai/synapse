# synapse plugin

Connects Claude Code, Codex or Gemini to a Synapse that is already running, here or on another
computer. It also holds a skill that tells the AI how to use it.

To let your app start Synapse itself, use [`claude/`](claude/README.md) or
[`codex/`](codex/README.md) instead.

## Before you start

[Start Synapse](../../README.md#connect-it-to-your-ai-app), and check that it answers:

```bash
curl -sf http://127.0.0.1:40080/health
```

Then turn the plugin on and fill in 2 settings:

| Setting | What to fill in |
|---|---|
| `server_url` | The address of the server, without `/mcp`. Normally `http://localhost:40080` |
| `api_token` | The password of the server (`SYNAPSE_MCP_TOKEN`), if it has one |

Leave the other settings as they are. They are about the server, and you [set them
there](../../docs/CONFIG.md).

With a password, your app can only look.
[Who can use it](../../README.md#who-can-use-it) says how to allow changes.

Ask "which servers does Synapse know?" to check that it works. Nothing else runs by itself when a
session starts, except the monitor below.

## Messages about the server

In Claude Code, the plugin can tell Claude when the server goes down or comes back. This needs
`synapse` on your computer. It watches the server on the same computer, and says
nothing until that server was up once. To watch one somewhere
else, or from a terminal:

```bash
synapse watch --url http://localhost:40080 --interval 15
```

| Message | What it means |
|---|---|
| `UP` | The server answers |
| `DOWN` | Nothing answers |
| `DEGRADED(HTTP N)` | The server answers with an error |
