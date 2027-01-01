//! Compose project discovery, lister, and per-host discovery cache.
//!
//! This is the **discovery layer** for `flux.compose`: it finds compose projects
//! on a host (local or remote) and caches the merged view. It does **not** run
//! compose operations (up/down/restart/…) — that is B13, which consumes this
//! module's [`ComposeDiscovery`] engine.
//!
//! Design:
//!
//! - **Discovery sources, then merge.** Two sources feed the project list:
//!   1. `docker compose ls --format json` — authoritative for *running/known*
//!      projects (status, service count).
//!   2. A filesystem `find` over the host's `compose_search_paths` — finds
//!      *stopped* projects with no running containers.
//!
//!   Results merge keyed by project name; the docker-ls entry wins on conflict
//!   (it carries live status), but its empty config path is backfilled from the
//!   filesystem scan when available.
//! - **All commands go over [`SshExecutor`] (B1)** — execvp-style, no shell.
//!   The production `SshPool` implementation is topology-aware: explicit local
//!   hosts execute directly while SSH hosts, including loopback SSH endpoints,
//!   retain their configured transport. This keeps discovery independent of
//!   B2's bollard wiring without sacrificing local Compose support.
//! - **60s TTL cache, per host**, keyed by complete host topology identity.
//!   `refresh(host)` invalidates one host; `refresh(None)` invalidates all.
//! - **Project name** is resolved by the target's own Compose CLI, including `name:` field,
//!   interpolation and environment precedence (matches `docker compose` behavior).
//! - **Search-path validation** is string-only (absolute, no `..`, safe chars).
//!   It deliberately does NOT use [`crate::synapse::validate_safe_path`], whose
//!   `symlink_metadata` check runs against the *local* FS and is meaningless
//!   (and false-positive-prone) for remote search roots.

use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};
use std::time::Duration;

use anyhow::{Result, bail};
use serde::Serialize;

use crate::cache::{Cache, MemoryCache};
use crate::ssh::SshExecutor;
use crate::synapse::HostConfig;

#[cfg(test)]
#[path = "compose_tests.rs"]
mod tests;

/// Default Unraid-centric search roots, applied when a host sets no
/// `composeSearchPaths`. Matches synapse-mcp `DEFAULT_COMPOSE_SEARCH_PATHS`.
pub const DEFAULT_COMPOSE_SEARCH_PATHS: &[&str] =
    &["/compose", "/mnt/cache/compose", "/mnt/cache/code"];

/// Compose file names recognized by the filesystem scan.
pub const COMPOSE_FILE_NAMES: &[&str] = &[
    "docker-compose.yml",
    "docker-compose.yaml",
    "compose.yml",
    "compose.yaml",
];

/// Maximum directory depth for the filesystem `find` walk.
pub const MAX_SCAN_DEPTH: u32 = 3;

/// Default discovery cache TTL (matches synapse-mcp's 60s).
pub const DEFAULT_CACHE_TTL: Duration = Duration::from_secs(60);

/// Resolve Compose names using the target's own Compose interpolation and
/// environment precedence. Only project names leave the remote helper, never
/// the rendered configuration. Bound each child and the complete batch.
const COMPOSE_NAME_BATCH_SCRIPT: &str = r#"import json, os, re, selectors, subprocess, sys, time
def project_name(path, batch_deadline):
    deadline = min(batch_deadline, time.monotonic() + 5)
    if deadline <= time.monotonic():
        return None
    try:
        child = subprocess.Popen(
            ["docker", "compose", "-f", path, "config", "--format", "json",
             "--no-env-resolution", "--no-path-resolution", "--no-consistency"],
            stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
    except OSError:
        return None
    try:
        data = bytearray()
        with selectors.DefaultSelector() as selector:
            selector.register(child.stdout, selectors.EVENT_READ)
            while True:
                remaining = deadline - time.monotonic()
                if remaining <= 0 or not selector.select(remaining):
                    return None
                chunk = os.read(child.stdout.fileno(), 65536)
                if not chunk:
                    break
                data.extend(chunk)
                if len(data) > 1048576:
                    return None
        if child.wait(timeout=max(0, deadline - time.monotonic())) != 0:
            return None
        name = json.loads(data).get("name")
        return name if isinstance(name, str) and re.fullmatch(r"[a-z0-9][a-z0-9_-]{0,254}", name) else None
    except (OSError, ValueError, AttributeError, subprocess.TimeoutExpired):
        return None
    finally:
        if child.poll() is None:
            child.kill()
            child.wait()
        child.stdout.close()
end = time.monotonic() + 20
# Preserve input order without echoing full paths into the capped SSH response.
results = [project_name(path, end) for path in sys.argv[1:]]
print(json.dumps(results, separators=(',', ':')))
"#;

/// Where a discovered project's information came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum DiscoveredFrom {
    /// Found via `docker compose ls` (running/known to the daemon).
    DockerLs,
    /// Found via a filesystem scan (may be stopped).
    Scan,
}

