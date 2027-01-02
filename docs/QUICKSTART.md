---
title: "Get started with Synapse"
created: 2026-05-22
updated: 2027-01-02
---

# Get started with Synapse

You need Node.js, on Linux (x64). [The README](../README.md#install-it) has other ways to
install Synapse, and says what works on a Mac.

## 1. See what it knows

```bash
npx -y @dinglebear/synapse scout nodes
```

This lists your servers. `local` is this computer. The others come from `~/.ssh/config`.

## 2. Look around

```bash
npx -y @dinglebear/synapse flux host resources --host local
npx -y @dinglebear/synapse flux container list --host local
npx -y @dinglebear/synapse scout exec --host local --command hostname
```

The last one shows a warning, because it runs a command. `hostname` only shows the name of
the computer.

## 3. Try another server

Connect once by hand, so that your computer knows the server's key:

```bash
ssh nas
```

Then use the same name in Synapse:

```bash
npx -y @dinglebear/synapse flux host uptime --host nas
npx -y @dinglebear/synapse flux container list --host nas
```

To let Synapse read files there, [say which folders](../README.md#add-your-servers).

## 4. Connect your AI app

**On the same computer.** In Claude Code:

```bash
claude mcp add synapse -- npx -y @dinglebear/synapse mcp
```

In Codex:

```bash
codex mcp add synapse -- npx -y @dinglebear/synapse mcp
```

Then ask "which servers does Synapse know?".

**Over the network.** Start Synapse. Without more settings it only answers this computer:

```bash
npx -y @dinglebear/synapse serve
```

In another window, check that it runs, then connect your app to
`http://127.0.0.1:40080/mcp`:

```bash
curl -sf http://127.0.0.1:40080/health
```

This way, any program on your computer gets in without a password, and can change things.
Never put a proxy in front of it. To let other computers in, read
[Who can use it](../README.md#who-can-use-it) first.

To keep it running, see [Run it all the time](../README.md#run-it-all-the-time).

## When something is wrong

`synapse doctor` checks your settings. The README lists
[the messages you may see](../README.md#when-something-goes-wrong).
