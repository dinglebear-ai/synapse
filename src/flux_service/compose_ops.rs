//! Compose operations (B13): `list`, `status`, `up`, `down`, `restart`,
//! `recreate`, `logs`, `build`, `pull`, `refresh`.
//!
//! # Architecture seam
//!
//! Pure per-host functions here take `&dyn HostExec` (reused from B11) and
//! a project name + config file path resolved from B12's discovery. The service
//! layer (`FluxService`) owns host resolution, discovery lookup, and the
//! destructive confirmation gate (B5).
//!
//! # Gating (locked bead decisions)
//!
//! - **Gated** (destructive — `confirmer.require` before exec): `down`, `restart`, `recreate`.
//! - **Not gated**: `up`, `build`, `pull`, `list`, `status`, `logs`, `refresh`.
//!
//! # `down --remove-volumes`
//!
//! `remove_volumes=true` is only accepted when `force=true`. Validated at the
//! **service layer** (not the shim) so both CLI and MCP inherit the check.
//! Order: validate → confirmer.require → exec.
//!
//! # Command strategy
//!
//! All ops invoke Compose with the discovered project name and ordered config files.

use anyhow::{Result, bail};
use serde_json::{Value, json};

use super::host::HostExec;
use crate::ssh::CommandOutput;

#[cfg(test)]
#[path = "compose_ops_tests.rs"]
mod tests;

// ─────────────────────────────── helpers ──────────────────────────────────────

/// Build the base `docker compose -f <file>` argv prefix.
fn compose_base<'a>(
    project_name: &'a str,
    config_files: &'a [impl AsRef<str>],
) -> Result<Vec<&'a str>> {
    anyhow::ensure!(
        !config_files.is_empty(),
        "compose project has no config files"
    );
    anyhow::ensure!(
        !project_name.is_empty()
            && project_name
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
            && project_name
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_'),
        "invalid compose project name"
    );
    let mut args = vec!["compose", "--project-name", project_name];
    for file in config_files {
        args.extend(["-f", file.as_ref()]);
    }
    Ok(args)
}

/// Validate a user-selected Compose service before placing it in argv.
fn validate_service_name(service: &str) -> Result<()> {
    if service.is_empty() || service.len() > 256 {
        bail!("compose service name must contain 1-256 characters");
    }
    let mut chars = service.chars();
    if !chars.next().is_some_and(|c| c.is_ascii_alphanumeric())
        || !chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
    {
        bail!("invalid compose service name: {service:?}");
    }
    Ok(())
}

/// Run a read-only Compose command, whose arguments start with [`compose_base`].
///
/// A project that was started from inside a container, as Arcane and Dockge do,
/// has config files that exist only there. Docker still knows its containers,
/// and finds them by the project's name alone.
async fn run_read_only(
    exec: &dyn HostExec,
    args: &[&str],
    config_files: &[impl AsRef<str>],
) -> Result<CommandOutput> {
    let out = exec.run("docker", args).await?;
    let file_is_missing = out.exit_code != Some(0)
        && config_files.iter().any(|file| {
            out.stderr.contains(&format!(
                "open {}: no such file or directory",
                file.as_ref()
            ))
        });
    if !file_is_missing {
        return Ok(out);
    }
    // `compose --project-name <name>`, then a `-f <file>` for each file.
    let name_only: Vec<&str> = args[..3]
        .iter()
        .chain(&args[3 + 2 * config_files.len()..])
        .copied()
        .collect();
    exec.run("docker", &name_only).await
}

// ─────────────────────────────── list ─────────────────────────────────────────

/// Run `docker compose ls --format json` and return the structured project list.
/// (Thin delegation to HostExec; the discovery cache path lives in `FluxService`.)
pub async fn list_on_host(exec: &dyn HostExec, host_name: &str) -> Result<Value> {
    let out = exec
        .run("docker", &["compose", "ls", "--format", "json"])
        .await?
        .require_success("docker compose ls")?;
    Ok(json!({
        "host": host_name,
        "raw": out.stdout.trim(),
    }))
}

// ─────────────────────────────── status ───────────────────────────────────────