/// A single discovered compose project. This is the hand-off type B13 consumes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ComposeProject {
    /// Effective Compose project name reported by the active daemon or Compose CLI.
    pub name: String,
    /// Absolute paths to the project's compose file(s). May be empty when a
    /// running project reports no config files.
    pub config_files: Vec<String>,
    /// Raw `docker compose ls` status string (empty for scan-only projects).
    pub status: String,
    /// Total container/service count parsed from the status (0 when unknown).
    pub service_count: u32,
    /// Which discovery source produced this entry.
    pub discovered_from: DiscoveredFrom,
}

impl ComposeProject {
    /// Primary compose file path, if any (the first config file).
    pub fn primary_config_file(&self) -> Option<&str> {
        self.config_files.first().map(String::as_str)
    }
}

/// Validate a single compose search path (string-only; remote-safe).
///
/// SECURITY (security-sentinel, LOW): a relative or `..`-bearing path would let
/// an attacker plant a malicious compose file relative to CWD. Require an
/// absolute path, reject `..` components, and restrict to safe characters.
///
/// This intentionally does NOT call [`crate::synapse::validate_safe_path`]:
/// that validator additionally calls `symlink_metadata` against the *local*
/// filesystem, which is meaningless for remote search roots and would falsely
/// reject paths that don't exist locally or are local symlinks.
pub fn validate_search_path(path: &str) -> Result<()> {
    if path.is_empty() {
        bail!("compose search path must not be empty");
    }
    if !path.starts_with('/') {
        bail!("compose search path must be absolute: {path}");
    }
    if path.split('/').any(|part| part == "..") {
        bail!("compose search path may not contain '..': {path}");
    }
    if !path
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '.' | '_' | '-'))
    {
        bail!("compose search path contains unsafe characters: {path}");
    }
    Ok(())
}

/// Resolve the effective search paths for a host: its configured
/// `composeSearchPaths`, or the defaults when none are set. Each path is
/// validated; invalid paths are dropped (with a warning) rather than failing
/// the whole scan.
pub fn effective_search_paths(host: &HostConfig) -> Vec<String> {
    let configured: Vec<String> = if host.compose_search_paths.is_empty() {
        DEFAULT_COMPOSE_SEARCH_PATHS
            .iter()
            .map(|s| s.to_string())
            .collect()
    } else {
        host.compose_search_paths.clone()
    };

    let mut out = Vec::with_capacity(configured.len());
    for path in configured {
        match validate_search_path(&path) {
            Ok(()) => out.push(path),
            Err(e) => tracing::warn!(host = %host.name, "skipping compose search path: {e}"),
        }
    }
    out
}

/// Parse the total service/container count from a `docker compose ls` status.
///
/// Docker encodes counts as `running(5)`, `running(2), exited(1)`, etc. Sum all
/// `(N)` occurrences; returns 0 when no numeric count is present.
pub fn parse_service_count(status: &str) -> u32 {
    let mut total: u32 = 0;
    let bytes = status.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'(' {
            let mut j = i + 1;
            let mut n: u32 = 0;
            let mut saw_digit = false;
            while j < bytes.len() && bytes[j].is_ascii_digit() {
                n = n
                    .saturating_mul(10)
                    .saturating_add((bytes[j] - b'0') as u32);
                saw_digit = true;
                j += 1;
            }
            if saw_digit && j < bytes.len() && bytes[j] == b')' {
                total = total.saturating_add(n);
                i = j + 1;
                continue;
            }
        }
        i += 1;
    }
    total
}

/// Match Compose's canonical project name normalization for discovered names:
/// ASCII lowercase, remove characters outside [a-z0-9_-], strip leading _/-.
pub fn normalize_project_name(name: &str) -> String {
    name.to_lowercase()
        .chars()
        .filter(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '_' | '-'))
        .collect::<String>()
        .trim_start_matches(['_', '-'])
        .to_owned()
}

/// Derive the canonical directory-based fallback name. Actual discovery uses
/// the Compose CLI to account for interpolation and environment overrides.
pub fn project_name_from_path(file_path: &str) -> String {
    let parts: Vec<&str> = file_path.split('/').filter(|p| !p.is_empty()).collect();
    if parts.len() < 2 {
        return String::new();
    }
    normalize_project_name(parts[parts.len() - 2])
}

