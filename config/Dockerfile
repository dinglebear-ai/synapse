# syntax=docker/dockerfile:1.7
# =============================================================================
# Dockerfile — Template for building an rmcp-based MCP server
#
# TEMPLATE: Replace all occurrences of "example" with your binary name.
#           The binary name must match Cargo.toml [[bin]] name = "example".
#
# Key substitutions:
#   "example"              → your binary name (e.g. "myservice")
#   "example-cargo-*"      → your cache mount IDs (e.g. "myservice-cargo-*")
#   "example-mcp"          → your systemd/Docker service name
#   EXPOSE 40080            → your port (must match config.toml [mcp] port)
#   HEALTHCHECK port 40080  → same as EXPOSE
#   CMD ["example", ...]   → your binary name
#
# Build stages:
#   builder  — Rust compilation with BuildKit cache mounts (fast incremental builds)
#   runtime  — Minimal Debian image with only the binary + curl for health checks
# =============================================================================

# ── Stage 1: Web assets ───────────────────────────────────────────────────────
# Build the static Next.js export inside Docker so fresh clones do not need a
# pre-existing ignored apps/web/out/ directory.
# DIGEST-PIN: Refresh with:
#   docker pull node:26-bookworm-slim
#   docker inspect --format '{{index .RepoDigests 0}}' node:26-bookworm-slim
# Then replace the tag below with:
#   FROM node@sha256:<digest> AS web  # node:26-bookworm-slim
# node:26.5.0-bookworm-slim
FROM node@sha256:2d49d876e96237d76de412761cf05dbfe5aee325cc4406a4d41d5824c5bb8beb AS web

WORKDIR /app/apps/web

COPY apps/web/package.json apps/web/pnpm-lock.yaml apps/web/pnpm-workspace.yaml ./
RUN npm install -g "$(node -p "require('./package.json').packageManager")" && \
    pnpm install --frozen-lockfile

COPY apps/web/ ./
RUN pnpm build

# ── Stage 2: Docker CLI runtime assets ────────────────────────────────────────
# Compose operations intentionally use the official Docker CLI. Copying it from
# the CLI image avoids installing a daemon in Synapse.
# docker:cli, resolved 2027-01-02
FROM docker@sha256:cc8dfc3346c62e18fef4a763004e6a4a09edbe23c2796b5a531bc416fea27439 AS docker-cli

# The Compose and Buildx plugins are built here from Docker's own release tags.
# The newest official binaries (Compose 5.8.1, Buildx 0.39.1) contain Go and Go
# libraries with known, fixed security problems, which the release scan refuses.
# Go back to copying the plugins from docker:cli once its own copies pass.
# golang:1.27.5-bookworm, resolved 2027-01-02
FROM golang@sha256:d545147393d9f53226bb60624f0f53a6173493c9d3eb456ec800e15b9152036e AS docker-plugins

ENV CGO_ENABLED=0 GOFLAGS=-mod=mod
RUN set -eu; \
    git init -q /src/compose; cd /src/compose; \
    git fetch -q --depth 1 https://github.com/docker/compose 60046ef6022f64924562cb01806aaee0353ea5a1; \
    git checkout -q FETCH_HEAD; \
    go get golang.org/x/net@v0.64.0; \
    go build -trimpath -ldflags "-s -w -X github.com/docker/compose/v5/internal.Version=v5.8.1" \
      -o /out/docker-compose ./cmd
RUN set -eu; \
    git init -q /src/buildx; cd /src/buildx; \
    git fetch -q --depth 1 https://github.com/docker/buildx 334b63fe2bb0f0e89a8fd067704a0d113f57ec25; \
    git checkout -q FETCH_HEAD; \
    go get golang.org/x/net@v0.64.0 github.com/moby/go-archive@v0.3.0; \
    go build -trimpath -ldflags "-s -w -X github.com/docker/buildx/version.Package=github.com/docker/buildx -X github.com/docker/buildx/version.Version=v0.39.1 -X github.com/docker/buildx/version.Revision=334b63fe2bb0f0e89a8fd067704a0d113f57ec25" \
      -o /out/docker-buildx ./cmd/buildx

# ── Stage 3: Builder ──────────────────────────────────────────────────────────
# DIGEST-PIN: Refresh with:
#   docker pull rust:1.99.1-slim-bookworm
#   docker inspect --format '{{index .RepoDigests 0}}' rust:1.99.1-slim-bookworm
# Then replace the tag below with:
#   FROM rust@sha256:<digest> AS builder  # rust:1.99.1-slim-bookworm
# rust:1.99.1-slim-bookworm
FROM rust@sha256:f2c004e3d2d8b547e8cf7ffbc29205385f4e71d23e53e4e383065db5e9f822cd AS builder

WORKDIR /app

