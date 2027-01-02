# Plugins

A plugin gives your AI app the Synapse tools and a skill that teaches it to use them well. Pick
one:

| You want | Claude Code | Codex | Gemini |
|---|---|---|---|
| Synapse on your own computer | `synapse/claude` | `synapse/codex` | Not there. [Add it by hand](../README.md#other-apps) |
| To use a Synapse that runs somewhere else | `synapse` | `synapse` | `synapse` |

None of them contains Synapse itself. For your own computer, [install it](../README.md#install-it)
first, so that your terminal knows the command `synapse`.

Try one in Claude Code, from a copy of this repo:

```bash
claude --plugin-dir ./plugins/synapse/claude
```

To connect to a server that runs somewhere else, fill in its address without `/mcp`, such as
`http://192.168.1.5:40080`, and its password. [The README of that
plugin](synapse/README.md) says more.

Use one plugin at a time, and not together with a server that you added by hand. Otherwise you
get every tool twice.

[Plugin packages](../docs/PLUGINS.md) says how to change them.
