---
title: "Environment variables"
created: 2026-05-22
updated: 2026-07-30
---

---
title: "Environment Variables"
doc_type: "guide"
status: "active"
owner: "synapse"
audience:
  - "contributors"
  - "agents"
scope: "synapse"
source_of_truth: false
upstream_refs:
  - "src/config.rs"
last_reviewed: "2026-06-12"
---

# Environment variables

Synapse uses `SYNAPSE_*` variables for service configuration and
`SYNAPSE_MCP_*` variables for MCP server configuration.

## MCP HTTP server

| Variable | Default | Purpose |
|---|---:|---|
| `SYNAPSE_MCP_HOST` | `127.0.0.1` | Bind host for HTTP transport. Set `0.0.0.0` only with bearer or OAuth configured. |
| `SYNAPSE_MCP_PORT` | `40080` | Bind port for HTTP transport. |
| `SYNAPSE_MCP_SERVER_NAME` | `synapse` | MCP server name advertised to clients. |
| `SYNAPSE_MCP_NO_AUTH` | `false` | Disable local auth for loopback development only. |
| `SYNAPSE_NOAUTH` | `false` | Delegate auth/authz to a trusted upstream gateway on non-loopback binds. Requires network isolation so only the gateway can reach Synapse. |
| `SYNAPSE_MCP_ALLOW_DESTRUCTIVE` | `false` | Skip destructive-operation confirmation prompts. Startup refuses this on non-loopback binds. |
| `SYNAPSE_MCP_TOKEN` | unset | Static bearer token. Required for bearer-only mounted HTTP. |
| `SYNAPSE_MCP_ALLOWED_HOSTS` | unset | Extra accepted Host header values (comma-separated). |
| `SYNAPSE_MCP_ALLOWED_ORIGINS` | unset | Extra CORS origins (comma-separated). |
| `SYNAPSE_MCP_PUBLIC_URL` | unset | Public URL used for OAuth metadata endpoints. HTTPS is required except for loopback development URLs; userinfo is rejected. |
| `SYNAPSE_MCP_AUTH_MODE` | `bearer` | `bearer` or `oauth`. |
| `SYNAPSE_MCP_AUTH_SQLITE_PATH` | `/data/auth.db` | OAuth session/client database path. |
| `SYNAPSE_MCP_AUTH_KEY_PATH` | `/data/auth-jwt.pem` | OAuth JWT signing key path. |
| `SYNAPSE_MCP_AUTH_ACCESS_TOKEN_TTL_SECS` | `3600` | OAuth access-token TTL. |
| `SYNAPSE_MCP_AUTH_REFRESH_TOKEN_TTL_SECS` | `2592000` | OAuth refresh-token TTL. |
| `SYNAPSE_MCP_AUTH_CODE_TTL_SECS` | `300` | OAuth authorization-code TTL. |
| `SYNAPSE_MCP_AUTH_REGISTER_REQUESTS_PER_MINUTE` | `10` | OAuth dynamic-registration rate limit. |
| `SYNAPSE_MCP_AUTH_AUTHORIZE_REQUESTS_PER_MINUTE` | `60` | OAuth authorization rate limit. |
| `SYNAPSE_MCP_AUTH_DISABLE_STATIC_TOKEN_WITH_OAUTH` | `true` | Disable static bearer tokens when OAuth is active. |
| `SYNAPSE_MCP_AUTH_ALLOWED_REDIRECT_URIS` | unset | Extra OAuth redirect URI patterns (comma-separated). |
| `SYNAPSE_MCP_MAX_CONCURRENCY` | `50` | Maximum simultaneous in-flight requests on `/mcp`, `/v1/synapse`, `/activity`, and `/capabilities`. Excess requests receive HTTP 429 with `Retry-After`. Set to `0` to disable. `/health`, `/ready`, and `/status` are exempt. This is a global cap across all clients, not a per-client rate limit. |

## Host topology

