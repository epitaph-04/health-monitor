#[cfg(feature = "ssr")]
pub mod metrics {
    use actix::prelude::*;
    use chrono::Utc;
    use log::{info, error};
    use std::collections::HashMap;
    use std::time::Duration;
    use tokio_stream::wrappers::IntervalStream;
    use tokio_stream::StreamExt;

    use crate::types::{MetricsSettings, ResourceMetric};
    use crate::actors::storage_actor::storage::{StorageActor, StoreMetric};

    #[derive(Message)]
    #[rtype(result = "()")]
    struct Collect;

    #[derive(Message)]
    #[rtype(result = "Vec<ResourceMetric>")]
    pub struct GetCurrentMetrics;

    pub struct MetricsActor {
        config: MetricsSettings,
        latest: HashMap<String, ResourceMetric>,
        /// Maps container/pod id to service name. Key = id (or service name if no id), Value = service name
        id_to_name: HashMap<String, String>,
        service_names: Vec<String>,
        storage: Option<Addr<StorageActor>>,
    }

    fn parse_k8s_bytes(s: &str) -> u64 {
        if let Some(v) = s.strip_suffix("Ki") {
            v.parse::<u64>().unwrap_or(0) * 1024
        } else if let Some(v) = s.strip_suffix("Mi") {
            v.parse::<u64>().unwrap_or(0) * 1024 * 1024
        } else if let Some(v) = s.strip_suffix("Gi") {
            v.parse::<u64>().unwrap_or(0) * 1024 * 1024 * 1024
        } else {
            s.parse::<u64>().unwrap_or(0)
        }
    }

    impl MetricsActor {
        pub fn new(config: MetricsSettings, service_names: Vec<String>, id_map: HashMap<String, String>, storage: Option<Addr<StorageActor>>) -> Self {
            MetricsActor {
                config,
                latest: HashMap::new(),
                id_to_name: id_map,
                service_names,
                storage,
            }
        }

        async fn collect_docker(socket: &str, service_names: &[String], id_to_name: &HashMap<String, String>) -> Vec<ResourceMetric> {
            use bollard::Docker;
            use bollard::query_parameters::ListContainersOptionsBuilder;

            // Strip unix:// prefix if present — bollard needs the raw path
            let socket_path = socket
                .strip_prefix("unix://")
                .unwrap_or(socket);

            info!("Collecting Docker metrics from socket: {}", socket_path);

            let docker = match Docker::connect_with_socket(socket_path, 120, bollard::API_DEFAULT_VERSION) {
                Ok(d) => d,
                Err(e) => {
                    error!("Failed to connect to Docker/Podman at {}: {}", socket_path, e);
                    return Vec::new();
                }
            };

            let opts = ListContainersOptionsBuilder::default().build();

            let containers = match docker.list_containers(Some(opts)).await {
                Ok(c) => {
                    info!("Found {} running containers", c.len());
                    c
                },
                Err(e) => {
                    error!("Failed to list containers: {}", e);
                    return Vec::new();
                }
            };

            let ts = Utc::now().timestamp_millis();
            let mut metrics = Vec::new();

            for container in containers {
                let names = container.names.unwrap_or_default();
                let container_name = names.first()
                    .map(|n| n.trim_start_matches('/').to_string())
                    .unwrap_or_default();

                if container_name.is_empty() { continue; }

                // Map container name to service name via id prefix, then fallback to fuzzy match
                let service_name = id_to_name.iter()
                    .find(|(id, _)| container_name.starts_with(id.as_str()) || container_name == **id)
                    .map(|(_, name)| name.clone())
                    .or_else(|| service_names.iter()
                        .find(|sn| container_name.contains(sn.as_str()) || sn.contains(&container_name))
                        .cloned()
                    )
                    .unwrap_or_else(|| container_name.clone());

                let id = match &container.id {
                    Some(id) => id.clone(),
                    None => continue,
                };

                // Get stats (one-shot, not streaming)
                use bollard::query_parameters::StatsOptionsBuilder;

                let stats_opts = StatsOptionsBuilder::default().stream(false).one_shot(true).build();
                let mut stats_stream = docker.stats(&id, Some(stats_opts));

                let stats_result = {
                    futures_util::StreamExt::next(&mut stats_stream).await.and_then(|r| r.ok())
                };

                if let Some(stats) = stats_result {
                    // Parse CPU from JSON-like ContainerStatsResponse
                    let cpu_delta = stats.cpu_stats.as_ref()
                        .and_then(|c| c.cpu_usage.as_ref())
                        .and_then(|u| u.total_usage)
                        .unwrap_or(0)
                        .saturating_sub(
                            stats.precpu_stats.as_ref()
                                .and_then(|c| c.cpu_usage.as_ref())
                                .and_then(|u| u.total_usage)
                                .unwrap_or(0)
                        ) as f64;
                    let system_delta = stats.cpu_stats.as_ref()
                        .and_then(|c| c.system_cpu_usage)
                        .unwrap_or(0)
                        .saturating_sub(
                            stats.precpu_stats.as_ref()
                                .and_then(|c| c.system_cpu_usage)
                                .unwrap_or(0)
                        ) as f64;
                    let num_cpus = stats.cpu_stats.as_ref()
                        .and_then(|c| c.online_cpus)
                        .unwrap_or(1) as f64;

                    let cpu_percent = if system_delta > 0.0 {
                        (cpu_delta / system_delta) * num_cpus * 100.0
                    } else {
                        0.0
                    };

                    let mem_usage = stats.memory_stats.as_ref()
                        .and_then(|m| m.usage)
                        .unwrap_or(0);
                    let mem_limit = stats.memory_stats.as_ref()
                        .and_then(|m| m.limit)
                        .unwrap_or(0);

                    metrics.push(ResourceMetric {
                        timestamp: ts,
                        target_name: container_name,
                        service_name,
                        cpu_percent,
                        memory_bytes: mem_usage,
                        memory_limit_bytes: mem_limit,
                    });
                } else {
                    info!("No stats returned for container {}", container_name);
                    continue;
                }
            }

            metrics
        }