/// Run `docker compose -f <file> ps --format json` for the given project.
/// `service_filter` restricts to a single service name when present.
pub async fn status_on_host(
    exec: &dyn HostExec,
    host_name: &str,
    project_name: &str,
    config_files: &[impl AsRef<str>],
    service_filter: Option<&str>,
) -> Result<Value> {
    let mut args = compose_base(project_name, config_files)?;
    args.extend_from_slice(&["ps", "--format", "json"]);
    if let Some(svc) = service_filter {
        validate_service_name(svc)?;
        args.extend_from_slice(&["--", svc]);
    }
    let out = run_read_only(exec, &args, config_files).await?;
    Ok(json!({
        "host": host_name,
        "project": project_name,
        "output": out.stdout.trim(),
        "exit_code": out.exit_code,
        "stderr": out.stderr.trim(),
    }))
}

// ─────────────────────────────── up ───────────────────────────────────────────

/// Run `docker compose -f <file> up -d`. Non-gated: `up` creates resources
/// but does not destroy them. Not destructive per bead classification.
pub async fn up_on_host(
    exec: &dyn HostExec,
    host_name: &str,
    project_name: &str,
    config_files: &[impl AsRef<str>],
) -> Result<Value> {
    let mut args = compose_base(project_name, config_files)?;
    args.extend_from_slice(&["up", "-d"]);
    let out = exec.run("docker", &args).await?;
    Ok(json!({
        "host": host_name,
        "project": project_name,
        "action": "up",
        "succeeded": out.exit_code == Some(0),
        "exit_code": out.exit_code,
        "stdout": out.stdout.trim(),
        "stderr": out.stderr.trim(),
    }))
}

// ─────────────────────────────── down ─────────────────────────────────────────

/// Parsed + validated arguments for `compose down`.
///
/// `remove_volumes=true` requires `force=true` — validated at the service
/// layer before the confirmer is invoked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownArgs {
    pub remove_volumes: bool,
    pub force: bool,
}

/// Validate `DownArgs`: `remove_volumes=true` without `force=true` is rejected.
///
/// This is the sole place the cross-field check lives. Returns
/// `ValidationError`-convertible `anyhow::Error` so the MCP boundary maps it
/// to `invalid_params`.
pub fn validate_down_args(args: &DownArgs) -> Result<()> {
    if args.remove_volumes && !args.force {
        bail!(
            "`remove_volumes=true` requires `force=true` to prevent accidental data loss; \
             set both or omit remove_volumes"
        );
    }
    Ok(())
}

/// Run `docker compose -f <file> down [--volumes]`.
/// DESTRUCTIVE: the confirmer gate runs **before** this is called.
pub async fn down_on_host(
    exec: &dyn HostExec,
    host_name: &str,
    project_name: &str,
    config_files: &[impl AsRef<str>],
    remove_volumes: bool,
) -> Result<Value> {
    let mut args = compose_base(project_name, config_files)?;
    args.push("down");
    if remove_volumes {
        args.push("--volumes");
    }
    let out = exec.run("docker", &args).await?;
    Ok(json!({
        "host": host_name,
        "project": project_name,
        "action": "down",
        "remove_volumes": remove_volumes,
        "succeeded": out.exit_code == Some(0),
        "exit_code": out.exit_code,
        "stdout": out.stdout.trim(),
        "stderr": out.stderr.trim(),
    }))
}

// ─────────────────────────────── restart ──────────────────────────────────────

/// Run `docker compose -f <file> restart`.
/// DESTRUCTIVE: the confirmer gate runs **before** this is called.
pub async fn restart_on_host(
    exec: &dyn HostExec,
    host_name: &str,
    project_name: &str,
    config_files: &[impl AsRef<str>],
) -> Result<Value> {
    let mut args = compose_base(project_name, config_files)?;
    args.push("restart");
    let out = exec.run("docker", &args).await?;
    Ok(json!({
        "host": host_name,
        "project": project_name,
        "action": "restart",
        "succeeded": out.exit_code == Some(0),
        "exit_code": out.exit_code,
        "stdout": out.stdout.trim(),
        "stderr": out.stderr.trim(),
    }))
}

// ─────────────────────────────── recreate ─────────────────────────────────────

