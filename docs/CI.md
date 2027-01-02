---
title: "Checks and releases"
created: 2026-05-22
updated: 2027-01-02
---

# Checks and releases

## Before you push

```bash
just verify           # format, Clippy, compile, tests
just template-check   # the rules for the code, the plugins, the tool contract, scripts
just ci               # most of what GitHub runs, in one go
```

`just ci` skips a check if its program, such as `taplo` or `cargo-audit`, isn't installed.

## What GitHub runs

The files are in `.github/workflows/`. Some are short, and use the shared ones in
`dinglebear-ai/workflows`.

| File | When | What it does |
|---|---|---|
| `ci.yml` | Pull requests, and `main` | Format, Clippy and tests with Rust 1.99.1, the oldest version that must work. Also a build and tests on a Mac, coverage, a real SSH connection, the web page, TOML, the rules for the code, known security problems, the npm package, the Docker image |
| `repository-contract.yml` | Pull requests, and `main` | Checks that names, versions and descriptions agree in every file |
| `codeql.yml` | `main`, and every Wednesday | Looks for security problems |
| `dependabot-auto-merge.yml` | Pull requests of Dependabot | Merges small updates once the checks are green |
| `release-please.yml` | After `ci.yml` on `main` | Keeps a release pull request ready, and starts a release once it is merged |
| `release.yml` | A version tag, such as `v1.2.3` | Builds Synapse for Linux and Mac, and publishes the npm package and the entry in the MCP registry |
| `docker-publish.yml` | A version tag, or by hand for an existing one | Builds and publishes the Docker image |
| `mcp-registry.yml` | By hand | Sends the entry to the [MCP registry](MCP-REGISTRY-PUBLISH-GUIDE.md) again |

Tests must cover 65% of the lines. Raise that number when it goes up, and don't lower it to get
a pull request through.

On GitHub, the tests stop at the first failure and try a failed test up to 2 more times. On your
computer they run to the end, without a second try. The settings are in `.config/nextest.toml`.

`ci.yml` also fails when files that belong together don't change together:

| If you change | Also change |
|---|---|
| `scripts/` | `scripts/README.md` |
| `src/mcp/schemas.rs` | `docs/MCP_SCHEMA.md`, if `just schema-docs` changes it |
| `Justfile` | `lefthook.yml`, and the other way around |

A very large file fails too, unless it is in `scripts/blob-size-allowlist.txt`.

## Make a release

release-please writes `CHANGELOG.md` from the titles of merged pull requests, and collects the
changes in a pull request with the new version. Merging that does the rest:

1. release-please makes the version tag and a draft release.
2. `release.yml` builds the programs, signs off where they came from, and adds them to the draft
   with their checksums. Once all are there, it publishes the release.
3. It publishes the npm package and tries it. npm trusts this workflow by name, through the trusted
   publisher set for `@dinglebear/synapse` (repository `dinglebear-ai/synapse`, workflow
   `release.yml`), so there is no npm token.
4. Then it sends the entry to the MCP registry.

`docker-publish.yml` builds the image from the same tag. It refuses an image with a serious security
problem that already has a fix. `ci.yml` runs the same scan: it only shows the problems on most pull
requests, and stops a release pull request. Never move a tag.

Each release has these files, each with a `.sha256` beside it:

| System | Program | Archive |
|---|---|---|
| Linux, x86_64 | `synapse-linux-x86_64` | `synapse-x86_64.tar.gz` |
| Mac with Apple chip | `synapse-macos-arm64` | `synapse-macos-arm64.tar.gz` |

If a release stopped halfway, run it again for the same tag. It keeps the files that are
already published:

```bash
gh workflow run release.yml --repo dinglebear-ai/synapse --ref main -f tag_name=vX.Y.Z
```

If only the Docker image is missing, build it for the same tag. Use the newest version, because this
also moves the name `latest`:

```bash
gh workflow run docker-publish.yml --repo dinglebear-ai/synapse --ref main -f tag_name=vX.Y.Z
```

To check everything on your own computer first, run `just pre-release`. It runs the checks of
`just template-check`, compares versions and file sizes, looks for odd characters, runs
`just verify` and builds the program for the plugin.