        async fn collect_kubernetes(namespace: &str, service_names: &[String], id_to_name: &HashMap<String, String>) -> Vec<ResourceMetric> {
            use kube::Client;

            let client = match Client::try_default().await {
                Ok(c) => c,
                Err(e) => {
                    error!("Failed to create K8s client: {}", e);
                    return Vec::new();
                }
            };

            // Query metrics API for usage
            let metrics_url = format!("/apis/metrics.k8s.io/v1beta1/namespaces/{}/pods", namespace);
            let metrics_req = http::Request::builder()
                .uri(&metrics_url)
                .body(vec![])
                .unwrap();
            let metrics_response: serde_json::Value = match client.request::<serde_json::Value>(metrics_req).await {
                Ok(r) => r,
                Err(e) => {
                    error!("Failed to query K8s metrics API: {}", e);
                    return Vec::new();
                }
            };

            // Query pod specs for memory limits
            let pods_url = format!("/api/v1/namespaces/{}/pods", namespace);
            let pods_req = http::Request::builder()
                .uri(&pods_url)
                .body(vec![])
                .unwrap();
            let pod_limits: HashMap<String, u64> = match client.request::<serde_json::Value>(pods_req).await {
                Ok(pods_response) => {
                    let mut limits = HashMap::new();
                    if let Some(items) = pods_response.get("items").and_then(|i| i.as_array()) {
                        for pod in items {
                            let name = pod.get("metadata")
                                .and_then(|m| m.get("name"))
                                .and_then(|n| n.as_str())
                                .unwrap_or_default()
                                .to_string();
                            let mut total_limit: u64 = 0;
                            if let Some(containers) = pod.get("spec")
                                .and_then(|s| s.get("containers"))
                                .and_then(|c| c.as_array())
                            {
                                for c in containers {
                                    if let Some(mem_limit) = c.get("resources")
                                        .and_then(|r| r.get("limits"))
                                        .and_then(|l| l.get("memory"))
                                        .and_then(|m| m.as_str())
                                    {
                                        total_limit += parse_k8s_bytes(mem_limit);
                                    }
                                }
                            }
                            if total_limit > 0 {
                                limits.insert(name, total_limit);
                            }
                        }
                    }
                    limits
                }
                Err(e) => {
                    error!("Failed to query K8s pods API (memory limits unavailable): {}", e);
                    HashMap::new()
                }
            };

            let ts = Utc::now().timestamp_millis();
            let mut metrics = Vec::new();

            if let Some(items) = metrics_response.get("items").and_then(|i| i.as_array()) {
                for item in items {
                    let pod_name = item.get("metadata")
                        .and_then(|m| m.get("name"))
                        .and_then(|n| n.as_str())
                        .unwrap_or_default()
                        .to_string();

                    if pod_name.is_empty() { continue; }

                    // Match pod name to service via id prefix (pod names include hash suffixes)
                    let service_name = id_to_name.iter()
                        .find(|(id, _)| pod_name.starts_with(id.as_str()))
                        .map(|(_, name)| name.clone())
                        .or_else(|| service_names.iter()
                            .find(|sn| pod_name.contains(sn.as_str()))
                            .cloned()
                        )
                        .unwrap_or_else(|| pod_name.clone());

                    let containers = item.get("containers").and_then(|c| c.as_array());
                    if let Some(containers) = containers {
                        let mut total_cpu_nano: u64 = 0;
                        let mut total_mem_bytes: u64 = 0;

                        for c in containers {
                            let usage = match c.get("usage") {
                                Some(u) => u,
                                None => continue,
                            };

                            // CPU: "123456789n" (nanocores)
                            if let Some(cpu_str) = usage.get("cpu").and_then(|c| c.as_str()) {
                                if let Some(nano_str) = cpu_str.strip_suffix('n') {
                                    total_cpu_nano += nano_str.parse::<u64>().unwrap_or(0);
                                } else if let Some(milli_str) = cpu_str.strip_suffix('m') {
                                    total_cpu_nano += milli_str.parse::<u64>().unwrap_or(0) * 1_000_000;
                                }
                            }

                            // Memory: "12345Ki" (kibibytes)
                            if let Some(mem_str) = usage.get("memory").and_then(|m| m.as_str()) {
                                total_mem_bytes += parse_k8s_bytes(mem_str);
                            }
                        }

                        // Convert nanocores to percent (1 core = 1_000_000_000n = 100%)
                        let cpu_percent = total_cpu_nano as f64 / 10_000_000.0;
                        let memory_limit_bytes = pod_limits.get(&pod_name).copied().unwrap_or(0);

                        metrics.push(ResourceMetric {
                            timestamp: ts,
                            target_name: pod_name,
                            service_name,
                            cpu_percent,
                            memory_bytes: total_mem_bytes,
                            memory_limit_bytes,
                        });
                    }
                }
            }

            metrics
        }
    }

