//! SSH transport layer for synapse.
//!
//! Provides an `SshSession` abstraction over the `openssh` crate covering
//! connection lifecycle, command execution, and unix-socket forwarding. This is
//! the bedrock for every remote operation: `scout` (remote exec/peek) and
//! `flux` (remote docker via forwarded socket).
//!
//! Design (locked decisions — see bead rmcp-template-3tt.1):
//!
//! - **openssh crate, process-mux backend.** Requires the `ssh` binary at
//!   runtime. Reuses `~/.ssh/config` and `~/.ssh/known_hosts` — no custom TOFU
//!   store. `KnownHosts::Strict` rejects unknown/changed host keys (MITM).
//! - **5s connect timeout** via `tokio::time::timeout` wrapping the connect.
//!   This is the authoritative guard against a black-holed host stalling fanout
//!   for the 75s TCP RTO (the builder's `ConnectTimeout` does not cover all
//!   hang modes).
//! - **One `Arc<Session>` per host.** openssh ControlMaster multiplexes, so a
//!   pool of N control sockets gives no concurrency benefit. A single session
//!   is shared by all callers; a per-host `Semaphore` (default 8) caps
//!   concurrent `command()` invocations.
//! - **Passive health.** Sessions are marked dead on command failure and lazily
//!   reconnected on next checkout. A background task evicts sessions idle > 5
//!   minutes. No active liveness probe.
//! - **execvp-style exec only.** Commands run as `session.command(prog).arg(..)`
//!   — never `sh -c`. LOCKED INVARIANT.
//! - **Forwarded unix sockets** live in an owner-only runtime directory, are
//!   chmod 0600, and are removed on drop. A startup sweep removes stale sockets
//!   whose owning pid is dead.

use std::time::Duration;

use anyhow::{Context, Result, bail};
use async_trait::async_trait;

use crate::synapse::HostConfig;

pub mod forward;
pub mod known_hosts;
pub mod pool;
pub mod transfer;

pub use forward::{ForwardedSocket, forward_socket_path};
pub use known_hosts::{
    scan_known_hosts_wildcards, sweep_stale_sockets, sweep_stale_sockets_in,
    warn_on_known_hosts_wildcards,
};
pub use pool::{PooledSession, SshPool};

// Re-export internal helpers needed by ssh_tests.rs via `use super::*`.
#[cfg(test)]
pub(crate) use known_hosts::{parse_socket_pid, pid_is_alive};
#[cfg(test)]
pub(crate) use pool::connect;

/// Hard ceiling on how long a single SSH connect may take.
///
/// HARD BLOCKER (perf-oracle, HIGH): without this, one unreachable host stalls
/// the whole fanout for the 75s TCP retransmission timeout.
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

/// `ServerAliveInterval` — keeps NAT/VPN paths from idling out the control
/// connection.
pub const SERVER_ALIVE_INTERVAL: Duration = Duration::from_secs(15);

/// Default per-host concurrent-exec cap.
pub const DEFAULT_EXEC_PERMITS: usize = 8;

/// Sessions untouched for longer than this are evicted by the background task.
pub const IDLE_TIMEOUT: Duration = Duration::from_secs(5 * 60);

/// Background eviction sweep interval.
pub const EVICTION_INTERVAL: Duration = Duration::from_secs(60);

/// Remote docker socket that forwarded sockets connect to.
pub const REMOTE_DOCKER_SOCKET: &str = "/var/run/docker.sock";

