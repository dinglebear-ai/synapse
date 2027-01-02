//! `FluxService` driver methods for container ops (B8 + B9).
//!
//! This module holds `impl FluxService` blocks that drive host resolution,
//! bollard client acquisition, and multi-host fanout for container operations.
//! Read-only ops delegate to `container_read`; lifecycle ops delegate to
//! `container_lifecycle`. Both pure modules are unit-testable with `MockDockerClient`.

use anyhow::Result;
use futures::StreamExt;
use serde_json::{Map, Value, json};
use std::sync::Arc;

use super::{
    FluxService,
    container_read::{self, ListFilters, LogOptions},
};
use crate::docker_client::is_transport_dead;
use crate::fanout::{FanoutOutcome, fanout};

#[cfg(test)]
#[path = "container_driver_tests.rs"]
mod tests;

/// Maximum one-shot stats requests issued per host for an unfiltered call.
pub(crate) const MAX_CONTAINER_STATS_PER_HOST: usize = 200;

struct StatsHostBatch {
    values: Vec<Value>,
    errors: Vec<Value>,
    total: usize,
    requested: usize,
}

fn bounded_stats_ids(containers: &[Value]) -> (Vec<String>, usize) {
    let mut ids = Vec::with_capacity(MAX_CONTAINER_STATS_PER_HOST.min(containers.len()));
    let mut total = 0;
    for id in containers
        .iter()
        .filter_map(|container| container.get("id").and_then(Value::as_str))
    {
        total += 1;
        if ids.len() < MAX_CONTAINER_STATS_PER_HOST {
            ids.push(id.to_owned());
        }
    }
    (ids, total)
}

// Leave envelope room for errors, metadata and the JSON array.
const INVENTORY_BYTES: usize = crate::token_limit::MAX_RESPONSE_BYTES * 3 / 4;

/// Rows up to the byte budget, and how many bytes they take.
#[derive(Default)]
struct Rows {
    bytes: usize,
    kept: Vec<Value>,
    full: bool,
}

impl Rows {
    fn push(&mut self, row: Value) {
        if self.full {
            return;
        }
        let size = serde_json::to_vec(&row).map_or(INVENTORY_BYTES + 1, |v| v.len() + 1);
        if self.bytes + size > INVENTORY_BYTES {
            self.full = true;
            return;
        }
        self.bytes += size;
        self.kept.push(row);
    }
}

/// The matching containers of a host, with and without their labels. Labels take
/// most of the room, so a list that doesn't fit is sent without them before any
/// container is left out.
#[derive(Default)]
struct Inventory {
    count: usize,
    labelled: Rows,
    unlabelled: Rows,
}

impl Inventory {
    fn push(&mut self, row: Value) {
        self.count += 1;
        let mut short = row.clone();
        if let Some(fields) = short.as_object_mut() {
            fields.remove("labels");
        }
        self.labelled.push(row);
        self.unlabelled.push(short);
    }
}

fn inventory_result(outcome: FanoutOutcome<Inventory, String>, query: Option<&str>) -> Value {
    let partial = outcome.is_partial();
    let (ok, errors) = match outcome {
        FanoutOutcome::AllOk(ok) => (ok, vec![]),
        FanoutOutcome::PartialSuccess { ok, errors } => (ok, errors),
        FanoutOutcome::AllFailed(errors) => (vec![], errors),
    };
    let total = ok.iter().map(|(_, batch)| batch.count).sum::<usize>();
    let (mut labelled, mut unlabelled) = (Rows::default(), Rows::default());
    for (_, batch) in ok {
        batch
            .labelled
            .kept
            .into_iter()
            .for_each(|row| labelled.push(row));
        batch
            .unlabelled
            .kept
            .into_iter()
            .for_each(|row| unlabelled.push(row));
    }
    let labels_omitted = labelled.kept.len() < total;
    let rows = if labels_omitted {
        unlabelled.kept
    } else {
        labelled.kept
    };
    let mut result = json!({"count":total,"partial":partial});
    if labels_omitted {
        result["labels_omitted"] = json!(true);
    }
    if rows.len() < total {
        result["truncated"] = json!(true);
        result["returned"] = json!(rows.len());
    }
    result["containers"] = Value::Array(rows);
    if let Some(q) = query {
        result["query"] = json!(q);
    }
    if !errors.is_empty() {
        result["errors"] = Value::Object(
            errors
                .into_iter()
                .map(|(k, v)| (k, Value::String(v)))
                .collect(),
        );
    }
    result
}

impl FluxService {
    /// List containers with a bounded prefix and complete matching count.
    pub async fn container_list(&self, host: Option<&str>, filters: ListFilters) -> Result<Value> {
        self.inventory(host, filters, None).await
    }

