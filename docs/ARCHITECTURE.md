---
title: "Where things are"
created: 2026-05-22
updated: 2027-01-02
---

# Where things are

```text
AI app        command line     web address
   |               |               |
mcp/tools.rs    cli.rs          api.rs        read the input, pass the answer on
   |               |               |
   +------- SynapseService --------+          app.rs: puts the two below together
            |              |
      FluxService     ScoutService            all decisions
            |              |
        Docker            SSH
```

`src/mcp/tools.rs`, `src/cli.rs` and `src/api.rs` don't decide anything. If you are about to
check or change something there, put it in the service instead. That way the app, the command
line and the web address always do the same.

## Files

| File or folder | What is in it |
|---|---|
| `src/actions/operations.rs` | The list of all 59 actions: name, permission, whether it asks first, what it needs. Everything else follows from it |
| `src/actions.rs`, `src/actions/` | Reads the arguments of a call, and sends it to the right service |
| `src/flux_service.rs`, `src/flux_service/` | Docker, containers, Compose and the server itself. The `*_driver.rs` files do the work, and the others hold small helpers |
| `src/scout_service.rs`, `src/scout_service/` | Commands, files, logs, programs and ZFS |
| `src/host_config.rs` | Finds your servers |
| `src/docker_client.rs`, `src/docker_client/` | Talks to Docker, and keeps connections. `mock.rs` is a fake Docker for tests |
| `src/ssh.rs`, `src/ssh/` | Connections over SSH, and copying files |
| `src/secure_path.rs` | Which files may be read |
| `src/synapse/command_policy.rs` | Which commands may run |
| `src/fanout.rs` | Asks several servers at once, and collects answers and errors |
| `src/elicitation_gate.rs` | Asks before a change: a question in the app, a warning on the command line, a refusal on the web address |
| `src/compose.rs`, `src/cache.rs` | Finds Compose projects, and remembers them for a while |
| `src/mcp/` | Everything about MCP: tools, their descriptions, help, pages and prompts |
| `src/cli/` | Everything about the command line, with `doctor`, `setup` and `watch` |
| `src/server.rs`, `src/server/routes.rs` | The web server, and who gets in |
| `src/config.rs` | Reads the settings |
| `src/formatters.rs`, `src/formatters/` | Turns answers into text that is easy to read |
| `src/token_limit.rs`, `src/runtime_budget.rs` | Limits on size and time |
| `src/web.rs` | The [web page](WEB.md) |
| `src/lib.rs` | What tests can use |
| `src/main.rs` | Starts the server, the stdio connection or a command |
| `xtask/` | [Small programs](../xtask/README.md) for the repo |

## Add an action

1. Add it to `src/actions/operations.rs`. Mark it as destructive if it can lose work.
2. Write what it does in `src/flux_service/` or `src/scout_service/`.
3. Read its arguments in `src/actions/flux.rs` or `src/actions/scout.rs`, and call it from
   `src/mcp/tools.rs`.
4. Add its arguments in `src/mcp/schemas.rs`, and its help in `src/mcp/help_topics.rs`. Nothing
   makes the help for you.
5. Add it to the command line in `src/cli/flux.rs` or `src/cli/scout.rs`.
6. Add tests next to the code, in `tests/cli_parse.rs` and in `tests/tool_dispatch.rs`.
7. Name it in the README, [Every tool](API.md) and the skill in `plugins/synapse/skills/`. Then
   run `just schema-docs` and `cargo test --test parity`.

If you allow another command for `scout exec`, also change the lists in `src/mcp/schemas.rs`,
`src/mcp/help_topics.rs`, the README, [Every tool](API.md) and the skill.

## Why it is one package

Synapse is one Rust package, plus `xtask`. Splitting it would add versions to keep in step, and
nobody else uses the parts. Files that grow too long do get split: the check warns at 400 lines
of code and fails at 1,000.