/// Run `docker compose -f <file> up -d --force-recreate`.
/// DESTRUCTIVE: the confirmer gate runs **before** this is called.
pub async fn recreate_on_host(
    exec: &dyn HostExec,
    host_name: &str,
    project_name: &str,
    config_files: &[impl AsRef<str>],
) -> Result<Value> {
    let mut args = compose_base(project_name, config_files)?;
    args.extend_from_slice(&["up", "-d", "--force-recreate"]);
    let out = exec.run("docker", &args).await?;
    Ok(json!({
        "host": host_name,
        "project": project_name,
        "action": "recreate",
        "succeeded": out.exit_code == Some(0),
        "exit_code": out.exit_code,
        "stdout": out.stdout.trim(),
        "stderr": out.stderr.trim(),
    }))
}

// ─────────────────────────────── logs ─────────────────────────────────────────

/// Parsed log options for `compose logs`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ComposeLogOptions {
    /// Tail N lines. None = docker compose default (all).
    pub lines: Option<u32>,
    /// Since: duration string, RFC3339 timestamp, or unix seconds.
    /// Passed through to `docker compose logs --since` unchanged.
    pub since: Option<String>,
    /// Specific service to fetch logs from. None = all services.
    pub service: Option<String>,
}

/// Run `docker compose -f <file> logs [--tail N] [--since T] [<service>]`.
/// Read-only: not gated.
pub async fn logs_on_host(
    exec: &dyn HostExec,
    host_name: &str,
    project_name: &str,
    config_files: &[impl AsRef<str>],
    opts: &ComposeLogOptions,
) -> Result<Value> {
    let tail_str;
    let mut args = compose_base(project_name, config_files)?;
    args.push("logs");
    args.push("--no-color");
    if let Some(n) = opts.lines {
        tail_str = n.to_string();
        args.push("--tail");
        args.push(&tail_str);
    }
    if let Some(ref since) = opts.since {
        args.push("--since");
        args.push(since.as_str());
    }
    if let Some(ref svc) = opts.service {
        validate_service_name(svc)?;
        args.extend_from_slice(&["--", svc.as_str()]);
    }
    let out = run_read_only(exec, &args, config_files).await?;
    Ok(json!({
        "host": host_name,
        "project": project_name,
        "logs": out.stdout.trim(),
        "exit_code": out.exit_code,
        "stderr": out.stderr.trim(),
    }))
}

// ─────────────────────────────── build ────────────────────────────────────────

/// Run `docker compose -f <file> build [<service>]`. Not gated (compose build
/// builds images but does not destroy state — parity with synapse-mcp).
pub async fn build_on_host(
    exec: &dyn HostExec,
    host_name: &str,
    project_name: &str,
    config_files: &[impl AsRef<str>],
    service: Option<&str>,
) -> Result<Value> {
    let mut args = compose_base(project_name, config_files)?;
    args.push("build");
    if let Some(svc) = service {
        validate_service_name(svc)?;
        args.extend_from_slice(&["--", svc]);
    }
    let out = exec.run("docker", &args).await?;
    Ok(json!({
        "host": host_name,
        "project": project_name,
        "action": "build",
        "succeeded": out.exit_code == Some(0),
        "exit_code": out.exit_code,
        "stdout": out.stdout.trim(),
        "stderr": out.stderr.trim(),
    }))
}

// ─────────────────────────────── pull ─────────────────────────────────────────

/// Run `docker compose -f <file> pull [<service>]`. Not gated (parity with
/// synapse-mcp; pull brings images down, doesn't destroy existing state).
pub async fn pull_on_host(
    exec: &dyn HostExec,
    host_name: &str,
    project_name: &str,
    config_files: &[impl AsRef<str>],
    service: Option<&str>,
) -> Result<Value> {
    let mut args = compose_base(project_name, config_files)?;
    args.push("pull");
    if let Some(svc) = service {
        validate_service_name(svc)?;
        args.extend_from_slice(&["--", svc]);
    }
    let out = exec.run("docker", &args).await?;
    Ok(json!({
        "host": host_name,
        "project": project_name,
        "action": "pull",
        "succeeded": out.exit_code == Some(0),
        "exit_code": out.exit_code,
        "stdout": out.stdout.trim(),
        "stderr": out.stderr.trim(),
    }))
}
