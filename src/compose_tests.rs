//! Unit tests for the compose discovery layer.
//!
//! All discovery runs through a programmable [`SshExecutor`] mock that returns
//! canned `find` / `docker compose ls` / batched-name output and counts invocations,
//! so no live SSH server is needed.

use super::*;
use crate::ssh::{CommandOutput, SshExecutor};
use crate::synapse::{HostConfig, HostProtocol};
use async_trait::async_trait;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

// ── programmable mock executor ──────────────────────────────────────────────

/// Mock that dispatches on the program name and counts every exec call.
struct MockExec {
    /// stdout for `find`.
    find_stdout: String,
    /// stdout for `docker compose ls --format json`.
    ls_stdout: String,
    /// Explicit compose names returned by the remote batch parser.
    names: std::collections::HashMap<String, String>,
    fail_names: bool,
    fail_after_name_batches: Option<usize>,
    name_calls: AtomicUsize,
    partial_find: bool,
    calls: AtomicUsize,
    find_calls: AtomicUsize,
    ls_calls: AtomicUsize,
}

impl MockExec {
    fn new() -> Self {
        Self {
            find_stdout: String::new(),
            ls_stdout: String::new(),
            names: std::collections::HashMap::new(),
            fail_names: false,
            fail_after_name_batches: None,
            name_calls: AtomicUsize::new(0),
            partial_find: false,
            calls: AtomicUsize::new(0),
            find_calls: AtomicUsize::new(0),
            ls_calls: AtomicUsize::new(0),
        }
    }

    fn with_find(mut self, stdout: impl Into<String>) -> Self {
        self.find_stdout = stdout.into();
        self
    }

    fn with_ls(mut self, stdout: impl Into<String>) -> Self {
        self.ls_stdout = stdout.into();
        self
    }

    fn with_name(mut self, path: impl Into<String>, name: impl Into<String>) -> Self {
        self.names.insert(path.into(), name.into());
        self
    }

    fn total_calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

#[async_trait]
impl SshExecutor for MockExec {
    async fn exec(
        &self,
        _host: &HostConfig,
        program: &str,
        args: &[&str],
    ) -> anyhow::Result<CommandOutput> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let (stdout, exit_code) = match program {
            "find" => {
                self.find_calls.fetch_add(1, Ordering::SeqCst);
                (
                    self.find_stdout.clone(),
                    Some(if self.partial_find { 1 } else { 0 }),
                )
            }
            "docker" => {
                self.ls_calls.fetch_add(1, Ordering::SeqCst);
                (self.ls_stdout.clone(), Some(0))
            }
            "python3" => {
                let names: Vec<String> = args[2..]
                    .iter()
                    .map(|path| {
                        self.names
                            .get(*path)
                            .cloned()
                            .unwrap_or_else(|| project_name_from_path(path))
                    })
                    .collect();
                let reply = serde_json::to_string(&names).unwrap();
                assert!(reply.len() < 16_384, "fixture reply exceeded transport cap");
                let batch = self.name_calls.fetch_add(1, Ordering::SeqCst);
                let failed = self.fail_names
                    || self
                        .fail_after_name_batches
                        .is_some_and(|limit| batch >= limit);
                (reply, Some(if failed { 1 } else { 0 }))
            }
            other => panic!("unexpected program in mock: {other}"),
        };
        Ok(CommandOutput {
            stdout,
            stderr: String::new(),
            exit_code,
        })
    }
}

fn host_with_paths(paths: &[&str]) -> HostConfig {
    HostConfig {
        name: "nashost".into(),
        host: "nashost".into(),
        port: None,
        protocol: HostProtocol::Ssh,
        ssh_user: None,
        ssh_key_path: None,
        ssh_port: None,
        ssh_config_path: None,
        docker_socket_path: None,
        tags: Vec::new(),
        compose_search_paths: paths.iter().map(|s| s.to_string()).collect(),
        scout_read_roots: Vec::new(),
        exec_allowlist: Vec::new(),
    }
}

// ── pure-function tests ─────────────────────────────────────────────────────

#[test]
fn parse_service_count_sums_all_groups() {
    assert_eq!(parse_service_count("running(5)"), 5);
    assert_eq!(parse_service_count("running(2), exited(1)"), 3);
    assert_eq!(parse_service_count("running"), 0);
    assert_eq!(parse_service_count(""), 0);
}

