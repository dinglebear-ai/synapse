//! Docker Compose domain formatters.
//!
//! All functions take `&serde_json::Value` and return `String` markdown.
//!
//! The data is what [`FluxService`](crate::flux_service::FluxService) returns from
//! `docker compose ls`, `ps`, `up`, `down`, `restart` and `logs`.
//!
//! ## STYLE.md compliance
//! - §3.1  Plain text titles
//! - §3.2  Status breakdown summary
//! - §3.3  Legend for mixed states
//! - §3.6  Freshness timestamp
//! - §4.1  Symbols: ● running  ◐ partial  ○ stopped

use serde_json::Value;

use crate::formatters::{format_timestamp, markdown_code_block, str_field, truncate};

#[cfg(test)]
#[path = "compose_tests.rs"]
mod tests;

// ──────────────────────────────────────────────
// Symbols
// ──────────────────────────────────────────────

fn compose_status_symbol(state: &str) -> char {
    match state {
        "running" => '●',
        "partial" => '◐',
        _ => '○',
    }
}

/// Sum up the status `docker compose ls` reports, such as `running(2)` or
/// `exited(1), running(1)`. It is empty for a project that was only found as a
/// file, so nothing of it runs.
fn compose_state(status: &str) -> &'static str {
    let states: Vec<&str> = status
        .split(',')
        .map(|part| part.split('(').next().unwrap_or("").trim())
        .filter(|state| !state.is_empty())
        .collect();
    let running = states
        .iter()
        .filter(|state| state.eq_ignore_ascii_case("running"))
        .count();
    match running {
        0 => "stopped",
        _ if running == states.len() => "running",
        _ => "partial",
    }
}

// ──────────────────────────────────────────────
// Compose list
// ──────────────────────────────────────────────

/// Format a list of compose projects as markdown.
///
/// Expects `{"host", "projects": [{"name", "status", "service_count"}]}`, where
/// `status` is what `docker compose ls` reports.
///
/// Sorts stopped projects first (severity-first per STYLE.md §12).
///
/// # Example output
///
/// ```text
/// Docker Compose Stacks on nas
/// Status breakdown: running: 1, stopped: 1
/// As of (UTC): 11:45:30 | 02/13/2026
/// Legend: ● running  ◐ partial  ○ stopped
///
///   Stack                      Status     Containers
///   -------------------------  ---------- ----------
/// ○ oldapp                     stopped    —
/// ● myapp                      running    3
/// ```
pub fn render_compose_list_markdown(data: &Value) -> String {
    let host = str_field(data, "host");
    let projects = data
        .get("projects")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default();
    if projects.is_empty() {
        return format!("Docker Compose Stacks on {host}\n\nNo compose projects found.");
    }

    let mut rows: Vec<(&str, &Value)> = projects
        .iter()
        .map(|project| {
            let status = project.get("status").and_then(Value::as_str).unwrap_or("");
            (compose_state(status), project)
        })
        .collect();
    rows.sort_by_key(|(state, _)| match *state {
        "stopped" => 0u8,
        "partial" => 1,
        _ => 2,
    });

    let breakdown: Vec<String> = ["running", "partial", "stopped"]
        .iter()
        .filter_map(|wanted| {
            let count = rows.iter().filter(|(state, _)| state == wanted).count();
            (count > 0).then(|| format!("{wanted}: {count}"))
        })
        .collect();

    let mut lines = vec![
        format!("Docker Compose Stacks on {host}"),
        format!("Status breakdown: {}", breakdown.join(", ")),
        format_timestamp(),
    ];
    if breakdown.len() > 1 {
        lines.push("Legend: ● running  ◐ partial  ○ stopped".to_owned());
    }
    lines.push(String::new());
    lines.push("  Stack                      Status     Containers".to_owned());
    lines.push("  -------------------------  ---------- ----------".to_owned());
    for (state, project) in rows {
        let containers = match project.get("service_count").and_then(Value::as_u64) {
            Some(count) if count > 0 => count.to_string(),
            _ => "—".to_owned(),
        };
        lines.push(format!(
            "{} {:<25}  {state:<10} {containers}",
            compose_status_symbol(state),
            truncate(str_field(project, "name"), 25),
        ));
    }
    lines.join("\n")
}

// ──────────────────────────────────────────────
// Compose status (per-project service detail)
// ──────────────────────────────────────────────

