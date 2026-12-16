#[cfg(feature = "ssr")]
pub mod health_check_actors {
    use std::collections::VecDeque;
    use crate::actors::broadcaster::broadcast_actor::{
        BroadcastActor, HealthCheckInfo,
    };
    use crate::types::{CheckStatus, DependencyEntry, ServiceType};
    use actix::prelude::*;
    use anyhow::Result;
    use chrono::Utc;
    use log::{info, error};
    use reqwest::StatusCode;
    use std::time::{Duration, Instant};
    use tokio_stream::wrappers::IntervalStream;
    use tokio_stream::StreamExt;
    use crate::types::service_event::HealthCheckStatus;

    #[derive(Message)]
    #[rtype(result = "()")]
    struct Check;

    #[derive(Message)]
    #[rtype(result = "Result<HealthCheckInfo, anyhow::Error>")]
    pub struct CheckResult;

    #[derive(Message)]
    #[rtype(result = "()")]
    struct HealthCheckResult {
        status: HealthCheckStatus,
        dependencies: Vec<DependencyEntry>,
    }

    pub struct HttpHealthCheckActor {
        name: String,
        url: String,
        service_type: ServiceType,
        interval_seconds: u64,
        timeout: u64,
        capacity: u64,
        failure_threshold: u32,
        consecutive_failures: u32,
        historical_status: VecDeque<HealthCheckStatus>,
        broadcast_actor: Addr<BroadcastActor>,
        group: Option<String>,
        depends_on: Vec<String>,
        headers: Vec<(String, String)>,
        parse_health_json: bool,
        latest_dependencies: Vec<DependencyEntry>,
        http_client: reqwest::Client,
    }

    impl HttpHealthCheckActor {
        pub fn new(
            name: String,
            url: String,
            service_type: ServiceType,
            interval_seconds: u64,
            timeout: u64,
            capacity: u64,
            failure_threshold: u32,
            broadcast_actor: Addr<BroadcastActor>,
            group: Option<String>,
            depends_on: Vec<String>,
            headers: Vec<String>,
            parse_health_json: bool,
        ) -> Self {
            let parsed_headers: Vec<(String, String)> = headers
                .iter()
                .filter_map(|h| {
                    let parts: Vec<&str> = h.splitn(2, ':').collect();
                    if parts.len() == 2 {
                        Some((parts[0].trim().to_string(), parts[1].trim().to_string()))
                    } else {
                        None
                    }
                })
                .collect();

            HttpHealthCheckActor {
                name,
                url,
                service_type,
                interval_seconds,
                timeout,
                capacity,
                failure_threshold,
                consecutive_failures: 0,
                historical_status: VecDeque::new(),
                broadcast_actor,
                group,
                depends_on,
                headers: parsed_headers,
                parse_health_json,
                latest_dependencies: Vec::new(),
                http_client: reqwest::ClientBuilder::new()
                    .timeout(Duration::from_secs(timeout))
                    .pool_max_idle_per_host(5)
                    .build()
                    .expect("Failed to build HTTP client"),
            }
        }
    }

    impl Actor for HttpHealthCheckActor {
        type Context = Context<Self>;

        fn started(&mut self, ctx: &mut Self::Context) {
            info!(
                "Health check actor started: name={}, type={}, url={}, interval={}s, threshold={}, parse_json={}",
                self.name, self.service_type, self.url, self.interval_seconds, self.failure_threshold, self.parse_health_json
            );
            let stream = IntervalStream::new(tokio::time::interval(Duration::from_secs(
                self.interval_seconds,
            )))
            .map(|_| Check);
            ctx.add_stream(stream);
        }

        fn stopped(&mut self, _ctx: &mut Self::Context) {
            info!(
                "Health check actor stopped: name={}, type={}",
                self.name, self.service_type
            );
        }
    }

    impl StreamHandler<Check> for HttpHealthCheckActor {
        fn handle(&mut self, _msg: Check, ctx: &mut Context<Self>) {
            let url = self.url.clone();
            let name = self.name.clone();
            let timeout = self.timeout;
            let self_addr = ctx.address();
            let headers = self.headers.clone();
            let service_type = self.service_type.clone();
            let parse_health_json = self.parse_health_json;

            let client = self.http_client.clone();

            let fut = async move {
                let (health_status, dependencies) = match &service_type {
                    ServiceType::Http => {
                        if parse_health_json {
                            perform_aspnet_health_check(&client, &url, &name, &headers).await
                        } else {
                            let status = perform_http_check(&client, &url, &name, &headers).await;
                            (status, Vec::new())
                        }
                    }
                    ServiceType::Tcp | ServiceType::Db => {
                        let status = perform_tcp_check(&url, &name, timeout).await;
                        (status, Vec::new())
                    }
                };
                self_addr.do_send(HealthCheckResult { status: health_status, dependencies });
            };
            ctx.spawn(fut.into_actor(self));
        }
    }

