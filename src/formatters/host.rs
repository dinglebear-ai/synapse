//! Host and system domain formatters.
//!
//! All functions take `&serde_json::Value` and return `String` markdown.
//!
//! ## STYLE.md compliance
//! - §3.1  Plain text titles
//! - §3.2  Summary lines with pipe separators
//! - §3.3  Legend for mixed states
//! - §3.6  Freshness timestamp for volatile data (CPU, memory, disk)
//! - §4.1  Symbols: ● online, ⚠ degraded, ○ offline, ✗ errors
//! - §10.2 Warning thresholds: MEM >90%, DISK >85%

use serde_json::Value;

use crate::formatters::{
    format_bytes, format_timestamp, host_error_lines, markdown_code_block, str_field,
};

// ──────────────────────────────────────────────
// Host status
// ──────────────────────────────────────────────

/// Format the status of each host as a markdown table.
///
/// Expects `{"status": [{"name", "connected", "containerCount", "runningCount",
/// "failedServiceCount"}], "errors": {host: message}}`. A host under `errors`
/// is shown as offline.
///
/// Sorts offline hosts first (severity-first per STYLE.md §12).
///
/// # Example output
///
/// ```text
/// Homelab Host Status
/// Hosts: 2 | Online: 1 | Offline: 1
/// Legend: ● online  ○ offline
///
/// | Host | Status | Containers | Running |
/// |------|--------|------------|---------|
/// | boops | ○ Offline (Timeout) | — | — |
/// | edgehost | ● Online | 10 | 8 |
/// ```
pub fn render_host_status_markdown(data: &Value) -> String {
    let mut offline: Vec<String> = Vec::new();
    let mut degraded: Vec<String> = Vec::new();
    let mut online: Vec<String> = Vec::new();

    for (host, error) in data
        .get("errors")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
    {
        let error = table_cell(error.as_str().unwrap_or("no answer"));
        offline.push(format!("| {host} | ○ Offline ({error}) | — | — |"));
    }
    for host in data
        .get("status")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let name = str_field(host, "name");
        let number = |key: &str| host.get(key).and_then(Value::as_u64).unwrap_or(0);
        let counts = format!("{} | {}", number("containerCount"), number("runningCount"));
        match number("failedServiceCount") {
            _ if host.get("connected").and_then(Value::as_bool) != Some(true) => {
                offline.push(format!("| {name} | ○ Offline | {counts} |"));
            }
            0 => online.push(format!("| {name} | ● Online | {counts} |")),
            failed => degraded.push(format!(
                "| {name} | ⚠ Online, failed services: {failed} | {counts} |"
            )),
        }
    }

    let online_count = degraded.len() + online.len();
    let total = offline.len() + online_count;
    if total == 0 {
        return "Homelab Host Status\n\nNo hosts found.".to_owned();
    }

    let mut lines = vec![
        "Homelab Host Status".to_owned(),
        format!(
            "Hosts: {total} | Online: {online_count} | Offline: {}",
            offline.len()
        ),
    ];
    if !offline.is_empty() && online_count > 0 {
        lines.push("Legend: ● online  ○ offline".to_owned());
    }
    lines.push(String::new());
    lines.push("| Host | Status | Containers | Running |".to_owned());
    lines.push("|------|--------|------------|---------|".to_owned());
    lines.extend(offline);
    lines.extend(degraded);
    lines.extend(online);
    lines.join("\n")
}

/// Keep a message on one line, and out of the way of the table's borders.
fn table_cell(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .replace('|', "\\|")
}

// ──────────────────────────────────────────────
// Host resources
// ──────────────────────────────────────────────

