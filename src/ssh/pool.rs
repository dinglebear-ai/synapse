//! SSH session pool — one multiplexed `openssh::Session` per host.
//!
//! `SshPool` hands out `Arc<PooledSession>` handles, connecting (and caching)
//! on first use and lazily reconnecting after passive-health eviction.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use async_trait::async_trait;
use dashmap::DashMap;
use openssh::{KnownHosts, Session, SessionBuilder};
use tokio::sync::{OnceCell, Semaphore};

use crate::synapse::HostConfig;

use super::{
    CONNECT_TIMEOUT, CommandOutput, DEFAULT_EXEC_PERMITS, EVICTION_INTERVAL, IDLE_TIMEOUT,
    SERVER_ALIVE_INTERVAL, SshExecutor,
};

/// A fixed epoch for converting `Instant` durations to `u64` nanoseconds.
///
/// `Instant` is not representable as a number directly, so we measure all
/// timestamps as nanoseconds elapsed *since this anchor*. The anchor is
/// initialised lazily on first use (via `std::sync::OnceLock`) and remains
/// stable for the rest of the process lifetime.
fn instant_epoch() -> Instant {
    use std::sync::OnceLock;
    static EPOCH: OnceLock<Instant> = OnceLock::new();
    *EPOCH.get_or_init(Instant::now)
}

/// Convert an `Instant` to nanoseconds since [`instant_epoch`], saturating to
/// `u64::MAX` if the instant is implausibly far in the future.
fn instant_to_nanos(t: Instant) -> u64 {
    t.saturating_duration_since(instant_epoch())
        .as_nanos()
        .try_into()
        .unwrap_or(u64::MAX)
}

/// A pooled SSH session: one multiplexed `openssh::Session` plus the per-host
/// exec semaphore and a last-activity timestamp for idle eviction.
///
/// `last_used_nanos` stores nanoseconds since `instant_epoch` as an
/// [`AtomicU64`], replacing the former `std::sync::Mutex<Instant>`.  This is
/// lock-free and avoids mutex contention in async contexts (A-M4 / P-M5).
pub struct PooledSession {
    pub(super) session: Arc<Session>,
    pub(super) permits: Arc<Semaphore>,
    pub(super) last_used_nanos: AtomicU64,
}

impl PooledSession {
    pub(super) fn touch(&self) {
        self.last_used_nanos
            .store(instant_to_nanos(Instant::now()), Ordering::Relaxed);
    }

    pub(super) fn idle_for(&self, now: Instant) -> Duration {
        let last_nanos = self.last_used_nanos.load(Ordering::Relaxed);
        let now_nanos = instant_to_nanos(now);
        let age_nanos = now_nanos.saturating_sub(last_nanos);
        Duration::from_nanos(age_nanos)
    }

    /// Shared session handle for concurrent multiplexed exec / port forwarding.
    pub fn session(&self) -> Arc<Session> {
        Arc::clone(&self.session)
    }
}

/// Return a process-private directory for SSH ControlMaster sockets with mode
/// 0700. Preference order:
///
/// 1. `$XDG_RUNTIME_DIR/synapse/` (already 0700, owned by the current user)
/// 2. `<temp_dir>/synapse-<pid>/` created with mode 0700
///
/// The directory is created on first call and reused thereafter. Using a
/// process-private path prevents other local users from connecting through our
/// ControlMaster socket.
fn control_dir() -> Result<std::path::PathBuf> {
    super::runtime_subdir("control")
}

/// Build the SSH destination string (`[user@]host`) and apply config to the
/// builder. `ssh_port`/`ssh_config_path` override `~/.ssh/config` defaults.
///
/// `own_known_hosts` says that the SSH config names known-hosts files for this
/// host. They are then left alone, because an option given here would win.
fn configure_builder(host: &HostConfig, own_known_hosts: bool) -> Result<(SessionBuilder, String)> {
    let ctrl_dir = control_dir()?;

    let mut builder = SessionBuilder::default();
    builder
        .known_hosts_check(KnownHosts::Strict)
        .control_directory(ctrl_dir)
        .connect_timeout(CONNECT_TIMEOUT)
        .server_alive_interval(SERVER_ALIVE_INTERVAL);

    if let Some(user) = &host.ssh_user {
        builder.user(user.clone());
    }
    // Prefer an explicit ssh_port; fall back to the generic `port` field.
    if let Some(port) = host.ssh_port.or(host.port) {
        builder.port(port);
    }
    if let Some(key) = &host.ssh_key_path {
        builder.keyfile(key);
    }
    if let Some(cfg) = &host.ssh_config_path {
        builder.config_file(cfg);
        let known_hosts = std::path::Path::new(cfg)
            .parent()
            .map(|dir| dir.join("known_hosts"));
        if let Some(path) = known_hosts.filter(|_| !own_known_hosts) {
            builder.user_known_hosts_file(path);
        }
    }

    let destination = if host.ssh_config_path.is_some() {
        host.name.clone()
    } else {
        host.host.clone()
    };

    Ok((builder, destination))
}

