//! Docker system domain formatters.
//!
//! All functions take `&serde_json::Value` and return `String` markdown.
//!
//! The data is what [`FluxService`](crate::flux_service::FluxService) returns:
//! `{"<key>": [...], "count", "partial", "errors": {host: message}}`, where each
//! entry names its `host`.
//!
//! ## STYLE.md compliance
//! - §3.1  Plain text titles
//! - §3.2  Summary lines
//! - §4.1  ✗ for errors (no emoji)

use serde_json::Value;

use crate::formatters::{format_bytes, host_error_lines, str_field};

// ──────────────────────────────────────────────
// Docker info
// ──────────────────────────────────────────────

/// Format `docker info --format '{{json .}}'` output as markdown.
///
/// # Example output
///
/// ```text
/// Docker System Info
///
/// - Docker: 24.0.5 (API 1.43)
/// - Containers: 12 running / 15 total
/// - Images: 28
/// - OS: linux (x86_64)
/// - Storage: overlay2
/// ```
pub fn render_docker_info_markdown(data: &Value) -> String {
    if let Some(entries) = data.get("info").and_then(|v| v.as_array()) {
        return render_flattened_docker_info(entries, data);
    }

    let available = data
        .get("available")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);

    if !available {
        let error = data
            .get("error")
            .and_then(|v| v.as_str())
            .or_else(|| data.get("stderr").and_then(|v| v.as_str()))
            .unwrap_or("Docker unavailable");
        return format!("Docker System Info\n\n✗ {error}");
    }

    let stdout = data.get("stdout").and_then(|v| v.as_str()).unwrap_or("{}");
    let info: Value = serde_json::from_str(stdout).unwrap_or_default();

    let docker_version = str_field(&info, "ServerVersion");
    let api_version = info
        .get("Server")
        .and_then(|s| s.get("Components"))
        .and_then(|c| c.as_array())
        .and_then(|arr| arr.first())
        .and_then(|c| c.get("Details"))
        .and_then(|d| d.get("ApiVersion"))
        .and_then(|v| v.as_str())
        .unwrap_or("—");
    let os_type = str_field(&info, "OSType");
    let arch = str_field(&info, "Architecture");
    let kernel = str_field(&info, "KernelVersion");
    let cpus = info.get("NCPU").and_then(|v| v.as_u64()).unwrap_or(0);
    let mem_bytes = info.get("MemTotal").and_then(|v| v.as_u64()).unwrap_or(0);
    let storage_driver = str_field(&info, "Driver");
    let containers_running = info
        .get("ContainersRunning")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let containers_total = info.get("Containers").and_then(|v| v.as_u64()).unwrap_or(0);
    let images = info.get("Images").and_then(|v| v.as_u64()).unwrap_or(0);

    let mut lines: Vec<String> = Vec::new();
    lines.push("Docker System Info".to_owned());
    lines.push(String::new());
    lines.push(format!("- Docker: {docker_version} (API {api_version})"));
    lines.push(format!("- OS: {os_type} ({arch})"));
    lines.push(format!("- Kernel: {kernel}"));
    lines.push(format!(
        "- CPUs: {cpus} | Memory: {}",
        format_bytes(mem_bytes)
    ));
    lines.push(format!("- Storage: {storage_driver}"));
    lines.push(format!(
        "- Containers: {containers_running} running / {containers_total} total"
    ));
    lines.push(format!("- Images: {images}"));

    lines.join("\n")
}

fn render_flattened_docker_info(entries: &[Value], data: &Value) -> String {
    let mut lines = vec!["Docker System Info".to_owned(), String::new()];

    if entries.is_empty() {
        lines.push("✗ Docker unavailable".to_owned());
        lines.extend(host_error_lines(data));
        return lines.join("\n");
    }

    for entry in entries {
        let host = entry
            .get("host")
            .and_then(|v| v.as_str())
            .unwrap_or("unknown");
        let info = entry.get("info").unwrap_or(entry);
        let docker_version = str_field(info, "ServerVersion");
        let os_type = str_field(info, "OSType");
        let arch = str_field(info, "Architecture");
        let kernel = str_field(info, "KernelVersion");
        let cpus = info.get("NCPU").and_then(|v| v.as_u64()).unwrap_or(0);
        let mem_bytes = info.get("MemTotal").and_then(|v| v.as_u64()).unwrap_or(0);
        let storage_driver = str_field(info, "Driver");
        let containers_running = info
            .get("ContainersRunning")
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        let containers_total = info.get("Containers").and_then(|v| v.as_u64()).unwrap_or(0);
        let images = info.get("Images").and_then(|v| v.as_u64()).unwrap_or(0);

        lines.push(host.to_string());
        lines.push(format!("- Docker: {docker_version}"));
        lines.push(format!("- OS: {os_type} ({arch})"));
        lines.push(format!("- Kernel: {kernel}"));
        lines.push(format!(
            "- CPUs: {cpus} | Memory: {}",
            format_bytes(mem_bytes)
        ));
        lines.push(format!("- Storage: {storage_driver}"));
        lines.push(format!(
            "- Containers: {containers_running} running / {containers_total} total"
        ));
        lines.push(format!("- Images: {images}"));
        lines.push(String::new());
    }

    if let Some(errors) = data.get("errors").and_then(|v| v.as_object())
        && !errors.is_empty()
    {
        lines.push("Errors".to_owned());
        for (host, error) in errors {
            let error = error.as_str().unwrap_or("Docker unavailable");
            lines.push(format!("- {host}: {error}"));
        }
    }

    while lines.last().is_some_and(|line| line.is_empty()) {
        lines.pop();
    }
    lines.join("\n")
}