/// Format the containers of one compose project as markdown.
///
/// Expects `{"host", "project", "output"}`, where `output` is what
/// `docker compose ps --format json` prints: one JSON object per line, or one
/// array in older versions. Output that can't be read is shown as it is.
///
/// Sorts stopped containers first (severity-first per STYLE.md §12).
///
/// # Example output
///
/// ```text
/// Compose Stack: myapp on nas
/// Containers: 2 | Running: 2
/// As of (UTC): 11:45:30 | 02/13/2026
///
///   Service                    Status     Health     Ports
///   -------------------------  ---------- ---------- ---------------
/// ● web                        running    healthy    80→80
/// ● db                         running    —          —
/// ```
pub fn render_compose_status_markdown(data: &Value) -> String {
    let title = format!(
        "Compose Stack: {} on {}",
        str_field(data, "project"),
        str_field(data, "host")
    );
    let output = data
        .get("output")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    if let Some(failure) = compose_failure(data) {
        return format!("{title}\n{failure}");
    }
    if output.is_empty() {
        return format!("{title}\n\nNo containers are running.");
    }

    let mut services: Vec<Value> = Vec::new();
    let mut unreadable = false;
    for line in output.lines().filter(|line| !line.trim().is_empty()) {
        match serde_json::from_str(line) {
            Ok(Value::Array(array)) => services.extend(array),
            Ok(service @ Value::Object(_)) => services.push(service),
            _ => unreadable = true,
        }
    }
    if services.is_empty() {
        if !unreadable {
            return format!("{title}\n\nNo containers are running.");
        }
        return format!("{title}\n\n{}", markdown_code_block(None, output));
    }

    let is_running = |service: &Value| str_field(service, "State").eq_ignore_ascii_case("running");
    services.sort_by_key(is_running);
    let running = services
        .iter()
        .filter(|service| is_running(service))
        .count();

    let mut lines = vec![
        title,
        format!("Containers: {} | Running: {running}", services.len()),
        format_timestamp(),
    ];
    if running > 0 && running < services.len() {
        lines.push("Legend: ● running  ○ stopped".to_owned());
    }
    lines.push(String::new());
    lines.push("  Service                    Status     Health     Ports".to_owned());
    lines.push("  -------------------------  ---------- ---------- ---------------".to_owned());
    for service in &services {
        let symbol = if is_running(service) { '●' } else { '○' };
        let health = match service.get("Health").and_then(Value::as_str) {
            Some(health) if !health.is_empty() => health,
            _ => "—",
        };
        lines.push(format!(
            "{symbol} {:<25}  {:<10} {health:<10} {}",
            truncate(str_field(service, "Service"), 25),
            str_field(service, "State").to_ascii_lowercase(),
            published_ports(service),
        ));
    }
    if unreadable {
        lines.push(String::new());
        lines.push("⚠ The list is too long, so some containers are missing.".to_owned());
    }
    lines.join("\n")
}

/// The published ports of a service, such as `8080→80`. Docker lists a port
/// once for IPv4 and once for IPv6, and port 0 when it isn't published.
fn published_ports(service: &Value) -> String {
    let mut ports: Vec<String> = Vec::new();
    for publisher in service
        .get("Publishers")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let number = |key: &str| publisher.get(key).and_then(Value::as_u64).unwrap_or(0);
        if number("PublishedPort") == 0 {
            continue;
        }
        let port = format!("{}→{}", number("PublishedPort"), number("TargetPort"));
        if !ports.contains(&port) {
            ports.push(port);
        }
    }
    if ports.is_empty() {
        "—".to_owned()
    } else {
        ports.join(",")
    }
}

// ──────────────────────────────────────────────
// Compose lifecycle one-liners
// ──────────────────────────────────────────────

/// Format a compose up result.
pub fn render_compose_up_markdown(data: &Value) -> String {
    render_compose_result("Compose Up", data)
}

/// Format a compose down result.
pub fn render_compose_down_markdown(data: &Value) -> String {
    render_compose_result("Compose Down", data)
}

/// Format a compose restart result.
pub fn render_compose_restart_markdown(data: &Value) -> String {
    render_compose_result("Compose Restart", data)
}

/// Say whether a compose command worked, with the last lines it printed.
/// Compose reports its progress on stderr, also when all goes well.
fn render_compose_result(title: &str, data: &Value) -> String {
    let result = compose_failure(data).unwrap_or_else(|| format!("✓ Done{}", last_lines(data)));
    format!(
        "{title} for {} on {}\n{result}",
        str_field(data, "project"),
        str_field(data, "host")
    )
}

/// What went wrong, if a compose command didn't end with exit code 0. The code
/// is null when something stopped the command.
fn compose_failure(data: &Value) -> Option<String> {
    let reason = match data.get("exit_code").and_then(Value::as_i64) {
        Some(0) => return None,
        Some(code) => format!("exit code {code}"),
        None => "it was stopped before it was done".to_owned(),
    };
    Some(format!("✗ Failed ({reason}){}", last_lines(data)))
}

/// The last lines a compose command printed, in a code block after an empty
/// line, or nothing when it printed nothing.
fn last_lines(data: &Value) -> String {
    const LIMIT: usize = 30;
    let printed: Vec<&str> = ["stdout", "stderr"]
        .iter()
        .filter_map(|key| data.get(*key).and_then(Value::as_str))
        .flat_map(str::lines)
        .map(str::trim_end)
        .filter(|line| !line.is_empty())
        .collect();
    if printed.is_empty() {
        return String::new();
    }
    let last = &printed[printed.len().saturating_sub(LIMIT)..];
    format!("\n\n{}", markdown_code_block(None, &last.join("\n")))
}

/// Format compose logs as markdown.
pub fn render_compose_logs_markdown(data: &Value) -> String {
    let project = str_field(data, "project");
    let host = str_field(data, "host");
    let logs_raw = data.get("logs").and_then(|v| v.as_str()).unwrap_or("");
    if let Some(failure) = compose_failure(data) {
        return format!("Container Logs for {project} on {host}\n{failure}");
    }
    if logs_raw.is_empty() {
        return format!("Container Logs for {project} on {host}\n\nNo logs found.");
    }
    let log_lines: Vec<&str> = logs_raw.lines().collect();
    let timestamp = format_timestamp();
    let summary = format!(
        "Lines returned: {} | truncated: no | follow: no",
        log_lines.len()
    );

    const PREVIEW_THRESHOLD: usize = 10;
    let log_output = if log_lines.len() <= PREVIEW_THRESHOLD {
        log_lines.join("\n")
    } else {
        let first5 = log_lines[..5].join("\n");
        let last5 = log_lines[log_lines.len() - 5..].join("\n");
        format!("Preview (first 5):\n{first5}\n  ...\n\nPreview (last 5):\n{last5}\n  ...")
    };

    format!("Container Logs for {project} on {host}\n{summary}\n{timestamp}\n\n{log_output}")
}