/// Does the SSH config at `config` set `UserKnownHostsFile` for `alias`?
///
/// `ssh -G` prints the settings that `ssh` would use, so `Match` and `Include`
/// count too. When it can't be asked, the answer is no.
async fn names_known_hosts(config: &str, alias: &str) -> bool {
    let output = tokio::process::Command::new("ssh")
        .args(["-G", "-F", config, "--", alias])
        .stdin(std::process::Stdio::null())
        .kill_on_drop(true)
        .output()
        .await;
    output.is_ok_and(|output| {
        output.status.success() && sets_known_hosts(&String::from_utf8_lossy(&output.stdout))
    })
}

/// Read the answer of `ssh -G`. Without a setting, it names OpenSSH's default
/// pair, `~/.ssh/known_hosts` and `~/.ssh/known_hosts2`.
pub(super) fn sets_known_hosts(settings: &str) -> bool {
    settings
        .lines()
        .find_map(|line| line.strip_prefix("userknownhostsfile "))
        .is_some_and(|files| {
            let files: Vec<&str> = files.split_whitespace().collect();
            !matches!(files[..], [first, second]
                if first.ends_with("/.ssh/known_hosts") && second.ends_with("/.ssh/known_hosts2"))
        })
}

/// Connect to `host` with the locked 5s outer timeout. Honors the builder
/// `ConnectTimeout` too, but the outer `tokio::time::timeout` is authoritative.
pub(crate) async fn connect(host: &HostConfig) -> Result<Session> {
    let fut = async {
        let own_known_hosts = match &host.ssh_config_path {
            Some(config) => names_known_hosts(config, &host.name).await,
            None => false,
        };
        let (builder, destination) = configure_builder(host, own_known_hosts)?;
        builder.connect(&destination).await.map_err(|error| {
            // OpenSSH's own messages have line breaks in them.
            let cause = format!("{:#}", anyhow::Error::new(error));
            let cause = cause.split_whitespace().collect::<Vec<_>>().join(" ");
            anyhow!("ssh connect to {} failed: {cause}", host.name)
        })
    };
    match tokio::time::timeout(CONNECT_TIMEOUT, fut).await {
        Ok(result) => result,
        Err(_) => bail!(
            "ssh connect to {} timed out after {}s",
            host.name,
            CONNECT_TIMEOUT.as_secs()
        ),
    }
}

/// Per-host SSH session pool. One `Arc<Session>` per host, multiplexed.
///
/// The inner map value is `Arc<OnceCell<Arc<PooledSession>>>`. The `OnceCell`
/// acts as a per-key init guard: concurrent tasks that miss the fast path all
/// share the *same* cell and only one of them runs `connect()`; the rest wait
/// on the already-in-flight future instead of each opening a 5s connect race.
///
/// Invalidation replaces the cell entirely (removes the key), so the next
/// checkout inserts a fresh cell and reconnects cleanly.
pub struct SshPool {
    /// Map from pool key → init cell. A cell is present ↔ a connect is in
    /// flight or already succeeded. A missing key means "not yet connected or
    /// evicted."
    sessions: DashMap<String, Arc<OnceCell<Arc<PooledSession>>>>,
    exec_permits: usize,
}

impl SshPool {
    pub fn new() -> Self {
        Self::with_permits(DEFAULT_EXEC_PERMITS)
    }

    pub fn with_permits(exec_permits: usize) -> Self {
        Self {
            sessions: DashMap::new(),
            exec_permits: exec_permits.max(1),
        }
    }

    /// Pool key includes every transport-affecting topology and credential field.
    fn key(host: &HostConfig) -> String {
        host.connection_key()
    }

