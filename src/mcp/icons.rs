//! The pictures apps show for this server and its tools.
//!
//! They are links to the files in `assets/`, so a long tool list stays small.

use rmcp::model::Icon;

const ASSETS: &str = "https://raw.githubusercontent.com/dinglebear-ai/synapse/main/assets";

/// A word in a tool's name, and the picture for it. The first match wins.
const TOOL_ICONS: &[(&str, &str)] = &[
    ("help", "circle-question-mark"),
    ("flux_compose", "blocks"),
    ("container_exec", "terminal"),
    ("container_logs", "scroll-text"),
    ("container_search", "search"),
    ("container", "container"),
    ("prune", "brush-cleaning"),
    ("docker_df", "chart-pie"),
    ("docker_info", "info"),
    ("docker_networks", "network"),
    ("docker_volumes", "hard-drive"),
    ("docker", "layers"),
    ("doctor", "stethoscope"),
    ("host_network", "network"),
    ("host_ports", "ethernet-port"),
    ("host_mounts", "hard-drive"),
    ("host_services", "server-cog"),
    ("host_resources", "cpu"),
    ("host", "server"),
    ("logs", "scroll-text"),
    ("zfs", "database"),
    ("exec", "terminal"),
    ("find", "search"),
    ("peek", "folder-search"),
    ("scout_ps", "cpu"),
    ("nodes", "server"),
    ("beam", "file-up"),
    ("delta", "file-diff"),
    ("emit", "radio"),
    ("scout_df", "chart-pie"),
];

/// The server's logo. PNG comes first, because every app has to support it.
pub(super) fn server_icons() -> Vec<Icon> {
    vec![
        Icon::new(format!("{ASSETS}/brand/icon-512.png"))
            .with_mime_type("image/png")
            .with_sizes(vec!["512x512".to_owned()]),
        Icon::new(format!("{ASSETS}/brand/icon.svg"))
            .with_mime_type("image/svg+xml")
            .with_sizes(vec!["any".to_owned()]),
    ]
}

/// The picture of one tool, or the server's logo when no word matches.
pub(super) fn tool_icons(name: &str) -> Vec<Icon> {
    let file = TOOL_ICONS
        .iter()
        .find(|(word, _)| name.contains(word))
        .map_or_else(
            || "brand/icon-64.png".to_owned(),
            |(_, icon)| format!("icons/{icon}.png"),
        );
    vec![
        Icon::new(format!("{ASSETS}/{file}"))
            .with_mime_type("image/png")
            .with_sizes(vec!["64x64".to_owned()]),
    ]
}

#[cfg(test)]
#[path = "icons_tests.rs"]
mod tests;