    /// Filter before applying the inventory byte budget.
    pub async fn container_search(&self, host: Option<&str>, query: &str) -> Result<Value> {
        self.inventory(host, ListFilters::default(), Some(query))
            .await
    }

    async fn inventory(
        &self,
        host: Option<&str>,
        filters: ListFilters,
        query: Option<&str>,
    ) -> Result<Value> {
        let hosts = self.target_docker_hosts(host).await?;
        let clients = Arc::clone(&self.docker_clients);
        let needle = query.map(str::to_owned);
        let outcome = fanout(&hosts, move |h| {
            let clients = Arc::clone(&clients);
            let filters = filters.clone();
            let needle = needle.clone();
            async move {
                let client = clients.client_for(&h).await.map_err(|e| format!("{e:#}"))?;
                let mut batch = Inventory::default();
                container_read::visit_inventory(client.as_ref(), &h.name, &filters, |row| {
                    if needle
                        .as_deref()
                        .is_none_or(|q| container_read::search_matches(&row, q))
                    {
                        batch.push(row);
                    }
                })
                .await
                .map_err(|e| {
                    if is_transport_dead(&e) {
                        clients.invalidate(&h);
                    }
                    e.to_string()
                })?;
                Ok(batch)
            }
        })
        .await;
        Ok(inventory_result(outcome, query))
    }

    /// Collect one-shot statistics for the selected containers.
    pub async fn container_stats(
        &self,
        host: Option<&str>,
        container_id: Option<&str>,
    ) -> Result<Value> {
        if let Some(id) = container_id {
            // Single container: find-host then one-shot stats.
            return self
                .find_host_op(host, id, |client, host_name, id| {
                    Box::pin(container_read::stats_on_host(client, host_name, id))
                })
                .await;
        }
        // No id: fan out, collect per-host all-container stats.
        let hosts = self.target_docker_hosts(host).await?;
        let clients = Arc::clone(&self.docker_clients);
        let outcome = fanout(&hosts, move |h| {
            let clients = Arc::clone(&clients);
            async move {
                let client = clients.client_for(&h).await.map_err(|e| format!("{e:#}"))?;
                let containers =
                    container_read::list_on_host(client.as_ref(), &h.name, &ListFilters::default())
                        .await
                        .map_err(|e| {
                            if is_transport_dead(&e) {
                                clients.invalidate(&h);
                            }
                            e.to_string()
                        })?;
                let (ids, total) = bounded_stats_ids(&containers);
                let requested = ids.len();
                let mut stats: Vec<(usize, Result<Value, Value>)> =
                    futures::stream::iter(ids.into_iter().enumerate())
                        .map(|(index, id)| {
                            let client = Arc::clone(&client);
                            let host_name = h.name.clone();
                            async move {
                                let value = match container_read::stats_on_host(
                                    client.as_ref(),
                                    &host_name,
                                    &id,
                                )
                                .await
                                {
                                    Ok(value) => Ok(value),
                                    Err(error) => Err(json!({
                                        "host": host_name,
                                        "container_id": id,
                                        "error": error.to_string(),
                                    })),
                                };
                                (index, value)
                            }
                        })
                        .buffer_unordered(8)
                        .collect()
                        .await;
                stats.sort_unstable_by_key(|(index, _)| *index);
                let mut values = Vec::new();
                let mut errors = Vec::new();
                for (_, result) in stats {
                    match result {
                        Ok(value) => values.push(value),
                        Err(error) => errors.push(error),
                    }
                }
                Ok::<_, String>(StatsHostBatch {
                    values,
                    errors,
                    total,
                    requested,
                })
            }
        })
        .await;
        Ok(flatten_stats_outcome(outcome))
    }

    /// Inspect a single container (full or `summary`), resolving its host.
    pub async fn container_inspect(
        &self,
        host: Option<&str>,
        container_id: &str,
        summary: bool,
    ) -> Result<Value> {
        self.find_host_op(host, container_id, move |client, host_name, id| {
            Box::pin(container_read::inspect_on_host(
                client, host_name, id, summary,
            ))
        })
        .await
    }

    /// Show running processes (`top`) in a single container, resolving its host.
    pub async fn container_top(&self, host: Option<&str>, container_id: &str) -> Result<Value> {
        self.find_host_op(host, container_id, |client, host_name, id| {
            Box::pin(container_read::top_on_host(client, host_name, id))
        })
        .await
    }

    /// Fetch one-shot logs for a single container, resolving its host.
    pub async fn container_logs(
        &self,
        host: Option<&str>,
        container_id: &str,
        opts: LogOptions,
    ) -> Result<Value> {
        let bollard_opts = container_read::build_logs_options(&opts)?;
        let grep = opts.grep.clone();
        let id = container_id.to_owned();
        self.find_host_op(host, container_id, move |client, host_name, _| {
            let bollard_opts = bollard_opts.clone();
            let grep = grep.clone();
            let id = id.clone();
            let host_name = host_name.to_owned();
            Box::pin(async move {
                let lines = container_read::collect_log_lines(client, &id, bollard_opts).await?;
                let lines = container_read::grep_lines(lines, grep.as_deref());
                Ok(container_read::logs_value(&host_name, &id, lines))
            })
        })
        .await
    }