/// The compose discovery engine: filesystem scan + `docker compose ls` lister +
/// a per-host TTL cache of the merged project list.
///
/// Clone-cheap: the cache lives behind the engine's own `Arc` (held by the
/// service), so all callers share one cache. Construct once and wrap in `Arc`.
pub struct ComposeDiscovery {
    ssh: Arc<dyn SshExecutor>,
    /// Cache keyed by complete topology/discovery identity and refresh generation.
    cache: MemoryCache<String, Vec<ComposeProject>>,
    in_flight: dashmap::DashMap<String, Arc<tokio::sync::Mutex<()>>>,
    refresh_all_generation: AtomicU64,
    refresh_host_generations: dashmap::DashMap<String, u64>,
}

impl ComposeDiscovery {
    /// Build a discovery engine over the given SSH executor with the default
    /// 60s cache TTL.
    pub fn new(ssh: Arc<dyn SshExecutor>) -> Self {
        Self::with_ttl(ssh, DEFAULT_CACHE_TTL)
    }

    /// Build a discovery engine with a custom cache TTL (per-host configurable
    /// TTL, per the locked decision).
    pub fn with_ttl(ssh: Arc<dyn SshExecutor>, ttl: Duration) -> Self {
        Self {
            ssh,
            cache: MemoryCache::with_ttl(ttl),
            in_flight: dashmap::DashMap::new(),
            refresh_all_generation: AtomicU64::new(0),
            refresh_host_generations: dashmap::DashMap::new(),
        }
    }

