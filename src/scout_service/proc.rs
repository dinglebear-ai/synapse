//! Scout process / disk operations: `ps`, `df`.
//!
//! Both run via the `HostExec` seam (local or SSH) so they work on any
//! configured host without spawning a shell.

use anyhow::{Result, bail};
use serde_json::{Value, json};

#[cfg(test)]
#[path = "proc_tests.rs"]
mod tests;

use crate::flux_service::host::{HostExec, LocalExec, RemoteExec, is_local_host};
use crate::ssh::SshExecutor;
use crate::synapse::{HostConfig, validate_safe_path};

/// Valid sort fields for `ps --sort`.
const VALID_PS_SORTS: &[&str] = &["cpu", "mem", "pid", "time"];

/// Runs the `ps` command in `ARGV[1]` and prints its header, then at most
/// `ARGV[2]` processes whose user starts with `ARGV[3]` and whose line contains
/// `ARGV[4]`, up to about 15,000 bytes. It fails when `ps` fails.
///
/// The exec layer keeps only the first 16 KiB of an answer, and the full list is
/// often longer, so a filter that ran here would miss processes. A first line
/// `[truncated]` says that processes were left out for their size. The `awk` of
/// macOS doesn't report that a command failed, so no output at all counts as a
/// failure too. The command
/// is always one of ours: nothing from the caller may go in there, because `awk`
/// hands it to a shell. The filter skips that command, and its own process, which
/// it knows by the name `synapse_ps_filter`: its arguments contain `ARGV[4]`.
const FILTER_PS_AWK: &str = r#"BEGIN {
  synapse_ps_filter = ARGV[1]; keep = ARGV[2] + 0; user = ARGV[3]; want = ARGV[4]
  while ((synapse_ps_filter | getline line) > 0) {
    if (!seen++) { header = line; continue }
    if (index(line, "synapse_ps" "_filter") || index(line, synapse_ps_filter)) continue
    if (line ~ / ps aux( --sort -%?[a-z]+| -[rm])?$/) continue
    if (user != "" && index(line, user) != 1) continue
    if (want != "" && !index(line, want)) continue
    if (count >= keep || cut) continue
    size += length(line) + 1
    if (size > 15000 && count) { cut = 1; continue }
    rows[count++] = line
  }
  failed = close(synapse_ps_filter)
  if (cut) print "[truncated]"
  if (seen) print header
  for (i = 0; i < count; i++) print rows[i]
  exit (failed != 0 || !seen)
}"#;

/// The command that lists all processes, sorted. GNU `ps` takes the key itself.
/// The `ps` of macOS and the BSDs has no `--sort`: it sorts by CPU with `-r` and
/// by memory with `-m`, and `sort` does the rest.
fn ps_command(sort: &str) -> String {
    let by_column = |column: u8| {
        format!(
            "ps aux | {{ IFS= read -r h || exit 1; printf '%s\\n' \"$h\"; \
             sort -k{column},{column}nr; }}"
        )
    };
    // `mem` is not a sort key of GNU ps, and its `cpu` is not the percentage in
    // the %CPU column but a scheduler number that is mostly 0.
    let (gnu, bsd) = match sort {
        "mem" => ("-%mem", "ps aux -m".to_owned()),
        "pid" => ("-pid", by_column(2)),
        "time" => ("-time", by_column(10)),
        _ => ("-%cpu", "ps aux -r".to_owned()),
    };
    format!("case $(uname) in Darwin|*BSD|DragonFly) {bsd};; *) ps aux --sort {gnu};; esac")
}

// ─── ps ──────────────────────────────────────────────────────────────────────

/// List processes on `host`.
///
/// Parameters:
/// - `sort` — one of `cpu|mem|pid|time` (default `cpu`)
/// - `grep` — substring filter applied after sort
/// - `user` — prefix match on user column
/// - `limit` — max rows returned (default 50)
pub async fn ps(
    host: &HostConfig,
    executor: &dyn SshExecutor,
    sort: Option<&str>,
    grep: Option<&str>,
    user: Option<&str>,
    limit: Option<u32>,
) -> Result<Value> {
    let sort_val = sort.unwrap_or("cpu");

    // Defense-in-depth: reject any sort value not in the safe list.
    if !VALID_PS_SORTS.contains(&sort_val) {
        bail!(
            "invalid sort `{sort_val}`; must be one of: {}",
            VALID_PS_SORTS.join(", ")
        );
    }

    let command = ps_command(sort_val);
    let limit = limit.unwrap_or(50) as usize;
    // One more than asked for, to know whether there are more.
    let keep = limit.saturating_add(1).to_string();
    let args = [
        // In the C locale, ps replaces every letter outside ASCII, and a search
        // for one finds nothing. A host without this locale uses C.
        "LC_ALL=C.UTF-8",
        "awk",
        FILTER_PS_AWK,
        &command,
        &keep,
        user.unwrap_or(""),
        grep.unwrap_or(""),
    ];

    let output = if is_local_host(host) {
        LocalExec.run("env", &args).await?
    } else {
        RemoteExec { executor, host }.run("env", &args).await?
    };

    let output = output.require_success(&format!("ps on {}", host.name))?;

    let (raw, mut transport_truncated) = complete_ps_lines(&output.stdout);
    let raw = match raw.strip_prefix("[truncated]\n") {
        Some(rest) => {
            transport_truncated = true;
            rest
        }
        None => raw,
    };

    // Parse: header line + data lines.
    let mut lines: Vec<&str> = raw.lines().collect();
    let header = lines.first().copied().unwrap_or("").to_owned();
    if !lines.is_empty() {
        lines.remove(0);
    }

    // The host has already applied these; they cost nothing to check again.
    if let Some(u) = user {
        lines.retain(|l| l.starts_with(u));
    }
    if let Some(g) = grep {
        lines.retain(|l| l.contains(g));
    }

    let truncated = transport_truncated || lines.len() > limit;
    let rows: Vec<String> = lines
        .into_iter()
        .take(limit)
        .map(|l| l.to_owned())
        .collect();

    Ok(json!({
        "host": host.name,
        "sort": sort_val,
        "header": header,
        "rows": rows,
        "truncated": truncated,
        "transport_truncated": transport_truncated,
    }))
}

// ─── df ──────────────────────────────────────────────────────────────────────

/// Report disk usage on `host`.
///
/// If `path` is supplied it is appended as the positional argument to `df -h`.
/// The path is validated by `validate_safe_path` to prevent option injection.
pub async fn df(
    host: &HostConfig,
    executor: &dyn SshExecutor,
    path: Option<&str>,
) -> Result<Value> {
    if let Some(p) = path {
        validate_safe_path(p)?;
    }

    let path_owned;
    let args: Vec<&str> = match path {
        Some(p) => {
            path_owned = p.to_owned();
            vec!["-h", path_owned.as_str()]
        }
        None => vec!["-h"],
    };

    let output = if is_local_host(host) {
        LocalExec.run("df", &args).await?
    } else {
        RemoteExec { executor, host }.run("df", &args).await?
    }
    .require_success("df")?;

    Ok(json!({
        "host": host.name,
        "path": path,
        "disk_usage": output.stdout.trim(),
    }))
}

// The retained prefix may end mid-row. Never present it as a process.
fn complete_ps_lines(raw: &str) -> (&str, bool) {
    match raw.strip_suffix("\n[truncated]\n") {
        Some(prefix) => (
            prefix
                .rsplit_once('\n')
                .map_or("", |(complete, _)| complete),
            true,
        ),
        None => (raw, false),
    }
}