// ──────────────────────────────────────────────
// Docker disk usage (df)
// ──────────────────────────────────────────────

/// Format the disk usage of each server as markdown.
///
/// Expects `{"df": [{"host", "df": {"ImageUsage": {...}, ...}}], "errors"}`.
///
/// # Example output
///
/// ```text
/// Docker Disk Usage
///
/// | Host | Type | Count | Active | Size | Reclaimable |
/// |------|------|-------|--------|------|-------------|
/// | nas | Images | 5 | 3 | 1.2 GB | 800.0 MB |
/// ```
pub fn render_docker_df_markdown(data: &Value) -> String {
    const KINDS: [(&str, &str); 4] = [
        ("Images", "ImageUsage"),
        ("Containers", "ContainerUsage"),
        ("Volumes", "VolumeUsage"),
        ("Build cache", "BuildCacheUsage"),
    ];

    let mut rows: Vec<String> = Vec::new();
    let mut notes: Vec<String> = Vec::new();
    for entry in items(data, "df") {
        let host = str_field(entry, "host");
        let usage = entry.get("df").unwrap_or(entry);
        if KINDS.iter().all(|(_, key)| !usage[*key].is_object()) {
            // Docker before 29 reports its disk usage in another form.
            notes.push(format!(
                "{host}: this version of Docker doesn't report its disk usage in a form Synapse reads (Docker 29 does)"
            ));
            continue;
        }
        for (label, key) in KINDS {
            let Some(kind) = usage.get(key).filter(|value| value.is_object()) else {
                continue;
            };
            // Docker leaves out the numbers that are 0.
            let number = |field: &str| kind.get(field).and_then(Value::as_u64).unwrap_or(0);
            rows.push(format!(
                "| {host} | {label} | {} | {} | {} | {} |",
                number("TotalCount"),
                number("ActiveCount"),
                format_bytes(number("TotalSize")),
                format_bytes(number("Reclaimable")),
            ));
        }
    }

    let mut lines = vec!["Docker Disk Usage".to_owned()];
    if !rows.is_empty() {
        lines.push(String::new());
        lines.push("| Host | Type | Count | Active | Size | Reclaimable |".to_owned());
        lines.push("|------|------|-------|--------|------|-------------|".to_owned());
        lines.extend(rows);
    }
    notes.extend(host_error_lines(data));
    push_notes(&mut lines, notes, "No disk usage data available.");
    lines.join("\n")
}

// ──────────────────────────────────────────────
// Docker images
// ──────────────────────────────────────────────

/// Format the images of each server as markdown.
///
/// Expects `{"images": [{"host", "id", "tags", "size"}], "errors"}`.
///
/// # Example output
///
/// ```text
/// Docker Images
/// Showing 1 images
///
/// | Host | ID | Repository:Tag | Size |
/// |------|----|----------------|------|
/// | nas | 8ec0ea39ad92 | nginx:latest | 142.0 MB |
/// ```
pub fn render_docker_images_markdown(data: &Value) -> String {
    let images = items(data, "images");
    let mut lines = vec!["Docker Images".to_owned()];
    if !images.is_empty() {
        lines.push(format!("Showing {} images", images.len()));
        lines.push(String::new());
        lines.push("| Host | ID | Repository:Tag | Size |".to_owned());
        lines.push("|------|----|----------------|------|".to_owned());
    }
    for image in images {
        let id = str_field(image, "id");
        let id: String = id
            .strip_prefix("sha256:")
            .unwrap_or(id)
            .chars()
            .take(12)
            .collect();
        let tags: Vec<&str> = items(image, "tags")
            .iter()
            .filter_map(Value::as_str)
            .collect();
        let tags = if tags.is_empty() {
            "<none>".to_owned()
        } else {
            tags.join(", ")
        };
        let size = image.get("size").and_then(Value::as_u64).unwrap_or(0);
        lines.push(format!(
            "| {} | {id} | {tags} | {} |",
            str_field(image, "host"),
            format_bytes(size)
        ));
    }
    push_notes(&mut lines, host_error_lines(data), "No images found.");
    lines.join("\n")
}