    /// List all compose projects on `host`, merged from `docker compose ls` and
    /// a filesystem scan. Cache-aware: a fresh entry short-circuits discovery.
    ///
    /// Validation requirement: `flux compose list` returns projects from both
    /// the filesystem scan and active `docker compose ls`.
    pub async fn list(&self, host: &HostConfig) -> Result<Vec<ComposeProject>> {
        let generation = self.refresh_generation(&host.name);
        let cache_key = compose_cache_key(host, generation);
        if let Some(cached) = self.cache.get(&cache_key)
            && self.refresh_generation(&host.name) == generation
        {
            return Ok(cached);
        }
        let lock = self
            .in_flight
            .entry(cache_key.clone())
            .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(())))
            .clone();
        let _guard = lock.lock().await;
        let result = if let Some(cached) = self.cache.get(&cache_key)
            && self.refresh_generation(&host.name) == generation
        {
            Ok(cached)
        } else {
            match self.discover(host).await {
                Ok((merged, complete)) => {
                    if complete && self.refresh_generation(&host.name) == generation {
                        self.cache.set(cache_key.clone(), merged.clone());
                    }
                    Ok(merged)
                }
                Err(error) => Err(error),
            }
        };
        drop(_guard);
        // Keep a key while callers are queued, then remove it once only the map
        // and this function own the Arc. `remove_if` locks the shard while the
        // strong-count predicate runs, so a racing lookup cannot be orphaned.
        self.in_flight.remove_if(&cache_key, |_, current| {
            Arc::ptr_eq(current, &lock) && Arc::strong_count(current) == 2
        });
        result
    }

    /// Invalidate the discovery cache. With a host name, clears only that host;
    /// with `None`, clears all hosts. The next `list()` re-scans.
    pub fn refresh(&self, host_name: Option<&str>) {
        match host_name {
            Some(name) => {
                *self
                    .refresh_host_generations
                    .entry(name.to_owned())
                    .or_insert(0) += 1;
            }
            None => {
                self.refresh_all_generation.fetch_add(1, Ordering::AcqRel);
                self.cache.invalidate_all();
            }
        }
    }

    fn refresh_generation(&self, host_name: &str) -> (u64, u64) {
        (
            self.refresh_all_generation.load(Ordering::Acquire),
            *self
                .refresh_host_generations
                .entry(host_name.to_owned())
                .or_insert(0),
        )
    }

    /// Run discovery (no cache): merge `docker compose ls` and filesystem scan.
    async fn discover(&self, host: &HostConfig) -> Result<(Vec<ComposeProject>, bool)> {
        // Source 1: docker compose ls (running/known projects). Failure here is
        // non-fatal — fall back to filesystem-only results.
        let (active, active_complete) = match self.list_active(host).await {
            Ok(projects) => (projects, true),
            Err(e) => {
                tracing::warn!(host = %host.name, "docker compose ls failed: {e}");
                (Vec::new(), false)
            }
        };

        // Source 2: filesystem scan (finds stopped projects).
        let (scanned, scan_complete) = self.scan_filesystem(host).await?;

        Ok((
            merge_projects(active, scanned),
            active_complete && scan_complete,
        ))
    }

    /// Run `docker compose ls --format json` on the host and parse the result.
    async fn list_active(&self, host: &HostConfig) -> Result<Vec<ComposeProject>> {
        let output = self
            .ssh
            .exec(host, "docker", &["compose", "ls", "--format", "json"])
            .await?;
        output
            .require_success("docker compose ls")
            .and_then(|output| parse_compose_ls(&output.stdout))
    }

    /// Scan the host's search paths for compose files and resolve their names.
    async fn scan_filesystem(&self, host: &HostConfig) -> Result<(Vec<ComposeProject>, bool)> {
        let search_paths = effective_search_paths(host);
        if search_paths.is_empty() {
            return Ok((Vec::new(), true));
        }

        let (files, complete) = self.find_compose_files(host, &search_paths).await?;

        let names = self.read_compose_names(host, &files).await?;
        let mut resolved = Vec::new();
        let mut complete = complete;
        for file in files {
            let Some(name) = names.get(&file).and_then(Option::as_ref) else {
                complete = false;
                continue;
            };
            let name = normalize_project_name(name);
            if name.is_empty() {
                complete = false;
                continue;
            }
            resolved.push(ComposeProject {
                name,
                config_files: vec![file],
                status: String::new(),
                service_count: 0,
                discovered_from: DiscoveredFrom::Scan,
            });
        }
        if !complete {
            tracing::warn!(host = %host.name, "compose scan could not resolve every project; not caching partial inventory");
        }
        Ok((resolved, complete))
    }

    /// Build and run the `find` command, returning compose file paths.
    ///
    /// `find` exits nonzero when a search path is missing but still prints
    /// matches under paths that exist, so stdout is parsed regardless of exit
    /// code — a missing path yields an empty list, never an error.
    async fn find_compose_files(
        &self,
        host: &HostConfig,
        search_paths: &[String],
    ) -> Result<(Vec<String>, bool)> {
        let mut args: Vec<&str> = Vec::new();
        for p in search_paths {
            args.push(p.as_str());
        }
        args.push("-maxdepth");
        let depth = MAX_SCAN_DEPTH.to_string();
        args.push(&depth);
        args.push("-type");
        args.push("f");
        args.push("(");
        for (i, name) in COMPOSE_FILE_NAMES.iter().enumerate() {
            if i > 0 {
                args.push("-o");
            }
            args.push("-name");
            args.push(name);
        }
        args.push(")");
        args.push("-print");

        let output = self.ssh.exec(host, "find", &args).await?;
        let complete = output.success();
        if !complete {
            tracing::warn!(host = %host.name, "compose filesystem scan incomplete; not caching partial inventory");
        }
        Ok((parse_find_output(&output.stdout), complete))
    }

    /// Recheck the effective name of a scan-only project before an operation.
    /// Active Docker records already carry the authoritative project identity.
    pub(crate) async fn verify_scan_name(
        &self,
        host: &HostConfig,
        project: &ComposeProject,
    ) -> Result<()> {
        if project.discovered_from == DiscoveredFrom::DockerLs {
            return Ok(());
        }
        let Some(file) = project.config_files.first() else {
            bail!("compose project has no config file");
        };
        let names = self.read_compose_names(host, &project.config_files).await?;
        let effective = names
            .get(file)
            .and_then(Option::as_ref)
            .map(|name| normalize_project_name(name));
        anyhow::ensure!(
            effective.as_deref() == Some(project.name.as_str()),
            "compose project identity changed or cannot be resolved; refresh compose discovery before retrying"
        );
        Ok(())
    }

    /// Resolve effective names in bounded batches. At most 32 ASCII names of
    /// 255 characters each fit comfortably under the 16 KiB transport cap.
    async fn read_compose_names(
        &self,
        host: &HostConfig,
        files: &[String],
    ) -> Result<std::collections::HashMap<String, Option<String>>> {
        const BATCH_SIZE: usize = 32;
        let mut names = std::collections::HashMap::with_capacity(files.len());
        for chunk in files.chunks(BATCH_SIZE) {
            let mut args = Vec::with_capacity(chunk.len() + 2);
            args.push("-c");
            args.push(COMPOSE_NAME_BATCH_SCRIPT);
            args.extend(chunk.iter().map(String::as_str));
            let batch = async {
                let output = self
                    .ssh
                    .exec(host, "python3", &args)
                    .await?
                    .require_success("resolve compose names")?;
                let reply: Vec<Option<String>> = serde_json::from_str(&output.stdout)
                    .map_err(|_| anyhow::anyhow!("invalid compose name discovery reply"))?;
                anyhow::ensure!(
                    reply.len() == chunk.len(),
                    "incomplete compose name discovery reply"
                );
                anyhow::ensure!(
                    reply.iter().flatten().all(|name| name.len() <= 255),
                    "compose name discovery reply exceeded name limit"
                );
                Ok::<_, anyhow::Error>(reply)
            }
            .await;
            match batch {
                Ok(reply) => names.extend(chunk.iter().cloned().zip(reply)),
                Err(error) if names.is_empty() => return Err(error),
                Err(_) => {
                    // Keep successful preceding results, but the scan will mark
                    // missing names incomplete and avoid caching partial state.
                    tracing::warn!(host = %host.name, "compose name resolution batch incomplete");
                    break;
                }
            }
        }
        Ok(names)
    }

    #[cfg(test)]
    fn in_flight_len(&self) -> usize {
        self.in_flight.len()
    }
}