    /// Hand out the shared session for `host`, connecting (and caching) on
    /// first use or after a passive-health eviction.
    ///
    /// Concurrent calls for the same key share a single `OnceCell` — only one
    /// initiates a `connect()` and the others wait for it, eliminating the
    /// K×5s duplicate-connect race on a cold cache miss.
    ///
    /// NOTE: DashMap guards are never held across `.await`. The cell Arc is
    /// cloned out and the guard dropped before any async work begins.
    pub async fn checkout(&self, host: &HostConfig) -> Result<Arc<PooledSession>> {
        let key = Self::key(host);

        // Get-or-insert the cell for this key. Drop the DashMap guard
        // immediately after cloning the Arc — never hold it across await.
        let cell: Arc<OnceCell<Arc<PooledSession>>> = {
            use dashmap::mapref::entry::Entry;
            match self.sessions.entry(key.clone()) {
                Entry::Occupied(o) => Arc::clone(o.get()),
                Entry::Vacant(v) => {
                    let cell = Arc::new(OnceCell::new());
                    v.insert(Arc::clone(&cell));
                    cell
                }
            }
        };

        // `get_or_try_init` guarantees exactly one `connect()` per cell across
        // concurrent callers. Additional callers await the shared future.
        let exec_permits = self.exec_permits;
        let pooled = match cell
            .get_or_try_init(|| async move {
                let session = connect(host).await?;
                Ok::<Arc<PooledSession>, anyhow::Error>(Arc::new(PooledSession {
                    session: Arc::new(session),
                    permits: Arc::new(Semaphore::new(exec_permits)),
                    last_used_nanos: AtomicU64::new(instant_to_nanos(Instant::now())),
                }))
            })
            .await
        {
            Ok(pooled) => pooled,
            Err(e) => {
                // Connect failed: `OnceCell` resets itself, but the empty cell
                // would linger in the map until the next sweep (including cancelled
                // cells). Drop it so `len()`/metrics don't count a ghost entry
                // and the next checkout starts fresh — but only if it's still
                // our uninitialised cell (another task may have raced a success).
                self.sessions.remove_if(&key, |_, c| {
                    c.get().is_none() && Arc::ptr_eq(c, &cell) && Arc::strong_count(c) == 2
                });
                return Err(e);
            }
        };

        pooled.touch();
        Ok(Arc::clone(pooled))
    }

    /// Drop a host's session from the pool (passive health: called on command
    /// failure so the next checkout reconnects).
    ///
    /// Removes the cell entirely so the next `checkout` inserts a fresh one
    /// and triggers a new `connect()`.
    pub fn invalidate(&self, host: &HostConfig) {
        let key = Self::key(host);
        if let Some((_, cell)) = self.sessions.remove(&key)
            && let Some(pooled) = take_initialized(cell)
        {
            spawn_close(pooled);
        }
    }

    /// Number of cached session cells (pool stats / test assertions).
    ///
    /// A cell is counted even while the connect is still in flight; the count
    /// drops to zero only after `invalidate` / `evict_idle` / `shutdown`.
    pub fn len(&self) -> usize {
        self.sessions.len()
    }

    pub fn is_empty(&self) -> bool {
        self.sessions.is_empty()
    }

    /// Evict sessions idle longer than [`IDLE_TIMEOUT`] as of `now`.
    ///
    /// Directly callable so the idle-eviction unit test can drive it after
    /// `tokio::time::advance` instead of waiting on the spawned interval.
    pub fn evict_idle(&self, now: Instant) {
        // A checkout always holds a cell Arc while connecting. A map-only
        // empty cell means the last future was cancelled. Recheck under lock.
        let stale: Vec<_> = self
            .sessions
            .iter()
            .filter(|entry| {
                Arc::strong_count(entry.value()) == 1
                    && entry
                        .value()
                        .get()
                        .is_none_or(|p| p.idle_for(now) >= IDLE_TIMEOUT)
            })
            .map(|entry| (entry.key().clone(), Arc::clone(entry.value())))
            .collect();
        for (key, expected) in stale {
            if let Some((_, cell)) = self.sessions.remove_if(&key, |_, c| {
                Arc::ptr_eq(c, &expected)
                    && Arc::strong_count(c) == 2
                    && c.get().is_none_or(|p| p.idle_for(now) >= IDLE_TIMEOUT)
            }) {
                drop(expected);
                if let Some(pooled) = take_initialized(cell) {
                    spawn_close(pooled);
                }
            }
        }
    }

    /// Close every cached session. Call from `main.rs` on shutdown.
    pub async fn shutdown(&self) {
        let keys: Vec<String> = self.sessions.iter().map(|e| e.key().clone()).collect();
        for key in keys {
            if let Some((_, cell)) = self.sessions.remove(&key)
                && let Some(pooled) = take_initialized(cell)
                && let Ok(pooled) = Arc::try_unwrap(pooled)
                && let Ok(session) = Arc::try_unwrap(pooled.session)
            {
                let _ = session.close().await;
            }
        }
    }