# Install build dependencies.
# pkg-config and libssl-dev are needed for openssl-sys (used by reqwest/lab-auth).
# TEMPLATE: Add other system deps your crates need (e.g. libpq-dev for postgres).
RUN apt-get update && apt-get install -y pkg-config libssl-dev && rm -rf /var/lib/apt/lists/*

# ── Workspace manifests ──────────────────────────────────────────────────────
# Preserve the exact workspace membership recorded in Cargo.lock. The xtask
# placeholder is sufficient to resolve the lockfile; only Synapse is built.
COPY Cargo.toml Cargo.lock ./
COPY xtask/Cargo.toml xtask/Cargo.toml
RUN mkdir -p xtask/src && printf 'fn main() {}\n' > xtask/src/main.rs

# ── Application build ─────────────────────────────────────────────────────────
# Compile only actual source. BuildKit target/registry mounts retain compiled
# dependencies without a stub library whose fingerprint could be reused.
COPY src/ src/
COPY docs/generated/openapi.json docs/generated/openapi.json
# Embed the Next.js static export built in the web stage.
COPY --from=web /app/apps/web/out/ apps/web/out/
RUN --mount=type=cache,id=synapse-cargo-registry,target=/usr/local/cargo/registry,sharing=locked \
    --mount=type=cache,id=synapse-cargo-git,target=/usr/local/cargo/git,sharing=locked \
    --mount=type=cache,id=synapse-cargo-target,target=/app/target,sharing=locked \
    cargo build --release --locked -p synapse && \
    cp target/release/synapse /usr/local/bin/synapse

# ── Stage 4: Runtime ──────────────────────────────────────────────────────────
# Minimal Debian image — no Rust toolchain, no build tools.
# Runtime includes TLS/health tooling, OpenSSH, Python 3, and the Docker CLI
# plus Compose plugin required by advertised Scout and Flux operations.
# DIGEST-PIN: Update quarterly with:
#   docker pull debian:bookworm-slim
#   docker inspect --format '{{index .RepoDigests 0}}' debian:bookworm-slim
# Then replace the tag below with:
#   FROM debian@sha256:<digest>  # debian:bookworm-slim YYYY-MM-DD
# debian:bookworm-slim, resolved 2027-01-02
FROM debian@sha256:8fc23199a66929a35c183c2592c022cd5a99f07fd512fc0e1b9cee4b7329fe2c

# Install runtime dependencies:
#   ca-certificates — TLS certificate verification for outbound HTTPS calls
#   curl            — used by HEALTHCHECK
#   gosu            — privilege drop in entrypoint.sh (exec as UID 1000:1000)
#   openssh-client  — required by the openssh crate's native-mux backend
#
# TEMPLATE: Add other runtime libraries your binary needs (e.g. libssl1.1 if not
#           statically linked). Alpine users: replace gosu with su-exec and update
#           entrypoint.sh accordingly.
RUN apt-get update && \
    apt-get install -y --no-install-recommends \
        ca-certificates \
        curl \
        findutils \
        gosu \
        iproute2 \
        openssh-client \
        procps \
        python3 && \
    rm -rf /var/lib/apt/lists/*

# Flux Compose invokes `docker compose`; Scout's descriptor-confined remote
# wrappers use Python 3. Copy only the CLI and its plugins, never the daemon.
COPY --from=docker-cli /usr/local/bin/docker /usr/local/bin/docker
COPY --from=docker-plugins /out/ /usr/local/libexec/docker/cli-plugins/

# TEMPLATE: Replace "example" with your binary name in both COPY and target path.
COPY --from=builder /usr/local/bin/synapse /usr/local/bin/synapse

# Wire in the entrypoint.
# TEMPLATE: entrypoint.sh lives at the repo root. It runs as root, fixes /data
#           permissions, validates env vars, then exec's as UID 1000:1000.
COPY entrypoint.sh /entrypoint.sh
RUN chmod +x /entrypoint.sh

# Create a non-root user and group for the service.
# UID/GID 1000 matches the host user convention in docker-compose.yml.
# TEMPLATE: Replace "example" with your service name for the user/group.
RUN groupadd --gid 1000 synapse && \
    useradd --uid 1000 --gid synapse --no-create-home --shell /sbin/nologin synapse && \
    mkdir -p /data /home/synapse/.ssh && \
    chown -R synapse:synapse /data /home/synapse && \
    chmod 700 /home/synapse/.ssh

# HOME must be set explicitly: the service user is created with --no-create-home
# and neither gosu nor setpriv export HOME. Host topology auto-discovery in
# host_config.rs resolves ~/.ssh/config relative to HOME, so a deployment that
# bind-mounts the operator's SSH config (see docker-compose.prod.yml) lands it
# at /home/synapse/.ssh and is discovered automatically.
ENV HOME=/home/synapse
# The production root filesystem is read-only; Docker CLI state belongs on the
# writable /tmp tmpfs rather than under HOME.
ENV DOCKER_CONFIG=/tmp/docker-config

# Default log level. Override with RUST_LOG env var in docker-compose or at runtime.
ENV RUST_LOG=info

# TEMPLATE: Add other default env vars your binary needs.
# ENV EXAMPLE_MCP_HOST=0.0.0.0
# ENV EXAMPLE_MCP_PORT=3000

# NOTE: No USER directive here — entrypoint.sh drops to UID 1000:1000 via gosu.
# This allows entrypoint.sh to run as root (for chown /data) before execing the binary.
# Pattern §26 + §16 (USER 1000:1000 via entrypoint, not Dockerfile USER directive).

# TEMPLATE: Change to match your config.toml [mcp] port = 3000
EXPOSE 40080/tcp

# Health check hits /health (always unauthenticated in the rmcp-template design).
# TEMPLATE: Change port to match EXPOSE above.
HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 \
  CMD curl -sf http://localhost:40080/health || exit 1

# MCP registry label — used by Claude Code plugin discovery.
# TEMPLATE: Replace with your registry path: "tv.nashost/yourservice-mcp"
LABEL io.modelcontextprotocol.server.name="ai.dinglebear/synapse"

# Entrypoint handles permission setup and privilege drop.
# CMD is the default argument passed to entrypoint.sh.
# TEMPLATE: Replace "example" with your binary name.
ENTRYPOINT ["/entrypoint.sh"]
CMD ["serve", "mcp"]