fn compose_cache_key(host: &HostConfig, generation: (u64, u64)) -> String {
    let search_paths = effective_search_paths(host).join("\u{1f}");
    format!(
        "{}|compose-search={search_paths}|refresh={}:{}",
        host.connection_key(),
        generation.0,
        generation.1
    )
}

/// Parse `find -print` stdout into a deduplicated list of file paths.
pub fn parse_find_output(stdout: &str) -> Vec<String> {
    let mut seen = std::collections::BTreeSet::new();
    let mut out = Vec::new();
    for line in stdout.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if seen.insert(line.to_string()) {
            out.push(line.to_string());
        }
    }
    out
}

/// Parse `docker compose ls --format json` stdout into [`ComposeProject`]s.
///
/// Empty/blank stdout yields an empty list. Each entry carries `Name`,
/// `Status`, and `ConfigFiles` (comma-separated).
pub fn parse_compose_ls(stdout: &str) -> Result<Vec<ComposeProject>> {
    let trimmed = stdout.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }

    #[derive(serde::Deserialize)]
    struct Raw {
        #[serde(rename = "Name")]
        name: String,
        #[serde(rename = "Status", default)]
        status: String,
        #[serde(rename = "ConfigFiles", default)]
        config_files: String,
    }

    let raw: Vec<Raw> = serde_json::from_str(trimmed)
        .map_err(|e| anyhow::anyhow!("unexpected `docker compose ls` output: {e}"))?;

    Ok(raw
        .into_iter()
        .map(|r| {
            let config_files = if r.config_files.trim().is_empty() {
                Vec::new()
            } else {
                r.config_files
                    .split(',')
                    .map(|f| f.trim().to_string())
                    .filter(|f| !f.is_empty())
                    .collect()
            };
            let service_count = parse_service_count(&r.status);
            ComposeProject {
                name: r.name,
                config_files,
                status: r.status,
                service_count,
                discovered_from: DiscoveredFrom::DockerLs,
            }
        })
        .collect())
}

/// Merge active (`docker compose ls`) and scanned (filesystem) projects, keyed
/// by name. The docker-ls entry wins on conflict (it carries live status); its
/// empty `config_files` is backfilled from the scan when available. Output is
/// sorted by name for deterministic results.
pub fn merge_projects(
    active: Vec<ComposeProject>,
    scanned: Vec<ComposeProject>,
) -> Vec<ComposeProject> {
    use std::collections::BTreeMap;
    let mut by_name: BTreeMap<String, ComposeProject> = BTreeMap::new();

    // Filesystem scan first (lower precedence).
    for p in scanned {
        use std::collections::btree_map::Entry;
        match by_name.entry(p.name.clone()) {
            Entry::Vacant(entry) => {
                entry.insert(p);
            }
            Entry::Occupied(mut entry) => {
                if entry.get().config_files != p.config_files {
                    // Multiple distinct files claim the same canonical project. The
                    // active Docker record may resolve it; otherwise refuse operations.
                    entry.get_mut().config_files.clear();
                }
            }
        }
    }

    // docker-ls wins; backfill its config files from a prior scan entry.
    for mut p in active {
        if p.config_files.is_empty()
            && let Some(prev) = by_name.get(&p.name)
            && !prev.config_files.is_empty()
        {
            p.config_files = prev.config_files.clone();
        }
        by_name.insert(p.name.clone(), p);
    }

    by_name.into_values().collect()
}