    /// Parse ASP.NET Core health check JSON response:
    /// {
    ///   "status": "Healthy|Degraded|Unhealthy",
    ///   "totalDuration": "00:00:00.123",
    ///   "entries": {
    ///     "mongodb": { "status": "Healthy", "duration": "00:00:00.005", "description": null },
    ///     "rabbitmq": { "status": "Degraded", "duration": "00:00:00.010" }
    ///   }
    /// }
    async fn perform_aspnet_health_check(
        client: &reqwest::Client,
        url: &str,
        name: &str,
        headers: &[(String, String)],
    ) -> (HealthCheckStatus, Vec<DependencyEntry>) {
        let start = Instant::now();
        let mut builder = client.get(url);

        for (key, value) in headers {
            builder = builder.header(key.as_str(), value.as_str());
        }

        match builder.send().await {
            Ok(response) => {
                let elapsed = start.elapsed().as_millis();
                let status_code = response.status();

                match response.text().await {
                    Ok(body) => {
                        match serde_json::from_str::<serde_json::Value>(&body) {
                            Ok(json) => {
                                let overall_status = json.get("status")
                                    .and_then(|s| s.as_str())
                                    .map(parse_aspnet_status)
                                    .unwrap_or(CheckStatus::from(status_code));

                                let status_message = json.get("status")
                                    .and_then(|s| s.as_str())
                                    .unwrap_or("Unknown")
                                    .to_string();

                                let dependencies = parse_entries(&json);

                                info!(
                                    "Health JSON check: name={}, status={}, deps={}, response_time={}ms",
                                    name, status_message, dependencies.len(), elapsed
                                );

                                (HealthCheckStatus {
                                    status: overall_status,
                                    status_message,
                                    response_time: elapsed,
                                    timestamp: Utc::now(),
                                }, dependencies)
                            }
                            Err(_) => {
                                info!("HTTP check OK (non-JSON): name={}, response_time={}ms", name, elapsed);
                                (HealthCheckStatus {
                                    status: CheckStatus::from(status_code),
                                    status_message: status_code.canonical_reason().unwrap_or("OK").to_string(),
                                    response_time: elapsed,
                                    timestamp: Utc::now(),
                                }, Vec::new())
                            }
                        }
                    }
                    Err(e) => {
                        (HealthCheckStatus {
                            status: CheckStatus::from(status_code),
                            status_message: format!("Failed to read body: {}", e),
                            response_time: elapsed,
                            timestamp: Utc::now(),
                        }, Vec::new())
                    }
                }
            }
            Err(e) => {
                let elapsed = start.elapsed().as_millis();
                error!("Health JSON check FAILED: name={}, error={}", name, e);
                (HealthCheckStatus {
                    status: CheckStatus::Unhealthy,
                    status_message: e.to_string(),
                    response_time: elapsed,
                    timestamp: Utc::now(),
                }, Vec::new())
            }
        }
    }

    fn parse_aspnet_status(s: &str) -> CheckStatus {
        match s {
            "Healthy" => CheckStatus::Healthy,
            "Degraded" => CheckStatus::Degraded,
            "Unhealthy" => CheckStatus::Unhealthy,
            _ => CheckStatus::Unknown,
        }
    }

    fn parse_entries(json: &serde_json::Value) -> Vec<DependencyEntry> {
        let Some(entries) = json.get("entries").and_then(|e| e.as_object()) else {
            return Vec::new();
        };

        entries.iter().map(|(name, entry)| {
            let status = entry.get("status")
                .and_then(|s| s.as_str())
                .map(parse_aspnet_status)
                .unwrap_or(CheckStatus::Unknown);

            let duration = entry.get("duration")
                .and_then(|d| d.as_str())
                .unwrap_or("0")
                .to_string();

            let description = entry.get("description")
                .and_then(|d| d.as_str())
                .map(|s| s.to_string());

            let error = entry.get("error")
                .and_then(|e| e.as_str())
                .map(|s| s.to_string());

            DependencyEntry {
                name: name.clone(),
                status,
                duration,
                description,
                error,
            }
        }).collect()
    }

    async fn perform_http_check(
        client: &reqwest::Client,
        url: &str,
        name: &str,
        headers: &[(String, String)],
    ) -> HealthCheckStatus {
        let start = Instant::now();
        let mut builder = client.get(url);

        for (key, value) in headers {
            builder = builder.header(key.as_str(), value.as_str());
        }

        match builder.send().await {
            Ok(response) => {
                let elapsed = start.elapsed().as_millis();
                info!("HTTP check OK: name={}, response_time={}ms, status={}", name, elapsed, response.status());
                let status_code = response.status();
                let status_message = status_code.canonical_reason().unwrap_or("OK").to_string();
                HealthCheckStatus {
                    status: CheckStatus::from(status_code),
                    status_message,
                    response_time: elapsed,
                    timestamp: Utc::now(),
                }
            }
            Err(e) => {
                let elapsed = start.elapsed().as_millis();
                error!("HTTP check FAILED: name={}, error={}", name, e);
                HealthCheckStatus {
                    status: CheckStatus::Unhealthy,
                    status_message: e.to_string(),
                    response_time: elapsed,
                    timestamp: Utc::now(),
                }
            }
        }
    }