#[test]
fn project_name_from_path_uses_parent_dir() {
    assert_eq!(
        project_name_from_path("/compose/myapp/docker-compose.yml"),
        "myapp"
    );
    assert_eq!(project_name_from_path("compose.yaml"), "");
    assert_eq!(
        project_name_from_path("/compose/MyApp/compose.yml"),
        "myapp"
    );
    assert_eq!(
        project_name_from_path("/compose/_My.App/compose.yml"),
        "myapp"
    );
    assert_eq!(project_name_from_path("/compose/--_x/compose.yml"), "x");
}

#[test]
fn embedded_compose_name_parser_runs_in_real_python() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("compose.yml");
    std::fs::write(&file, "name: ${STACK_NAME:-production}\nservices: {}\n").unwrap();
    let docker = dir.path().join("docker");
    std::fs::write(
        &docker,
        r#"#!/bin/sh
cat <<'JSON'
{"name":"production","services":{"fixture":{"environment":{"REDACT_ME":"test-only"}}}}
JSON
"#,
    )
    .unwrap();
    std::fs::set_permissions(&docker, std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = file.to_str().unwrap();
    let paths = format!(
        "{}:{}",
        dir.path().display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let output = std::process::Command::new("python3")
        .env("PATH", paths)
        .args(["-c", COMPOSE_NAME_BATCH_SCRIPT, path])
        .output()
        .unwrap();
    assert!(output.status.success());
    let names: Vec<String> = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(names, vec!["production"]);
    assert!(!String::from_utf8_lossy(&output.stdout).contains("test-only"));
}

#[test]
fn validate_search_path_rejects_relative_and_traversal() {
    assert!(validate_search_path("/compose").is_ok());
    assert!(validate_search_path("relative/path").is_err());
    assert!(validate_search_path("/compose/../etc").is_err());
    assert!(validate_search_path("").is_err());
    assert!(validate_search_path("/compose/$(evil)").is_err());
}

#[test]
fn effective_search_paths_defaults_when_unset() {
    let host = host_with_paths(&[]);
    assert_eq!(
        effective_search_paths(&host),
        DEFAULT_COMPOSE_SEARCH_PATHS
            .iter()
            .map(|s| s.to_string())
            .collect::<Vec<_>>()
    );
}

#[test]
fn effective_search_paths_drops_invalid_overrides() {
    let host = host_with_paths(&["/valid", "../bad"]);
    assert_eq!(effective_search_paths(&host), vec!["/valid".to_string()]);
}

#[test]
fn parse_find_output_dedups() {
    let out = parse_find_output("/a/docker-compose.yml\n/a/docker-compose.yml\n/b/compose.yaml\n");
    assert_eq!(out, vec!["/a/docker-compose.yml", "/b/compose.yaml"]);
}

#[test]
fn parse_compose_ls_handles_empty_and_entries() {
    assert!(parse_compose_ls("").unwrap().is_empty());
    assert!(parse_compose_ls("   ").unwrap().is_empty());
    let json =
        r#"[{"Name":"app","Status":"running(2)","ConfigFiles":"/compose/app/docker-compose.yml"}]"#;
    let projects = parse_compose_ls(json).unwrap();
    assert_eq!(projects.len(), 1);
    assert_eq!(projects[0].name, "app");
    assert_eq!(projects[0].service_count, 2);
    assert_eq!(projects[0].discovered_from, DiscoveredFrom::DockerLs);
}

// ── discovery: filesystem scan finds nested compose files ───────────────────

#[tokio::test]
async fn discovery_parses_compose_files_in_nested_dirs() {
    // find returns two compose files of different recognized names in nested dirs.
    let mock = MockExec::new()
        .with_ls("") // no running projects
        .with_find("/compose/alpha/docker-compose.yml\n/mnt/cache/code/beta/compose.yaml\n")
        // alpha has an explicit top-level name; beta falls back to its dir name.
        .with_name("/compose/alpha/docker-compose.yml", "alpha-explicit");

    let disco = ComposeDiscovery::new(Arc::new(mock));
    let host = host_with_paths(&["/compose", "/mnt/cache/code"]);
    let projects = disco.list(&host).await.unwrap();

    let names: Vec<&str> = projects.iter().map(|p| p.name.as_str()).collect();
    assert!(
        names.contains(&"alpha-explicit"),
        "explicit name: {names:?}"
    );
    assert!(names.contains(&"beta"), "dir-name fallback: {names:?}");
    assert!(
        projects
            .iter()
            .all(|p| p.discovered_from == DiscoveredFrom::Scan)
    );
}

// ── cache: second list() does not re-run discovery ──────────────────────────

#[tokio::test]
async fn cache_hit_avoids_rescanning() {
    let mock = Arc::new(
        MockExec::new()
            .with_ls("")
            .with_find("/compose/alpha/docker-compose.yml\n")
            .with_name("/compose/alpha/docker-compose.yml", "alpha"),
    );
    let disco = ComposeDiscovery::new(mock.clone());
    let host = host_with_paths(&["/compose"]);

    let first = disco.list(&host).await.unwrap();
    assert_eq!(first.len(), 1);
    let after_first = mock.total_calls();
    assert!(after_first > 0, "first list should exec");

    // Second list must hit the cache: zero additional exec calls.
    let second = disco.list(&host).await.unwrap();
    assert_eq!(second, first);
    assert_eq!(
        mock.total_calls(),
        after_first,
        "cache hit must not re-run discovery"
    );
    assert_eq!(
        disco.in_flight_len(),
        0,
        "idle single-flight keys are removed"
    );
}

#[tokio::test]
async fn compose_names_are_resolved_in_one_batch_call() {
    let mock = Arc::new(
        MockExec::new()
            .with_ls("")
            .with_find("/compose/a/compose.yml\n/compose/b/compose.yml\n")
            .with_name("/compose/a/compose.yml", "explicit-a"),
    );
    let disco = ComposeDiscovery::new(mock.clone());
    let projects = disco.list(&host_with_paths(&["/compose"])).await.unwrap();
    assert_eq!(projects.len(), 2);
    assert_eq!(mock.total_calls(), 3, "docker ls + find + one batch parser");
    assert_eq!(disco.in_flight_len(), 0);
}

// ── refresh: invalidates and forces a re-walk ───────────────────────────────

#[tokio::test]
async fn refresh_forces_rescan() {
    let mock = Arc::new(
        MockExec::new()
            .with_ls("")
            .with_find("/compose/alpha/docker-compose.yml\n")
            .with_name("/compose/alpha/docker-compose.yml", "alpha"),
    );
    let disco = ComposeDiscovery::new(mock.clone());
    let host = host_with_paths(&["/compose"]);

    disco.list(&host).await.unwrap();
    let after_first = mock.total_calls();

    // Refresh the host, then list again → exec count must increase.
    disco.refresh(Some(&host.name));
    disco.list(&host).await.unwrap();
    assert!(
        mock.total_calls() > after_first,
        "refresh must force a re-scan"
    );

    // refresh(None) also invalidates everything.
    let before_all = mock.total_calls();
    disco.refresh(None);
    disco.list(&host).await.unwrap();
    assert!(mock.total_calls() > before_all);
}

#[tokio::test]
async fn retargeted_alias_uses_a_distinct_discovery_cache_entry() {
    let mock = Arc::new(
        MockExec::new()
            .with_ls("")
            .with_find("/compose/alpha/docker-compose.yml\n")
            .with_name("/compose/alpha/docker-compose.yml", "alpha"),
    );
    let disco = ComposeDiscovery::new(mock.clone());
    let first = host_with_paths(&["/compose"]);
    disco.list(&first).await.unwrap();
    let after_first = mock.total_calls();

    let mut retargeted = first.clone();
    retargeted.host = "replacement.example.test".into();
    disco.list(&retargeted).await.unwrap();

    assert!(
        mock.total_calls() > after_first,
        "a reused alias with a new topology must be rediscovered"
    );
}

struct BlockingDiscoveryExec {
    calls: AtomicUsize,
    started: tokio::sync::Notify,
    release: tokio::sync::Notify,
}

#[async_trait]
impl SshExecutor for BlockingDiscoveryExec {
    async fn exec(
        &self,
        _host: &HostConfig,
        program: &str,
        args: &[&str],
    ) -> anyhow::Result<CommandOutput> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let stdout = match program {
            "docker" if self.calls.load(Ordering::SeqCst) == 1 => {
                self.started.notify_one();
                self.release.notified().await;
                String::new()
            }
            "docker" => String::new(),
            "find" => "/compose/alpha/compose.yml\n".into(),
            "python3" => {
                assert_eq!(args.len(), 3, "single project fixture");
                serde_json::json!(["alpha"]).to_string()
            }
            other => panic!("unexpected program in mock: {other}"),
        };
        Ok(CommandOutput {
            stdout,
            stderr: String::new(),
            exit_code: Some(0),
        })
    }
}