    /// Run a single-container read against the named host, or fan out to locate
    /// a unique owning host. Ambiguous matches fail closed.
    pub(super) async fn find_host_op<F>(
        &self,
        host: Option<&str>,
        container_id: &str,
        op: F,
    ) -> Result<Value>
    where
        F: for<'a> Fn(
                &'a dyn crate::docker_client::ContainerOps,
                &'a str,
                &'a str,
            ) -> std::pin::Pin<
                Box<
                    dyn std::future::Future<Output = Result<Value, bollard::errors::Error>>
                        + Send
                        + 'a,
                >,
            > + Sync,
    {
        let hosts = self.target_hosts(host)?;
        // Named host → target directly (surface its error verbatim).
        if host.is_some() {
            let h = &hosts[0];
            let client = self.docker_clients.client_for(h).await?;
            return op(client.as_ref(), &h.name, container_id)
                .await
                .map_err(|e| {
                    // Evict stale SSH-forwarded socket so next call rebuilds (T-H3).
                    if is_transport_dead(&e) {
                        self.docker_clients.invalidate(h);
                    }
                    anyhow::Error::from(e)
                });
        }
        // Unspecified read → probe hosts concurrently, then resolve in stable
        // topology order. Multiple matches are ambiguous and fail closed.
        let mut probes = futures::stream::iter(hosts.into_iter().enumerate())
            .map(|(index, h)| {
                let op = &op;
                async move {
                    let result = match self.docker_clients.client_for(&h).await {
                        Ok(client) => {
                            op(client.as_ref(), &h.name, container_id)
                                .await
                                .map_err(|error| {
                                    if is_transport_dead(&error) {
                                        self.docker_clients.invalidate(&h);
                                    }
                                    anyhow::Error::from(error)
                                })
                        }
                        Err(error) => Err(error),
                    };
                    (index, h.name, result)
                }
            })
            .buffer_unordered(8);
        let mut errors = Vec::new();
        let mut matches = Vec::new();
        while let Some((index, host_name, result)) = probes.next().await {
            match result {
                Ok(value) => matches.push((index, host_name, value)),
                Err(error) => errors.push(format!("{host_name}: {error}")),
            }
        }
        if let Some(value) = resolve_unique_host_match(container_id, matches)? {
            return Ok(value);
        }
        Err(anyhow::anyhow!(
            "container {container_id} not found on any host ({})",
            errors.join("; ")
        ))
    }
}

fn flatten_stats_outcome(outcome: FanoutOutcome<StatsHostBatch, String>) -> Value {
    let mut stats = Vec::new();
    let mut container_errors = Vec::new();
    let mut truncated_hosts = Vec::new();
    for (host_name, batch) in outcome.ok_results() {
        stats.extend(batch.values.iter().cloned());
        container_errors.extend(batch.errors.iter().cloned());
        if batch.total > batch.requested {
            truncated_hosts.push(json!({
                "host": host_name,
                "total_containers": batch.total,
                "requested": batch.requested,
                "successful": batch.values.len(),
            }));
        }
    }
    let errors: Map<String, Value> = outcome
        .err_results()
        .iter()
        .map(|(host_name, error)| (host_name.clone(), json!(error)))
        .collect();
    let mut response = json!({
        "count": stats.len(),
        "stats": stats,
        "partial": outcome.is_partial() || !container_errors.is_empty(),
    });
    if let Some(object) = response.as_object_mut() {
        if !errors.is_empty() {
            object.insert("errors".into(), Value::Object(errors));
        }
        if !truncated_hosts.is_empty() {
            object.insert("truncated".into(), Value::Bool(true));
            object.insert(
                "max_containers_per_host".into(),
                json!(MAX_CONTAINER_STATS_PER_HOST),
            );
            object.insert("truncated_hosts".into(), Value::Array(truncated_hosts));
        }
        if !container_errors.is_empty() {
            object.insert("container_errors".into(), Value::Array(container_errors));
        }
    }
    response
}

fn resolve_unique_host_match(
    container_id: &str,
    mut matches: Vec<(usize, String, Value)>,
) -> Result<Option<Value>> {
    matches.sort_unstable_by_key(|(index, _, _)| *index);
    if matches.len() > 1 {
        let hosts = matches
            .iter()
            .map(|(_, host, _)| host.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        anyhow::bail!("container {container_id} is ambiguous across hosts ({hosts}); specify host");
    }
    Ok(matches.pop().map(|(_, _, value)| value))
}
