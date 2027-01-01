---
title: "Authentication"
created: 2026-05-22
updated: 2026-07-30
---

# Authentication

Synapse supports **static bearer tokens** and **OAuth 2.0** for the Streamable
HTTP MCP and REST surfaces. Stdio MCP is local-process transport and does not use
HTTP auth.

---

## Why two mechanisms?

**Bearer tokens** are for agents and automation. An agent sets
`Authorization: Bearer <token>` and makes calls. No browser, no redirect flow,
no session cookie, just a shared secret. Tokens are fast to issue
(`just gen-token`) and easy to rotate.

Static bearer tokens are deliberately granted `synapse:read` only. They cannot
authorize HTTP writes or destructive operations. Use OAuth JWTs carrying
`synapse:write`, or an external gateway that performs equivalent authorization,
for write access.

**OAuth** is for humans. It runs a browser-based Google OAuth flow, issues
short-lived JWTs, and maintains refresh tokens. This is the right choice when a
human user needs to grant access through a UI without seeing a raw token.

When both are configured, each request is accepted only when that credential
also satisfies the action scope. A static token remains read-only.

---

## Scopes

Mounted HTTP auth enforces Synapse scopes. Read actions require
`synapse:read`; write/destructive actions require `synapse:write`, which also
satisfies read checks. The `help` action is public.

---

## Configuring bearer token auth

```bash
# Generate a token
export SYNAPSE_MCP_TOKEN=$(openssl rand -hex 32)

# Or: just gen-token
```

Set `SYNAPSE_MCP_TOKEN` in your environment or `.env` file. Clients
authenticate with:

```
Authorization: Bearer <token>
```

The server validates the header on protected requests to `/mcp` and
`/v1/synapse`.

---

## Configuring OAuth

Set the following environment variables:

```bash
SYNAPSE_MCP_AUTH_MODE=oauth
SYNAPSE_MCP_PUBLIC_URL=https://synapse.example.com
SYNAPSE_MCP_GOOGLE_CLIENT_ID=...
SYNAPSE_MCP_GOOGLE_CLIENT_SECRET=...
SYNAPSE_MCP_AUTH_ADMIN_EMAIL=you@example.com
```

The server exposes standard OAuth discovery endpoints under `/mcp/.well-known/` that MCP clients can use for dynamic registration. Session cookies are disabled — all auth is via `Authorization` headers.

OAuth and bearer token auth can coexist. To disable static bearer tokens while
OAuth is active, set `disable_static_token_with_oauth = true` under
`[mcp.auth]` in `config.toml` or set
`SYNAPSE_MCP_AUTH_DISABLE_STATIC_TOKEN_WITH_OAUTH=true`.

---

## The startup guard

**The HTTP server will refuse to start if it is binding to a non-loopback address with no authentication configured.**

This is enforced by `server::resolve_auth_policy_kind()`. The exact error:

```
Refusing to bind MCP server to 0.0.0.0 without authentication.

Choose one of:
1. Bind to loopback:    SYNAPSE_MCP_HOST=127.0.0.1
2. Set a bearer token:  SYNAPSE_MCP_TOKEN=$(openssl rand -hex 32)
3. Enable OAuth:        SYNAPSE_MCP_AUTH_MODE=oauth (+ OAuth credentials)
4. Local no-auth dev:   SYNAPSE_MCP_HOST=127.0.0.1 SYNAPSE_MCP_NO_AUTH=true
5. Upstream gateway:    SYNAPSE_NOAUTH=true  (only if it enforces auth/authz)
```

The guard passes when any of the following is true:

| Condition | Variable | Notes |
|---|---|---|
| Loopback bind | `SYNAPSE_MCP_HOST=127.0.0.1` | Trust boundary is the network address |
| Bearer token set | `SYNAPSE_MCP_TOKEN=<token>` | Auth middleware enforces it |
| OAuth enabled | `SYNAPSE_MCP_AUTH_MODE=oauth` | Auth middleware enforces it |
| Auth disabled | `SYNAPSE_MCP_HOST=127.0.0.1` + `SYNAPSE_MCP_NO_AUTH=true` | Local dev; see below |
| Trusted gateway | `SYNAPSE_NOAUTH=true` | Gateway owns auth/authz and must be the only peer able to reach Synapse |

---

## Local development (no auth)

For local development, disable auth entirely:

```bash
just dev
# equivalent to: SYNAPSE_MCP_HOST=127.0.0.1 SYNAPSE_MCP_NO_AUTH=true cargo run -- serve mcp
```

`SYNAPSE_MCP_NO_AUTH=true` is accepted only on a loopback bind. It sets the
auth policy to `LoopbackDev`, removes the auth middleware, and requires no token
for local calls.

**Do not use this in production.**

---

## Upstream gateway / MCP proxy

An upstream gateway can provide defense in depth while Synapse keeps bearer or
OAuth enabled. In an isolated deployment where the gateway is the complete
trust boundary, set `SYNAPSE_NOAUTH=true`; Synapse then uses
`TrustedGatewayUnscoped` and bypasses local authentication and scope checks.
Firewall or Docker-network policy must ensure that only the gateway can reach
the Synapse port. Never publish that port directly in this mode.

---

## Stdio transport

The stdio transport (`synapse mcp`) bypasses all HTTP auth entirely. It is
`LoopbackDev`; the trust boundary is the OS pipe between parent and child
process. Scope checks are not enforced in stdio mode.

---

## Auth policy reference

The `AuthPolicy` enum in `src/server.rs` controls what the router does:

| Policy | When | Auth enforced? | Scope checks? |
|---|---|---|---|
| `LoopbackDev` | Loopback bind, or stdio mode. `SYNAPSE_MCP_NO_AUTH=true` also enables this policy for loopback development. | No | No |
| `TrustedGatewayUnscoped` | Non-loopback with `SYNAPSE_NOAUTH=true`; isolated upstream gateway is the trust boundary | Enforced upstream | Enforced upstream |
| `Mounted { auth_state: None }` | Bearer-only mode | Yes (token) | Yes |
| `Mounted { auth_state: Some(_) }` | OAuth mode (+ optional token) | Yes (OAuth / token) | Yes |

Public endpoints (`/health`, `/ready`, `/status`) are never gated by auth, regardless of policy. `/status` returns only local redacted runtime metadata.

## OAuth token encryption

The upgraded authentication library requires `SYNAPSE_MCP_TOKEN_ENCRYPTION_KEY` in OAuth mode. Provision a 32-byte secret (for example, `openssl rand -hex 32`), store it securely in the server environment and keep it stable across restarts. Do not expose this key or regenerate it between runs. Bearer-only mode is unchanged.

`SYNAPSE_MCP_YOLO` is an alias of the existing loopback-only confirmation override `SYNAPSE_MCP_ALLOW_DESTRUCTIVE`. Both default off; if explicitly configured with conflicting values, startup fails. This alias does not grant authentication scopes or change binding restrictions or any existing protected operation policy.