    /// Spawn the background idle-eviction task. Returns the join handle so the
    /// caller can abort it on shutdown.
    pub fn spawn_eviction_task(self: &Arc<Self>) -> tokio::task::JoinHandle<()> {
        let pool = Arc::clone(self);
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(EVICTION_INTERVAL);
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                interval.tick().await;
                pool.evict_idle(Instant::now());
            }
        })
    }
}

impl Default for SshPool {
    fn default() -> Self {
        Self::new()
    }
}

fn take_initialized(cell: Arc<OnceCell<Arc<PooledSession>>>) -> Option<Arc<PooledSession>> {
    Arc::try_unwrap(cell).ok()?.into_inner()
}

/// Best-effort detached close of a pooled session (used when we can't await).
fn spawn_close(pooled: Arc<PooledSession>) {
    tokio::spawn(async move {
        if let Ok(session) = Arc::try_unwrap(pooled)
            && let Ok(session) = Arc::try_unwrap(session.session)
        {
            let _ = session.close().await;
        }
    });
}

#[async_trait]
impl SshExecutor for SshPool {
    async fn exec(&self, host: &HostConfig, program: &str, args: &[&str]) -> Result<CommandOutput> {
        // The shared executor is topology-aware: only an explicit Local
        // protocol executes on this machine. SSH targets using localhost or a
        // loopback address still go through OpenSSH with their configured port,
        // user, key, and namespace.
        if host.is_local() {
            return crate::runtime_budget::run_local_command(program, args, None).await;
        }

        let pooled = self.checkout(host).await?;

        // LOCKED: acquire the permit INSIDE this call (never before a spawn) to
        // avoid the deadlock where a permit is held across a task boundary.
        let _permit = pooled
            .permits
            .acquire()
            .await
            .context("ssh exec semaphore closed")?;

        // LOCKED INVARIANT: execvp-style, no `sh -c`. `arc_command` shell-escapes
        // the program name and each arg individually — args are passed as
        // discrete argv entries, never concatenated into a shell command line.
        let mut command = pooled.session().arc_command(program.to_string());
        for arg in args {
            command.arg(*arg);
        }
        command
            // Else it takes the input of this process, which over stdio is the
            // MCP client's connection.
            .stdin(openssh::Stdio::null())
            .stdout(openssh::Stdio::piped())
            .stderr(openssh::Stdio::piped());

        match crate::runtime_budget::with_operation_deadline(
            &format!("ssh command `{program}` on {}", host.name),
            async {
                let mut child = command.spawn().await?;
                let stdout = child
                    .stdout()
                    .take()
                    .ok_or_else(|| anyhow!("SSH stdout pipe unavailable"))?;
                let stderr = child
                    .stderr()
                    .take()
                    .ok_or_else(|| anyhow!("SSH stderr pipe unavailable"))?;
                let (stdout, stderr) = tokio::try_join!(
                    crate::runtime_budget::drain_bounded(
                        stdout,
                        crate::runtime_budget::SERVICE_TEXT_FIELD_BYTE_CAP,
                    ),
                    crate::runtime_budget::drain_bounded(
                        stderr,
                        crate::runtime_budget::SERVICE_TEXT_FIELD_BYTE_CAP,
                    ),
                )?;
                let status = child.wait().await?;
                Ok::<_, anyhow::Error>((stdout, stderr, status))
            },
        )
        .await
        {
            Ok((stdout, stderr, status)) => {
                pooled.touch();
                Ok(CommandOutput {
                    stdout,
                    stderr,
                    exit_code: status.code(),
                })
            }
            Err(e) => {
                // Passive health: mark the session dead so the next checkout
                // reconnects.
                drop(_permit);
                self.invalidate(host);
                Err(anyhow!("ssh exec `{program}` on {} failed: {e}", host.name))
            }
        }
    }

    async fn transfer_file(
        &self,
        source_host: &HostConfig,
        source_path: &str,
        dest_host: &HostConfig,
        dest_path: &str,
    ) -> Result<u64> {
        super::transfer::transfer_file(self, source_host, source_path, dest_host, dest_path).await
    }

    async fn run_python(
        &self,
        host: &HostConfig,
        program: &'static str,
        args: &[&str],
        max_bytes: usize,
        within: Duration,
    ) -> Result<Vec<u8>> {
        super::transfer::run_python(self, host, program, args, max_bytes, within).await
    }
}

#[cfg(test)]
#[path = "pool_tests.rs"]
mod eviction_tests;