/// Create an owner-only runtime subdirectory shared by SSH control and forward
/// sockets. This avoids creating privileged daemon sockets directly in the
/// world-writable `/tmp` namespace.
pub(crate) fn runtime_subdir(name: &str) -> Result<std::path::PathBuf> {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};

    let uid = rustix::process::geteuid().as_raw();
    let base = std::env::var_os("XDG_RUNTIME_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join(format!("synapse-{uid}")));
    let dir = base.join("synapse").join(name);
    std::fs::create_dir_all(&dir)
        .with_context(|| format!("create runtime directory {}", dir.display()))?;
    let metadata = std::fs::metadata(&dir)?;
    if metadata.uid() != uid {
        bail!(
            "runtime directory {} is not owned by uid {uid}",
            dir.display()
        );
    }
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))
        .with_context(|| format!("chmod 0700 runtime directory {}", dir.display()))?;
    Ok(dir)
}

/// The output of a single remote command.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandOutput {
    pub stdout: String,
    pub stderr: String,
    pub exit_code: Option<i32>,
}

impl CommandOutput {
    pub fn success(&self) -> bool {
        self.exit_code == Some(0)
    }

    pub fn require_success(self, operation: &str) -> Result<Self> {
        if let Some(message) =
            command_failure_diagnostic(operation, self.exit_code, &self.stdout, &self.stderr)
        {
            bail!(message);
        }
        Ok(self)
    }
}

/// Build a terminal- and log-safe diagnostic for a failed subprocess.
///
/// Keeping this here ensures local, SSH, and fanout callers apply the same
/// control-character escaping and output bounds.
pub(crate) fn command_failure_diagnostic(
    operation: &str,
    exit_code: Option<i32>,
    stdout: &str,
    stderr: &str,
) -> Option<String> {
    if exit_code == Some(0) {
        return None;
    }

    let operation = sanitize_diagnostic(operation.trim(), 128);
    let operation = if operation.is_empty() {
        "operation"
    } else {
        &operation
    };
    let exit = exit_code.map_or_else(|| "unknown".to_owned(), |code| code.to_string());
    let detail = if stderr.trim().is_empty() {
        stdout.trim()
    } else {
        stderr.trim()
    };
    if detail.is_empty() {
        return Some(format!("{operation} failed with exit code {exit}"));
    }
    let detail = sanitize_diagnostic(detail, 512);
    Some(format!(
        "{operation} failed with exit code {exit}: {detail}"
    ))
}

fn sanitize_diagnostic(input: &str, max_len: usize) -> String {
    let mut output = String::new();
    let mut truncated = false;
    for character in input.chars() {
        let escaped = if character.is_control() {
            character.escape_default().to_string()
        } else {
            character.to_string()
        };
        if output.len().saturating_add(escaped.len()) > max_len {
            truncated = true;
            break;
        }
        output.push_str(&escaped);
    }
    if truncated {
        output.push('…');
    }
    output
}

/// Object-safe SSH executor — the seam downstream beads (scout, flux) depend on.
///
/// Tests provide a mock impl so they never need a live `ssh` server.
#[async_trait]
pub trait SshExecutor: Send + Sync {
    /// Run `program` with `args` on the host (execvp-style — no shell).
    async fn exec(&self, host: &HostConfig, program: &str, args: &[&str]) -> Result<CommandOutput>;

    /// Copy one descriptor-confined file between managed hosts. Implementations
    /// that do not support transfer fail closed rather than spawning ambient
    /// `scp` with unverified configuration.
    async fn transfer_file(
        &self,
        _source_host: &HostConfig,
        _source_path: &str,
        _dest_host: &HostConfig,
        _dest_path: &str,
    ) -> Result<u64> {
        bail!("file transfer is not supported by this SSH executor")
    }

    /// Run a fixed Python program on the host and return the bytes it writes,
    /// or an error if there are more than `max_bytes` or it takes longer than `within`. `args` are separate argv
    /// entries and never become part of the program.
    async fn run_python(
        &self,
        _host: &HostConfig,
        _program: &'static str,
        _args: &[&str],
        _max_bytes: usize,
        _within: std::time::Duration,
    ) -> Result<Vec<u8>> {
        bail!("running a program is not supported by this SSH executor")
    }
}

#[cfg(test)]
#[path = "ssh_tests.rs"]
mod tests;
