---
title: "Synapse docs"
created: 2026-05-22
updated: 2027-01-02
---

# Synapse docs

Synapse lets your AI app look after your servers. New here? Read the
[main README](../README.md) first, then [Get started](QUICKSTART.md).

| Page | What it helps you with |
|---|---|
| [Get started](QUICKSTART.md) | Get Synapse running, step by step |
| [Every tool](API.md) | An example of each tool, and what it needs |
| [Settings](CONFIG.md) | Every setting and its default |
| [Sign-in with Google](AUTH.md) | Let people sign in instead of sharing a password |
| [Security](SECURITY.md) | What Synapse checks, and what you should |
| [The web page](WEB.md) | What you can do in a browser |
| [The plugins](../plugins/README.md) | Use Synapse as a plugin in Claude Code, Codex or Gemini |

For people who work on the code:

| Page | What it helps you with |
|---|---|
| [Where things are](ARCHITECTURE.md) | Which file holds what, and how to add an action |
| [Rules for the code](PATTERNS.md) | What `cargo xtask patterns` checks, and why |
| [Rust](RUST.md) | Set up your computer to build the code |
| [Tests](TESTING.md) | Run the tests, and try the tools against a real server |
| [Try every change by hand](CLI_DESTRUCTIVE_SMOKE.md) | Test the commands that stop and delete things, safely |
| [Checks and releases](CI.md) | What GitHub runs, and how a release is made |
| [MCP registry](MCP-REGISTRY-PUBLISH-GUIDE.md) | How Synapse gets into the public list of MCP servers |
| [Plugin packages](PLUGINS.md) | What is in the plugin folders, and how to change them |
| [Tool contract](MCP_SCHEMA.md) | Made from the code: every action and its permission |
| [JSON contracts](contracts/README.md) | The shape of a plan for a new server |
| [Scripts](../scripts/README.md), [xtask](../xtask/README.md) | Small programs that help with the repo |

If a page and the code disagree, the code is right.

`sessions/`, `specs/` and `superpowers/` hold old notes and plans. `references/`, if you have
it, holds copies of other projects' docs, which `scripts/refresh-docs.sh` downloads. Don't
use either as instructions. `generated/` is made from the code.