    impl Actor for MetricsActor {
        type Context = Context<Self>;

        fn started(&mut self, ctx: &mut Self::Context) {
            info!(
                "Metrics actor started: mode={}, interval={}s, tracking {} services",
                self.config.mode, self.config.collection_interval_seconds, self.service_names.len()
            );

            let stream = IntervalStream::new(
                tokio::time::interval(Duration::from_secs(self.config.collection_interval_seconds))
            ).map(|_| Collect);
            ctx.add_stream(stream);
        }
    }

    impl StreamHandler<Collect> for MetricsActor {
        fn handle(&mut self, _msg: Collect, ctx: &mut Context<Self>) {
            let mode = self.config.mode.clone();
            let docker_socket = self.config.docker.socket.clone();
            let k8s_namespace = self.config.kubernetes.namespace.clone();
            let service_names = self.service_names.clone();
            let id_map = self.id_to_name.clone();
            let self_addr = ctx.address();

            let fut = async move {
                let metrics = match mode.as_str() {
                    "docker" => MetricsActor::collect_docker(&docker_socket, &service_names, &id_map).await,
                    "kubernetes" => MetricsActor::collect_kubernetes(&k8s_namespace, &service_names, &id_map).await,
                    _ => {
                        error!("Unknown metrics mode. Use 'docker' or 'kubernetes'.");
                        Vec::new()
                    }
                };
                // Send back to self to update latest
                self_addr.do_send(UpdateMetrics(metrics));
            };
            ctx.spawn(fut.into_actor(self));
        }
    }

    #[derive(Message)]
    #[rtype(result = "()")]
    struct UpdateMetrics(Vec<ResourceMetric>);

    impl Handler<UpdateMetrics> for MetricsActor {
        type Result = ();

        fn handle(&mut self, msg: UpdateMetrics, _ctx: &mut Context<Self>) {
            for metric in msg.0 {
                if let Some(ref storage) = self.storage {
                    storage.do_send(StoreMetric(metric.clone()));
                }
                self.latest.insert(metric.service_name.clone(), metric);
            }
        }
    }

    impl Handler<GetCurrentMetrics> for MetricsActor {
        type Result = Vec<ResourceMetric>;

        fn handle(&mut self, _msg: GetCurrentMetrics, _ctx: &mut Context<Self>) -> Self::Result {
            self.latest.values().cloned().collect()
        }
    }
}
