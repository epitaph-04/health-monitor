use std::collections::HashMap;
use chrono::Utc;
use futures_util::StreamExt;
use gloo::net::eventsource::futures::EventSource;
use leptos::prelude::*;
use leptos::task::spawn_local;
use log::{error, info, warn};
use crate::types::{Alert, AlertLevel, CheckStatus, ResourceMetric, ServiceHealthCheckInfo};

/// Redirect the browser to the login page when an API returns 401.
fn redirect_to_login() {
    if let Some(window) = web_sys::window() {
        let _ = window.location().set_href("/auth/login");
    }
}

#[derive(Clone, Copy)]
pub struct SseState {
    pub services: ReadSignal<HashMap<String, RwSignal<ServiceHealthCheckInfo>>>,
    pub is_connected: ReadSignal<bool>,
    pub last_updated: ReadSignal<chrono::DateTime<Utc>>,
    pub alerts: ReadSignal<Vec<Alert>>,
    pub metrics: ReadSignal<HashMap<String, ResourceMetric>>,
}

pub fn use_sse() -> SseState {
    expect_context::<SseState>()
}

#[component]
pub fn SseProvider(children: Children) -> impl IntoView {
    let (services, set_services) = signal(HashMap::<String, RwSignal<ServiceHealthCheckInfo>>::new());
    let (is_connected, set_is_connected) = signal(false);
    let (last_updated, set_last_updated) = signal(Utc::now());
    let (alerts, set_alerts) = signal(Vec::<Alert>::new());
    let (metrics, set_metrics) = signal(HashMap::<String, ResourceMetric>::new());

    // SSE connection for health checks
    Effect::new(move |_| {
        spawn_local(async move {
            // Pre-flight check: verify auth before opening EventSource
            // (EventSource doesn't expose HTTP status codes on failure)
            match gloo::net::http::Request::get("/api/events")
                .header("Accept", "text/event-stream")
                .send()
                .await
            {
                Ok(resp) if resp.status() == 401 => {
                    warn!("SSE auth check returned 401, redirecting to login");
                    redirect_to_login();
                    return;
                }
                Err(_) => {
                    // Network error — proceed anyway, EventSource will retry
                }
                _ => {}
            }

            let mut event_source = match EventSource::new("/api/events") {
                Ok(es) => {
                    info!("Global SSE connection established.");
                    set_is_connected.set(true);
                    es
                }
                Err(e) => {
                    error!("Failed to connect to SSE endpoint: {:?}", e);
                    set_is_connected.set(false);
                    return;
                }
            };

            let mut event_stream = match event_source.subscribe("sse") {
                Ok(stream) => stream,
                Err(e) => {
                    error!("Failed to subscribe to 'sse' event: {:?}", e);
                    return;
                }
            };

            while let Some(Ok((_, msg))) = event_stream.next().await {
                if let Some(data_str) = msg.data().as_string() {
                    match serde_json::from_str::<ServiceHealthCheckInfo>(&data_str) {
                        Ok(new_message) => {
                            set_last_updated.set(Utc::now());

                            let old_status = services.with(|s| {
                                s.get(&new_message.name).map(|sig| sig.get().latest_status.status)
                            });

                            if let Some(prev) = &old_status {
                                if *prev != new_message.latest_status.status {
                                    let alert = match &new_message.latest_status.status {
                                        CheckStatus::Degraded => Some(Alert {
                                            service_name: new_message.name.clone(),
                                            level: AlertLevel::Warning,
                                            message: format!("Service degraded: {}", new_message.latest_status.status_message),
                                            timestamp: Utc::now(),
                                            details: None,
                                        }),
                                        CheckStatus::Unhealthy => Some(Alert {
                                            service_name: new_message.name.clone(),
                                            level: AlertLevel::Critical,
                                            message: format!("Service unhealthy: {}", new_message.latest_status.status_message),
                                            timestamp: Utc::now(),
                                            details: None,
                                        }),
                                        CheckStatus::Healthy if *prev == CheckStatus::Unhealthy || *prev == CheckStatus::Degraded => {
                                            Some(Alert {
                                                service_name: new_message.name.clone(),
                                                level: AlertLevel::Info,
                                                message: "Service recovered".to_string(),
                                                timestamp: Utc::now(),
                                                details: Some(format!("Response time: {}ms", new_message.latest_status.response_time)),
                                            })
                                        }
                                        _ => None,
                                    };
                                    if let Some(a) = alert {
                                        set_alerts.update(|alerts| {
                                            alerts.insert(0, a);
                                            if alerts.len() > 200 {
                                                alerts.truncate(200);
                                            }
                                        });
                                    }
                                }
                            }

                            set_services.update(|s| {
                                if let Some(service_signal) = s.get(&new_message.name) {
                                    service_signal.set(new_message);
                                } else {
                                    s.insert(new_message.name.clone(), RwSignal::new(new_message));
                                }
                            });
                        }
                        Err(e) => {
                            error!("Failed to deserialize SSE message: {}", e);
                        }
                    }
                }
            }
            info!("SSE connection closed.");
            event_source.close();
            set_is_connected.set(false);
        }); // spawn_local
    });

    // Periodic metrics polling (every 30s) with resource alert generation
    Effect::new(move |_| {
        fn fetch_metrics(
            set_metrics: WriteSignal<HashMap<String, ResourceMetric>>,
            set_alerts: WriteSignal<Vec<Alert>>,
        ) {
            spawn_local(async move {
                match gloo::net::http::Request::get("/api/metrics/current").send().await {
                    Ok(resp) if resp.status() == 401 => {
                        redirect_to_login();
                        return;
                    }
                    Ok(resp) => {
                        if let Ok(records) = resp.json::<Vec<ResourceMetric>>().await {
                            for r in &records {
                                // CPU alerts: >= 95% critical, >= 85% warning
                                if r.cpu_percent >= 95.0 {
                                    set_alerts.update(|alerts| {
                                        alerts.insert(0, Alert {
                                            service_name: r.service_name.clone(),
                                            level: AlertLevel::Critical,
                                            message: format!("CPU at {:.1}% (critical >= 95%)", r.cpu_percent),
                                            timestamp: chrono::Utc::now(),
                                            details: Some(format!("Target: {}", r.target_name)),
                                        });
                                        if alerts.len() > 200 { alerts.truncate(200); }
                                    });
                                } else if r.cpu_percent >= 85.0 {
                                    set_alerts.update(|alerts| {
                                        alerts.insert(0, Alert {
                                            service_name: r.service_name.clone(),
                                            level: AlertLevel::Warning,
                                            message: format!("CPU at {:.1}% (degraded >= 85%)", r.cpu_percent),
                                            timestamp: chrono::Utc::now(),
                                            details: Some(format!("Target: {}", r.target_name)),
                                        });
                                        if alerts.len() > 200 { alerts.truncate(200); }
                                    });
                                }

                                // Memory alerts: >= 90% critical, >= 80% warning (only if limit is known)
                                if r.memory_limit_bytes > 0 {
                                    let mem_pct = (r.memory_bytes as f64 / r.memory_limit_bytes as f64) * 100.0;
                                    if mem_pct >= 90.0 {
                                        set_alerts.update(|alerts| {
                                            alerts.insert(0, Alert {
                                                service_name: r.service_name.clone(),
                                                level: AlertLevel::Critical,
                                                message: format!("Memory at {:.0}% ({:.0}/{:.0}MB, critical >= 90%)",
                                                    mem_pct,
                                                    r.memory_bytes as f64 / 1_048_576.0,
                                                    r.memory_limit_bytes as f64 / 1_048_576.0,
                                                ),
                                                timestamp: chrono::Utc::now(),
                                                details: Some(format!("Target: {}", r.target_name)),
                                            });
                                            if alerts.len() > 200 { alerts.truncate(200); }
                                        });
                                    } else if mem_pct >= 80.0 {
                                        set_alerts.update(|alerts| {
                                            alerts.insert(0, Alert {
                                                service_name: r.service_name.clone(),
                                                level: AlertLevel::Warning,
                                                message: format!("Memory at {:.0}% ({:.0}/{:.0}MB, degraded >= 80%)",
                                                    mem_pct,
                                                    r.memory_bytes as f64 / 1_048_576.0,
                                                    r.memory_limit_bytes as f64 / 1_048_576.0,
                                                ),
                                                timestamp: chrono::Utc::now(),
                                                details: Some(format!("Target: {}", r.target_name)),
                                            });
                                            if alerts.len() > 200 { alerts.truncate(200); }
                                        });
                                    }
                                }
                            }

                            set_metrics.update(|m| {
                                for r in records {
                                    m.insert(r.service_name.clone(), r);
                                }
                            });
                        }
                    }
                    Err(_) => {}
                }
                gloo::timers::callback::Timeout::new(30_000, move || {
                    fetch_metrics(set_metrics, set_alerts);
                }).forget();
            });
        }
        fetch_metrics(set_metrics, set_alerts);
    });

    provide_context(SseState {
        services,
        is_connected,
        last_updated,
        alerts,
        metrics,
    });

    children()
}