#[tokio::test]
async fn refresh_during_discovery_prevents_stale_cache_publish() {
    let mock = Arc::new(BlockingDiscoveryExec {
        calls: AtomicUsize::new(0),
        started: tokio::sync::Notify::new(),
        release: tokio::sync::Notify::new(),
    });
    let disco = Arc::new(ComposeDiscovery::new(mock.clone()));
    let host = host_with_paths(&["/compose"]);
    let task = {
        let disco = Arc::clone(&disco);
        let host = host.clone();
        tokio::spawn(async move { disco.list(&host).await.unwrap() })
    };
    mock.started.notified().await;
    disco.refresh(Some(&host.name));
    mock.release.notify_one();
    task.await.unwrap();
    let after_first = mock.calls.load(Ordering::SeqCst);

    disco.list(&host).await.unwrap();
    assert!(
        mock.calls.load(Ordering::SeqCst) > after_first,
        "refresh must prevent an in-flight stale discovery from publishing"
    );
}

// ── merge: docker-ls + filesystem results combine, deduped by name ──────────

#[tokio::test]
async fn docker_ls_and_filesystem_results_merge() {
    // "shared" appears in BOTH sources (docker-ls wins, status preserved).
    // "fsonly" appears only in the filesystem scan (a stopped project).
    // "running-only" appears only in docker-ls.
    let ls_json = r#"[
        {"Name":"shared","Status":"running(3)","ConfigFiles":""},
        {"Name":"running-only","Status":"running(1)","ConfigFiles":"/compose/ro/docker-compose.yml"}
    ]"#;
    let mock = MockExec::new()
        .with_ls(ls_json)
        .with_find("/compose/shared/docker-compose.yml\n/compose/fsonly/compose.yaml\n");

    let mock = Arc::new(mock);
    let disco = ComposeDiscovery::new(mock.clone());
    let host = host_with_paths(&["/compose"]);
    let projects = disco.list(&host).await.unwrap();

    // Both discovery sources must have been queried exactly once — proves the
    // bead validation requirement that `list` returns projects from both the
    // filesystem scan AND active `docker compose ls`.
    assert_eq!(
        mock.find_calls.load(Ordering::SeqCst),
        1,
        "filesystem scanned"
    );
    assert_eq!(
        mock.ls_calls.load(Ordering::SeqCst),
        1,
        "docker compose ls run"
    );

    let by_name: std::collections::HashMap<&str, &ComposeProject> =
        projects.iter().map(|p| (p.name.as_str(), p)).collect();
    assert_eq!(projects.len(), 3, "merged: {:?}", projects);

    // docker-ls wins for "shared": status + service count from ls.
    let shared = by_name.get("shared").unwrap();
    assert_eq!(shared.discovered_from, DiscoveredFrom::DockerLs);
    assert_eq!(shared.service_count, 3);
    // ...and its empty ConfigFiles is backfilled from the filesystem scan.
    assert_eq!(
        shared.config_files,
        vec!["/compose/shared/docker-compose.yml".to_string()]
    );

    // filesystem-only stopped project survives.
    let fsonly = by_name.get("fsonly").unwrap();
    assert_eq!(fsonly.discovered_from, DiscoveredFrom::Scan);

    // docker-ls-only running project survives.
    assert!(by_name.contains_key("running-only"));
}

