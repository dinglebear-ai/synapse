---
title: "Rules for the code"
created: 2026-05-22
updated: 2027-01-02
---

# Rules for the code

These are the rules of this repo. `cargo xtask patterns` checks many of them. Rules that all
Dinglebear servers share are in
[soma](https://github.com/dinglebear-ai/soma/blob/main/docs/PATTERNS.md). Change those there,
and keep this page to what holds for Synapse.

## What goes where

- Everything an app can do must also work on the command line, and the other way around. The
  exceptions are `serve`, `mcp`, `doctor`, `watch` and `setup`, which are about Synapse itself.
- `flux` belongs in `FluxService` and `scout` in `ScoutService`. `SynapseService` only puts them
  together.
- `POST /v1/synapse` stays small. New actions don't have to work there.
- Use `foo.rs` beside a folder `foo/`, never `foo/mod.rs`.
- Keep files short. Above 400 lines of code the check warns, and above 1,000 it fails.
- Tests for `src/foo.rs` go in `src/foo_tests.rs`.
- `AGENTS.md` and `GEMINI.md` must be symlinks to the `CLAUDE.md` beside them.

## The plugins

- Plugin files must not have a `version`. The marketplace uses the commit.
- Plugins must not have hooks: no `hooks/` folder and no `hooks` field.
- The monitor must run `synapse` itself, not a script.

Setup is a command that you run yourself:

```bash
<binary> setup plugin-hook
<binary> setup plugin-hook --no-repair
```

Here, `<binary>` is `synapse`. The first one repairs what it can, and the second one only
looks. Both copy Synapse into `~/.local/bin` and answer in JSON with `exit_policy`,
`blocking_failures`, `advisory_failures`, `ran_repair` and `no_repair`. The command fails only if
something in `blocking_failures` is left.

## Check it

```bash
cargo xtask patterns            # errors fail, warnings don't
cargo xtask patterns --strict   # warnings fail too
```
