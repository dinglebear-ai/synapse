---
title: "Tests"
created: 2026-05-22
updated: 2027-01-02
---

# Tests

None of these need Docker or another server:

```bash
just verify           # format, Clippy, compile, tests
just template-check   # the rules for the code, the plugins, the tool contract, scripts
```

Or one at a time:

```bash
cargo fmt --check
cargo clippy --locked -- -D warnings
cargo test --locked                       # or `cargo nextest run`, which GitHub uses
npm test --prefix packages/synapse-rmcp   # after `npm ci` in that folder
pnpm -C apps/web validate                 # the web page
```

[The tests README](../tests/README.md) says what each file checks.

## Write a test

- Check the values in the answer. "There was no error" proves nothing about the service.
- Test as low as you can: the command line in `tests/cli_parse.rs`, the service beside its
  code or in `tests/tool_dispatch.rs`, and HTTP only for what is about HTTP.
- `synapse::testing::loopback_state()` and `bearer_state(token)` give you a server without real
  passwords. `src/docker_client/mock.rs` is a fake Docker.
- Tests that need private parts of `src/foo.rs` go in `src/foo_tests.rs`.
- After a change to the list of actions, run `cargo test --locked --test parity`.

## Try it against a running server

`tests/mcporter/test-mcp.sh` uses [mcporter](https://github.com/openclaw/mcporter), a command
that talks to MCP servers. It only reads. Start Synapse in one window, and run the script in
another:

```bash
just dev
just test-mcporter
```

It checks a few tools, the help and the descriptions. With `SYNAPSE_MCP_TOKEN` set, it also
checks that a missing and a wrong password are refused. If something fails, it says where its
log is.

To check only the password of a server on a network:

```bash
scripts/test-mcp-auth.sh --url http://192.168.1.5:40080/mcp --token <token>
```

GitHub also tries Synapse over a real SSH connection, to an SSH server that it starts for the
test. To try the commands that stop and delete things, follow
[this list](CLI_DESTRUCTIVE_SMOKE.md).

## Before you commit

`just install-hooks` adds checks that run at each commit: leftover merge marks, TOML format,
`.env` files and files that are too long. The slow checks run on GitHub. `just uninstall-hooks`
removes them.

`just --list` shows every recipe.