// ──────────────────────────────────────────────
// Docker networks
// ──────────────────────────────────────────────

/// Format the networks of each server as markdown.
///
/// Expects `{"networks": [{"host", "Name", "Driver", "Scope"}], "errors"}`.
///
/// # Example output
///
/// ```text
/// Docker Networks
/// Showing 2 networks
///
/// - nas: bridge (bridge, local)
/// - nas: myapp_net (overlay, swarm)
/// ```
pub fn render_docker_networks_markdown(data: &Value) -> String {
    let networks = items(data, "networks");
    let mut lines = vec!["Docker Networks".to_owned()];
    if !networks.is_empty() {
        lines.push(format!("Showing {} networks", networks.len()));
        lines.push(String::new());
    }
    for network in networks {
        lines.push(format!(
            "- {}: {} ({}, {})",
            str_field(network, "host"),
            str_field(network, "Name"),
            str_field(network, "Driver"),
            str_field(network, "Scope"),
        ));
    }
    push_notes(&mut lines, host_error_lines(data), "No networks found.");
    lines.join("\n")
}

// ──────────────────────────────────────────────
// Docker volumes
// ──────────────────────────────────────────────

/// Format the volumes of each server as markdown.
///
/// Expects `{"volumes": [{"host", "Name", "Driver"}], "errors"}`. Anonymous
/// volumes have a 64-character name, which is cut to 16.
///
/// # Example output
///
/// ```text
/// Docker Volumes
/// Showing 2 volumes | named: 1 | anonymous: 1
///
/// - nas: myapp_data (local)
/// - nas: 1a2b3c4d5e6f7a8b… (anon) (local)
/// ```
pub fn render_docker_volumes_markdown(data: &Value) -> String {
    let volumes = items(data, "volumes");
    let mut lines = vec!["Docker Volumes".to_owned()];
    if !volumes.is_empty() {
        let anonymous = volumes
            .iter()
            .filter(|volume| is_anonymous_volume(str_field(volume, "Name")))
            .count();
        lines.push(format!(
            "Showing {} volumes | named: {} | anonymous: {anonymous}",
            volumes.len(),
            volumes.len() - anonymous
        ));
        lines.push(String::new());
    }
    for volume in volumes {
        let name = str_field(volume, "Name");
        lines.push(format!(
            "- {}: {} ({})",
            str_field(volume, "host"),
            format_volume_name(name),
            str_field(volume, "Driver")
        ));
    }
    push_notes(&mut lines, host_error_lines(data), "No volumes found.");
    lines.join("\n")
}

/// The array under `key`, or an empty slice.
fn items<'a>(data: &'a Value, key: &str) -> &'a [Value] {
    data.get(key)
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default()
}

/// Add the closing notes: which servers didn't answer, or `empty` when there
/// is neither a result nor an error.
fn push_notes(lines: &mut Vec<String>, notes: Vec<String>, empty: &str) {
    let has_rows = lines.len() > 1;
    if !notes.is_empty() {
        lines.push(String::new());
        lines.extend(notes);
    } else if !has_rows {
        lines.push(String::new());
        lines.push(empty.to_owned());
    }
}

/// Detect anonymous (SHA256 hash) volume names.
fn is_anonymous_volume(name: &str) -> bool {
    name.len() == 64 && name.chars().all(|c| c.is_ascii_hexdigit())
}

/// Format a volume name: truncate anonymous hashes to 16 chars + `… (anon)`.
fn format_volume_name(name: &str) -> String {
    if is_anonymous_volume(name) {
        format!("{}… (anon)", &name[..16])
    } else {
        name.to_owned()
    }
}

// ──────────────────────────────────────────────
// Docker host status
// ──────────────────────────────────────────────

/// Format the combined host status (docker info + host) as markdown.
pub fn render_docker_host_status_markdown(data: &Value) -> String {
    let host = data.get("host").and_then(|v| v.as_str()).unwrap_or("local");
    let docker_data = data.get("docker").cloned().unwrap_or_default();

    let docker_section = render_docker_info_markdown(&docker_data);

    format!("Host Status — {host}\n\n{docker_section}")
}