| Variable | Purpose |
|---|---|
| `SYNAPSE_HOSTS_CONFIG` | Inline host topology as a JSON array; highest priority. |
| `SYNAPSE_CONFIG_FILE` | Path to a host config file; used when inline hosts are unset. |
| `SYNAPSE_HOME` | Override appdata directory. Defaults to `~/.synapse` outside containers and `/data` in containers. |

When no host topology variable is set, Synapse falls back to `~/.ssh/config` discovery. Host `protocol` is authoritative and defaults to `ssh` when omitted; local execution requires `protocol: "local"`. Recursive SSH `Include` dependencies are monitored for topology refresh.

## OAuth mode

Only required when `SYNAPSE_MCP_AUTH_MODE=oauth`:

| Variable | Purpose |
|---|---|
| `SYNAPSE_MCP_GOOGLE_CLIENT_ID` | Google OAuth client ID. |
| `SYNAPSE_MCP_GOOGLE_CLIENT_SECRET` | Google OAuth client secret. |
| `SYNAPSE_MCP_AUTH_ADMIN_EMAIL` | Initial/admin email allowed by the OAuth flow. |

## Docker runtime

| Variable | Purpose |
|---|---|
| `DOCKER_GID` | Host docker group id; required when the Docker socket is mounted. |
| `DOCKER_NETWORK` | Docker network name (default: `mcp`). |
| `SYNAPSE_VERSION` | Image tag to pull (default: `latest`); pin a release or `sha-<full-commit>` tag for production rollout and rollback. |
| `SYNAPSE_MCP_HOST_PORT` | Host port published to the container MCP port. |

## Logging

| Variable | Example | Purpose |
|---|---|---|
| `RUST_LOG` | `info,rmcp=warn` | Tracing filter. |
| `NO_COLOR` | `1` | Disable ANSI color in console logs. |
| `FORCE_COLOR` | `1` | Force ANSI color even when stderr is not a TTY. |
| `LOG_FORMAT` / `RUST_LOG_FORMAT` | `json` | Emit JSON to stderr. HTTP server mode also writes rotating JSON logs under `${SYNAPSE_HOME:-~/.synapse}/logs/`. |

## `.env` file structure

```bash
# .env — secrets, URLs, and deploy/runtime vars

# MCP auth
SYNAPSE_MCP_TOKEN=your_bearer_token_here

# OAuth (only when auth_mode=oauth in config.toml)
# SYNAPSE_MCP_AUTH_MODE=oauth
# SYNAPSE_MCP_PUBLIC_URL=https://synapse.example.com
# SYNAPSE_MCP_GOOGLE_CLIENT_ID=...
# SYNAPSE_MCP_GOOGLE_CLIENT_SECRET=...
# SYNAPSE_MCP_AUTH_ADMIN_EMAIL=admin@example.com

# Host topology
# SYNAPSE_CONFIG_FILE=/home/synapse/.synapse/hosts.json

# Docker runtime
DOCKER_GID=999
DOCKER_NETWORK=mcp
RUST_LOG=info
```

## Safety

`.env` and `.env.*` are ignored by `.gitignore` and blocked by `scripts/block-env-commits.sh`. Only `.env.example` belongs in git.

Non-secret settings usually go in `config.toml`; `.env` can override them for
deploy-time secrets, logging, and runtime interpolation. Existing process env
vars beat `.env`, and the appdata `.env` beats a current-directory `.env`.

Generate a bearer token:

```bash
just gen-token
# or: openssl rand -hex 32
```

See `docs/CONFIG.md` for the config loading pattern and auth policy details.

## OAuth token encryption

The upgraded authentication library requires `SYNAPSE_MCP_TOKEN_ENCRYPTION_KEY` in OAuth mode. Provision a 32-byte secret (for example, `openssl rand -hex 32`), store it securely in the server environment and keep it stable across restarts. Do not expose this key or regenerate it between runs. Bearer-only mode is unchanged.

`SYNAPSE_MCP_YOLO` is an alias of the existing loopback-only confirmation override `SYNAPSE_MCP_ALLOW_DESTRUCTIVE`. Both default off; if explicitly configured with conflicting values, startup fails. This alias does not grant authentication scopes or change binding restrictions or any existing protected operation policy.
