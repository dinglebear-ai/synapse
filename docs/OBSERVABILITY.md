---
title: "Observability"
created: 2026-05-22
updated: 2026-07-30
---

---
title: "Observability"
doc_type: "guide"
status: "active"
owner: "synapse"
audience:
  - "contributors"
  - "agents"
scope: "synapse"
source_of_truth: true
upstream_refs:
  - "docs/PATTERNS.md"
last_reviewed: "2026-07-27"
---

# Observability

Synapse exposes fast, redacted status surfaces for humans, agents, and deployment automation. Design principle: glass house, not black box.

## HTTP endpoints

| Endpoint | Auth | Purpose |
|---|---|---|
| `GET /health` | Public | Fast local process liveness only. |
| `GET /ready` | Public | Bounded host-topology loading readiness; not a remote connectivity probe. |
| `GET /status` | Public | Local redacted runtime metadata. |
| `GET /metrics` | Bearer | Prometheus-compatible metrics (optional). |
| `/mcp` | Auth policy | MCP Streamable HTTP endpoint. |
| `/v1/synapse` | Auth policy | REST action dispatch. |

`/health` remains a constant-time liveness response with no topology or database calls. `/ready` performs the bounded topology check. Public probes are outside the operational concurrency limiter, so overload shedding on MCP/REST traffic does not make the service appear dead.

## /health response shape

```json
{
  "status": "ok",
  "version": "0.1.0",
  "uptime_secs": 3600,
  "upstream": {
    "reachable": true,
    "latency_ms": 12
  }
}
```

## /status response shape

```json
{
  "status": "ok",
  "server": "synapse",
  "version": "0.1.0",
  "transport": "http"
}
```

Omit secrets, credentials, upstream URLs, and upstream health details from the public route.

## MCP status action

`scout` and `flux` read actions may expose service or host status data appropriate for authenticated MCP/REST action callers. Keep them redacted, but do not assume they have the same contract as the public `/status` route.

## Logging

Two destinations simultaneously — console and file:

| Destination | Format | Writer |
|---|---|---|
| Console (stderr) | Human-readable, Aurora colors | `tracing_subscriber::fmt` with `AuroraFormatter` |
| File (`${SYNAPSE_HOME:-~/.synapse}/logs/synapse.log`) | Structured JSON | rotating `tracing_subscriber::fmt::json()` writer |

Use `RUST_LOG` to control log level:

```bash
RUST_LOG=info,rmcp=warn synapse serve
```

The active file rotates at 10 MiB with three retained archives (`synapse.log.1` through `.3`). Set `LOG_FORMAT=json` or `RUST_LOG_FORMAT=json` to make stderr JSON as well; the file sink is always JSON in HTTP server mode. Stdio and one-shot CLI modes remain stderr-only so MCP stdout stays clean.

Aurora console color palette (ANSI 256): `SERVICE_NAME=211` (pink), `ACCENT_PRIMARY=39` (blue), `SUCCESS=115` (teal), `WARN=180` (amber), `ERROR=174` (muted red). Respect `NO_COLOR`; force color with `FORCE_COLOR`.

Console log format:

```
2026-06-12T14:32:05Z  INFO  MCP tool call  tool=scout  action=nodes  elapsed_ms=12
2026-06-12T14:32:15Z ERROR  upstream failed  tool=flux  action=docker.info  error="connection refused"
```

File log format:

```json
{"timestamp":"2026-06-12T14:32:05Z","level":"INFO","message":"MCP tool call","tool":"scout","action":"nodes","elapsed_ms":12}
```

## Tracing spans

Wrap every external call:

```rust
async fn list_things(&self) -> Result<Value> {
    let span = tracing::info_span!("upstream.list_things");
    let _guard = span.enter();
    tracing::debug!(url = %self.base_url, "calling upstream");
    let result = self.client.list_things().await;
    match &result {
        Ok(v)  => tracing::debug!(count = v.as_array().map(|a| a.len()).unwrap_or(0), "ok"),
        Err(e) => tracing::warn!(error = %e, "upstream call failed"),
    }
    result
}
```

## Runtime freshness

`just runtime-current` checks whether the running Docker/systemd instance matches the current artifact. Use it after deploys and when debugging stale behavior.

## Agent-first diagnostics

Errors must say what failed, what was expected, and the next command to run. Avoid opaque `internal error` responses. See `docs/PATTERNS.md` §39 and §40 for error structure and token-discipline patterns.