    async fn perform_tcp_check(url: &str, name: &str, timeout: u64) -> HealthCheckStatus {
        let start = Instant::now();

        let addr = if url.starts_with("tcp://") {
            url.trim_start_matches("tcp://").to_string()
        } else {
            url.to_string()
        };

        match tokio::time::timeout(
            Duration::from_secs(timeout),
            tokio::net::TcpStream::connect(&addr),
        )
        .await
        {
            Ok(Ok(_stream)) => {
                let elapsed = start.elapsed().as_millis();
                info!("TCP check OK: name={}, addr={}, response_time={}ms", name, addr, elapsed);
                HealthCheckStatus {
                    status: CheckStatus::Healthy,
                    status_message: "TCP connection successful".to_string(),
                    response_time: elapsed,
                    timestamp: Utc::now(),
                }
            }
            Ok(Err(e)) => {
                let elapsed = start.elapsed().as_millis();
                error!("TCP check FAILED: name={}, addr={}, error={}", name, addr, e);
                HealthCheckStatus {
                    status: CheckStatus::Unhealthy,
                    status_message: format!("Connection refused: {}", e),
                    response_time: elapsed,
                    timestamp: Utc::now(),
                }
            }
            Err(_) => {
                let elapsed = start.elapsed().as_millis();
                error!("TCP check TIMEOUT: name={}, addr={}", name, addr);
                HealthCheckStatus {
                    status: CheckStatus::Unhealthy,
                    status_message: format!("Connection timed out after {}s", timeout),
                    response_time: elapsed,
                    timestamp: Utc::now(),
                }
            }
        }
    }

    impl Handler<HealthCheckResult> for HttpHealthCheckActor {
        type Result = ();

        fn handle(&mut self, msg: HealthCheckResult, _ctx: &mut Context<Self>) {
            let effective_status = match msg.status.status {
                CheckStatus::Unhealthy => {
                    self.consecutive_failures += 1;
                    if self.consecutive_failures >= self.failure_threshold {
                        CheckStatus::Unhealthy
                    } else {
                        info!(
                            "Service '{}' failing ({}/{}), marking as Degraded",
                            self.name, self.consecutive_failures, self.failure_threshold
                        );
                        CheckStatus::Degraded
                    }
                }
                CheckStatus::Healthy => {
                    if self.consecutive_failures > 0 {
                        info!("Service '{}' recovered after {} consecutive failures", self.name, self.consecutive_failures);
                    }
                    self.consecutive_failures = 0;
                    CheckStatus::Healthy
                }
                other => other,
            };

            let final_status = HealthCheckStatus {
                status: effective_status,
                ..msg.status
            };

            if self.historical_status.len() >= self.capacity as usize {
                self.historical_status.pop_back();
            }
            self.historical_status.push_front(final_status.clone());

            self.latest_dependencies = msg.dependencies;

            let service_message = HealthCheckInfo {
                name: self.name.clone(),
                url: self.url.clone(),
                service_type: self.service_type.clone(),
                interval_seconds: self.interval_seconds,
                latest_status: final_status,
                historic_status: self.historical_status.clone().into(),
                group: self.group.clone(),
                depends_on: self.depends_on.clone(),
                dependencies: self.latest_dependencies.clone(),
            };
            self.broadcast_actor.do_send(service_message);
        }
    }

    impl Handler<CheckResult> for HttpHealthCheckActor {
        type Result = Result<HealthCheckInfo>;

        fn handle(&mut self, _msg: CheckResult, _ctx: &mut Context<Self>) -> Self::Result {
            Ok(HealthCheckInfo {
                name: self.name.clone(),
                url: self.url.clone(),
                interval_seconds: self.interval_seconds,
                service_type: self.service_type.clone(),
                latest_status: self.historical_status.front().map_or(HealthCheckStatus::default(), |s| s.clone()),
                historic_status: self.historical_status.clone().into(),
                group: self.group.clone(),
                depends_on: self.depends_on.clone(),
                dependencies: self.latest_dependencies.clone(),
            })
        }
    }

    impl From<StatusCode> for CheckStatus {
        fn from(item: StatusCode) -> Self {
            match item {
                item if item.is_success() => CheckStatus::Healthy,
                item if item.is_redirection() => CheckStatus::Healthy,
                _ => CheckStatus::Unhealthy,
            }
        }
    }
}
