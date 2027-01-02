# Tests

None of the Rust tests need Docker, another server or real passwords:

```bash
cargo test --locked                # everything
cargo test --test tool_dispatch    # one file
cargo nextest run --profile ci     # the way GitHub runs them
```

| File | What it checks |
|---|---|
| `cli_parse.rs`, `cli_parse_*.rs` | The command line is read correctly |
| `tool_dispatch.rs` | Tool calls reach the service and give the right answer, and changes ask first |
| `api_routes.rs` | `/v1/synapse` and the other addresses, and who gets in |
| `parity.rs` | The list of 59 actions is complete, and matches the list in `fixtures/` |
| `docker_client.rs` | The connection to Docker, with a fake one |
| `ssh_pool.rs` | Connections over SSH. Skipped unless an SSH server is set up, as GitHub does |
| `plugin_contract.rs` | The plugins agree, have no version and no hooks, and setup works |
| `template_invariants.rs` | The scripts, recipes and docs that belong together are all there |
| `mcporter/test-mcp.sh` | The tools of a running server. It only reads |

Tests for one file of the program are beside it: `src/app.rs` has `src/app_tests.rs`.

[The page about tests](../docs/TESTING.md) says how to write one, and how to run the script in
`mcporter/`.