/// Format how busy each host is as markdown.
///
/// Expects `{"resources": [{"host", "cpu": {"loadAvg": {"load1", "load5",
/// "load15"}}, "memory": {"totalKb", "usedKb", "usagePercent"}, "disk"}],
/// "errors"}`, where `disk` is the text of `df -h`.
///
/// # Example output
///
/// ```text
/// Host Resources
/// As of (UTC): 11:45:30 | 02/13/2026
///
/// ### edgehost
/// - **Load:** 1.00, 1.50, 2.00
/// - **Memory:** 15.0 GB / 16.0 GB (94% ⚠)
///
/// **Disks:** ⚠ over 85% full
/// (the table of `df -h`, in a code block)
/// ```
pub fn render_host_resources_markdown(data: &Value) -> String {
    let mut lines = vec!["Host Resources".to_owned(), format_timestamp()];

    let hosts = data
        .get("resources")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default();
    for entry in hosts {
        lines.push(String::new());
        lines.push(format!("### {}", str_field(entry, "host")));

        let load = |key: &str| entry["cpu"]["loadAvg"][key].as_f64().unwrap_or(0.0);
        lines.push(format!(
            "- **Load:** {:.2}, {:.2}, {:.2}",
            load("load1"),
            load("load5"),
            load("load15")
        ));

        let memory = |key: &str| entry["memory"][key].as_u64().unwrap_or(0);
        let percent = memory("usagePercent");
        lines.push(format!(
            "- **Memory:** {} / {} ({percent}%{})",
            format_bytes(memory("usedKb").saturating_mul(1024)),
            format_bytes(memory("totalKb").saturating_mul(1024)),
            if percent > 90 { " ⚠" } else { "" }
        ));

        let disk = entry.get("disk").and_then(Value::as_str).unwrap_or("");
        if !disk.is_empty() {
            let full = disk.lines().any(|line| {
                line.split_whitespace()
                    .find_map(|column| column.strip_suffix('%')?.parse::<u64>().ok())
                    .is_some_and(|used| used > 85)
            });
            lines.push(String::new());
            lines.push(format!(
                "**Disks:**{}",
                if full { " ⚠ over 85% full" } else { "" }
            ));
            lines.push(markdown_code_block(None, disk));
        }
    }

    let errors = host_error_lines(data);
    if !errors.is_empty() {
        lines.push(String::new());
        lines.extend(errors);
    } else if hosts.is_empty() {
        lines.push(String::new());
        lines.push("No hosts found.".to_owned());
    }
    lines.join("\n")
}

// ──────────────────────────────────────────────
// Host ports
// ──────────────────────────────────────────────

/// Format the ports of a host's containers as markdown.
///
/// Expects `{"host", "ports": [{"container", "state", "hostIp", "hostPort",
/// "containerPort", "protocol"}], "total", "hasMore"}`. `hostPort` is null for
/// a port that only other containers can reach.
///
/// # Example output
///
/// ```text
/// Port Mappings - edgehost
/// Showing 2 of 2
///
/// | Container | State | Host | Container port |
/// |-----------|-------|------|----------------|
/// | web | running | 0.0.0.0:8080 | 80/tcp |
/// | db | running | not published | 5432/tcp |
/// ```
pub fn render_host_ports_markdown(data: &Value) -> String {
    let host = str_field(data, "host");
    let ports = data
        .get("ports")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default();
    let total = data
        .get("total")
        .and_then(Value::as_u64)
        .unwrap_or(ports.len() as u64);

    if ports.is_empty() {
        return if total == 0 {
            format!("Port Mappings - {host}\n\nNo ports found.")
        } else {
            format!("Port Mappings - {host}\n\nNo more ports. There are {total} in all.")
        };
    }

    let mut lines = vec![
        format!("Port Mappings - {host}"),
        format!("Showing {} of {total}", ports.len()),
        String::new(),
        "| Container | State | Host | Container port |".to_owned(),
        "|-----------|-------|------|----------------|".to_owned(),
    ];
    for port in ports {
        let published = match port.get("hostPort").and_then(Value::as_u64) {
            Some(number) => match port.get("hostIp").and_then(Value::as_str) {
                Some(ip) if ip.contains(':') => format!("[{ip}]:{number}"),
                Some(ip) if !ip.is_empty() => format!("{ip}:{number}"),
                _ => number.to_string(),
            },
            None => "not published".to_owned(),
        };
        lines.push(format!(
            "| {} | {} | {published} | {}/{} |",
            str_field(port, "container"),
            str_field(port, "state"),
            port.get("containerPort")
                .and_then(Value::as_u64)
                .unwrap_or(0),
            str_field(port, "protocol"),
        ));
    }
    lines.join("\n")
}