// ── empty/missing paths handled ─────────────────────────────────────────────

#[tokio::test]
async fn empty_find_and_ls_yield_empty_list() {
    // find prints nothing (all paths missing), ls prints nothing.
    let mock = MockExec::new().with_find("").with_ls("");
    let disco = ComposeDiscovery::new(Arc::new(mock));
    let host = host_with_paths(&["/nonexistent"]);
    let projects = disco.list(&host).await.unwrap();
    assert!(projects.is_empty());
}

#[tokio::test]
async fn failed_name_resolution_reports_error_and_does_not_cache() {
    let mut mock = MockExec::new().with_find("/compose/project/compose.yml");
    mock.fail_names = true;
    let mock = Arc::new(mock);
    let disco = ComposeDiscovery::new(mock.clone());
    let host = host_with_paths(&["/compose"]);
    assert!(disco.list(&host).await.is_err());
    assert!(disco.list(&host).await.is_err());
    assert_eq!(mock.find_calls.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn partial_find_is_not_cached_as_complete_inventory() {
    let mut mock = MockExec::new().with_find("/compose/project/compose.yml");
    mock.partial_find = true;
    let mock = Arc::new(mock);
    let disco = ComposeDiscovery::new(mock.clone());
    let host = host_with_paths(&["/compose"]);
    assert_eq!(disco.list(&host).await.unwrap().len(), 1);
    assert_eq!(disco.list(&host).await.unwrap().len(), 1);
    assert_eq!(mock.find_calls.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn scan_reports_normalized_name_and_refuses_ambiguous_config_paths() {
    let mock = Arc::new(MockExec::new().with_ls("").with_find(
        "/compose/MyApp/compose.yml\n/compose/_My.App/compose.yml\n/compose/Other.Stack/compose.yml\n"
    ));
    let discovery = ComposeDiscovery::new(mock);
    let projects = discovery
        .list(&host_with_paths(&["/compose"]))
        .await
        .unwrap();
    assert_eq!(projects.len(), 2);
    assert_eq!(projects[0].name, "myapp");
    assert!(
        projects[0].config_files.is_empty(),
        "ambiguous names must not select arbitrary paths"
    );
    assert_eq!(projects[1].name, "otherstack");
    assert_eq!(
        projects[1].primary_config_file(),
        Some("/compose/Other.Stack/compose.yml")
    );
}

#[tokio::test]
async fn scan_identity_change_is_rejected_before_an_operation() {
    let path = "/compose/fixture/compose.yml";
    let mock = Arc::new(MockExec::new().with_name(path, "changed"));
    let discovery = ComposeDiscovery::new(mock);
    let project = ComposeProject {
        name: "production".to_owned(),
        config_files: vec![path.to_owned()],
        status: String::new(),
        service_count: 0,
        discovered_from: DiscoveredFrom::Scan,
    };
    let error = discovery
        .verify_scan_name(&host_with_paths(&["/compose"]), &project)
        .await
        .unwrap_err();
    assert!(error.to_string().contains("identity changed"));
}

#[tokio::test]
async fn compose_name_resolution_chunks_large_replies_below_transport_cap() {
    let paths: Vec<String> = (0..100)
        .map(|i| format!("/compose/{i}/compose.yml"))
        .collect();
    let mut mock = MockExec::new().with_ls("").with_find(paths.join("\n"));
    for (i, path) in paths.iter().enumerate() {
        mock = mock.with_name(path, format!("p{i}-{}", "a".repeat(245)));
    }
    let mock = Arc::new(mock);
    let discovery = ComposeDiscovery::new(mock.clone());
    let projects = discovery
        .list(&host_with_paths(&["/compose"]))
        .await
        .unwrap();
    assert_eq!(projects.len(), 100);
    assert_eq!(mock.total_calls(), 6, "ls + find + 4 bounded name batches");
}

#[tokio::test]
async fn failed_later_name_batch_returns_prior_results_without_caching_them() {
    let paths: Vec<String> = (0..40)
        .map(|i| format!("/compose/{i}/compose.yml"))
        .collect();
    let mut mock = MockExec::new().with_ls("").with_find(paths.join("\n"));
    mock.fail_after_name_batches = Some(1);
    let mock = Arc::new(mock);
    let discovery = ComposeDiscovery::new(mock.clone());
    let host = host_with_paths(&["/compose"]);
    assert_eq!(discovery.list(&host).await.unwrap().len(), 32);
    let calls = mock.total_calls();
    assert!(discovery.list(&host).await.is_err());
    assert!(
        mock.total_calls() > calls,
        "partial discovery must not be cached"
    );
}
