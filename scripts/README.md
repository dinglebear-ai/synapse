# Scripts

Small programs that help with this repo. Run them from the main folder. Where there is a
`just` recipe, use that.

## Checks

| Script | Recipe | What it does |
|---|---|---|
| `validate-plugin-layout.sh` | `just validate-plugin` | Checks the plugins: they agree, hide secrets, and have no version and no hooks |
| `check-schema-docs.py` | `just schema-docs-check` | Checks that `docs/MCP_SCHEMA.md`, the README, the help and the skill name every action. `just schema-docs` makes the file again, so its text, such as the part on files, is changed in this script |
| `check-openapi.py` | `just openapi-check` | Checks `docs/generated/openapi.json`, which describes `/v1/synapse`. `just openapi` makes it again |
| `check-scaffold-intent-contract.py` | `just scaffold-contract-check` | Checks the JSON plan and its examples in `docs/contracts/` |
| `check-identity-contract.py` | `just identity-contract-check` | Looks for names and ports left over from the base this repo was made from, and counts the 59 actions |
| `check-coupled-files.sh` | `just coupled-files-check` | Fails when one of two files that belong together changed alone. [The list](../docs/CI.md#what-github-runs) |
| `check-version-sync.sh` | | Checks that every file has the same version |
| `check-rust-module-size.sh` | `just module-size-check` | Warns about Rust files of more than 400 lines of code, and fails above 1,000 |
| `check-file-size.sh` | `just file-size-check` | The same kind of check for the files in a commit. `MAX_RS` and `MAX_TS` set the limits |
| `check-blob-size.py` | `just blob-size-check` | Stops very large files. `blob-size-allowlist.txt` lists the allowed ones |
| `asciicheck.py`, `run-ascii-check.sh` | `just ascii-check` | Finds odd characters, such as curly quotes. `just ascii-fix` replaces them |
| `block-env-commits.sh` | | Stops a commit that has an `.env` file |
| `test-template-features.sh` | `just template-features` | Tries several of these checks, to see that they work |
| `ops-fixture-tests.py` | | Tries the install script, `repair.sh` and the release steps with fakes. Installs and publishes nothing |
| `check-dependency-updates.sh` | `just deps-check` | Lists libraries with newer versions. Changes nothing. `--skip-search` stays offline, `--fail-on-updates` fails if there are any |
| `pre-release-check.sh` | `just pre-release` | Runs what a release needs. `--skip-verify`, `--skip-build-plugin` and `--mcporter` change the list |
| `kache-gate.sh`, `kache-gate-selftest.sh` | | Fails a build on GitHub when the cache for compiling has stopped helping |

## With a running server

| Script | Recipe | What it does |
|---|---|---|
| `test-mcp-auth.sh` | `just auth-smoke` | Checks that a missing and a wrong password are refused and the right one works. Needs `--token` or `SYNAPSE_MCP_TOKEN`. Name another server with `--url` |
| `test-live-jsonrpc.sh` | | Calls tools over a real SSH connection. GitHub runs it against an SSH server made for the test |
| `check-runtime-current.sh` | `just runtime-current` | Says whether the running server is the version you built. `--mode systemd` or `--mode docker` picks where to look |
| `repair.sh` | `just repair` | Builds Synapse again and replaces the running one. See below |
| `generate-cli.sh` | `just generate-cli` | Makes a command-line program from the tools, with [mcporter](https://github.com/openclaw/mcporter). The result contains your password, so don't share it |

`repair.sh` needs to know how to tell that your server is well:

```bash
SYNAPSE_REPAIR_READY_URL=http://127.0.0.1:40080/ready bash scripts/repair.sh
```

Use the address and port of the server that is running. The old one keeps running while the new
one is built. If the new one doesn't answer, the old one comes back. The script refuses to start
if the server isn't well now, or if Synapse runs both in Docker and with systemd.

## Build, install and update

| Script | Recipe | What it does |
|---|---|---|
| `install.sh` | | Starts `install.sh` in the main folder. That one downloads Synapse, checks it and puts it in `~/.local/bin` |
| `build-web.sh` | `just build-web` | Builds the web page into `apps/web/out/` |
| `web-watch.sh` | `just web-watch` | Builds the web page again at every change. Needs `watchexec` |
| `generate-native-plugins.py` | | Makes `plugins/synapse/claude` and `plugins/synapse/codex`, with their READMEs, from the skill |
| `bump-version.sh` | | Sets a new version in every file, such as `bump-version.sh patch`. Releases do this by themselves |
| `sync-cargo.sh` | | Copies `Cargo.lock` into a plugin's data folder |
| `refresh-docs.sh` | `just refresh-docs` | Downloads copies of other projects' docs into `docs/references/`, which git ignores. `--dry-run` only says what it would do, and `--skip-crawl` or `--skip-repomix` do half |

When you add or change a script, change this page too. A check fails if you don't.
