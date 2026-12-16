use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_router::hooks::use_params_map;
use crate::components::{LineChart, DoughnutChart};
use crate::sse_provider::use_sse;
use crate::types::CheckStatus;

#[derive(Clone, Debug, serde::Deserialize)]
struct HistoryRecord {
    timestamp: i64,
    service_type: String,
    status: String,
    status_message: String,
    response_time_ms: i64,
}

#[derive(Clone, Debug, serde::Deserialize)]
struct MetricsRecord {
    timestamp: i64,
    cpu_percent: f64,
    memory_bytes: u64,
}

#[component]
pub fn ServiceDetail() -> impl IntoView {
    let params = use_params_map();
    let sse = use_sse();

    let service_name = move || {
        params.with(|p| p.get("name").unwrap_or_default().to_string())
    };

    let (history, set_history) = signal(Vec::<HistoryRecord>::new());
    let (metrics_history, set_metrics_history) = signal(Vec::<MetricsRecord>::new());
    let (loading, set_loading) = signal(true);
    let (time_range, set_time_range) = signal("24h".to_string());

    // Fetch history when name or time range changes
    Effect::new(move |_| {
        let name = service_name();
        let range = time_range.get();
        if name.is_empty() { return; }

        set_loading.set(true);

        let now_ms = chrono::Utc::now().timestamp_millis();
        let from_ms = match range.as_str() {
            "1h" => now_ms - 3_600_000,
            "6h" => now_ms - 21_600_000,
            "24h" => now_ms - 86_400_000,
            "7d" => now_ms - 604_800_000,
            _ => now_ms - 86_400_000,
        };

        spawn_local(async move {
            let url = format!("/api/history?service={}&from={}&to={}", name, from_ms, now_ms);
            match gloo::net::http::Request::get(&url).send().await {
                Ok(resp) => {
                    match resp.text().await {
                        Ok(text) => {
                            log::info!("History API response length: {} bytes", text.len());
                            match serde_json::from_str::<Vec<HistoryRecord>>(&text) {
                                Ok(records) => {
                                    log::info!("Parsed {} history records", records.len());
                                    set_history.set(records);
                                }
                                Err(e) => {
                                    log::error!("History deserialization error: {:?}", e);
                                    log::error!("Response preview: {}", &text[..text.len().min(200)]);
                                }
                            }
                        }
                        Err(e) => log::error!("Failed to read response body: {:?}", e),
                    }
                }
                Err(e) => {
                    log::error!("Failed to fetch history: {:?}", e);
                }
            }
            // Also fetch metrics history
            let metrics_url = format!("/api/metrics/history?service={}&from={}&to={}", name, from_ms, now_ms);
            match gloo::net::http::Request::get(&metrics_url).send().await {
                Ok(resp) => {
                    if let Ok(records) = resp.json::<Vec<MetricsRecord>>().await {
                        log::info!("Fetched {} metrics history records", records.len());
                        set_metrics_history.set(records);
                    }
                }
                Err(_) => {} // metrics history not available
            }

            set_loading.set(false);
        });
    });

    // Live service info from SSE
    let live_info = move || {
        let name = service_name();
        sse.services.with(|s| {
            s.get(&name).map(|sig| sig.get())
        })
    };

    // Derived chart data
    let response_time_trend = move || {
        history.get().iter().map(|r| (r.timestamp as f64, r.response_time_ms as f64)).collect::<Vec<_>>()
    };

    let status_distribution = move || {
        let h = history.get();
        let total = h.len() as f64;
        if total == 0.0 { return vec![("No Data".to_string(), 1.0)]; }
        let healthy = h.iter().filter(|r| r.status == "Healthy").count() as f64;
        let degraded = h.iter().filter(|r| r.status == "Degraded").count() as f64;
        let unhealthy = h.iter().filter(|r| r.status == "Unhealthy").count() as f64;
        let mut result = vec![];
        if healthy > 0.0 { result.push(("Healthy".to_string(), healthy)); }
        if degraded > 0.0 { result.push(("Degraded".to_string(), degraded)); }
        if unhealthy > 0.0 { result.push(("Unhealthy".to_string(), unhealthy)); }
        if result.is_empty() { result.push(("Unknown".to_string(), total)); }
        result
    };

    let uptime_pct = move || {
        let h = history.get();
        if h.is_empty() { return "N/A".to_string(); }
        let healthy = h.iter().filter(|r| r.status == "Healthy").count();
        format!("{:.1}%", (healthy as f64 / h.len() as f64) * 100.0)
    };

    let avg_rt = move || {
        let h = history.get();
        if h.is_empty() { return 0i64; }
        h.iter().map(|r| r.response_time_ms).sum::<i64>() / h.len() as i64
    };

    let max_rt = move || {
        history.get().iter().map(|r| r.response_time_ms).max().unwrap_or(0)
    };

    let min_rt = move || {
        history.get().iter().map(|r| r.response_time_ms).min().unwrap_or(0)
    };

    // CPU/memory trend data from metrics history
    let cpu_trend = move || {
        metrics_history.get().iter().map(|r| (r.timestamp as f64, r.cpu_percent)).collect::<Vec<_>>()
    };

    let memory_trend = move || {
        metrics_history.get().iter().map(|r| (r.timestamp as f64, r.memory_bytes as f64 / 1_048_576.0)).collect::<Vec<_>>()
    };

    let avg_cpu = move || {
        let h = metrics_history.get();
        if h.is_empty() { return 0.0; }
        h.iter().map(|r| r.cpu_percent).sum::<f64>() / h.len() as f64
    };

    let avg_mem = move || {
        let h = metrics_history.get();
        if h.is_empty() { return 0u64; }
        (h.iter().map(|r| r.memory_bytes).sum::<u64>()) / h.len() as u64
    };

    let live_cpu = move || {
        let name = service_name();
        sse.metrics.with(|m| m.get(&name).map(|r| r.cpu_percent).unwrap_or(0.0))
    };

    let live_mem = move || {
        let name = service_name();
        sse.metrics.with(|m| m.get(&name).map(|r| (r.memory_bytes, r.memory_limit_bytes)).unwrap_or((0, 0)))
    };

    let range_pill = move |key: &str| {
        if time_range.get() == key {
            "px-2.5 py-1 rounded-full text-[10px] font-medium bg-accent-muted text-accent ring-1 ring-accent"
        } else {
            "px-2.5 py-1 rounded-full text-[10px] font-medium text-slate-500 hover:text-slate-400 cursor-pointer"
        }
    };

    view! {
        <div>
            // Header with back link + service info
            <div class="flex items-center gap-3 mb-4">
                <a href="/services" class="text-slate-500 hover:text-slate-300 transition-colors">
                    <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                        <path d="M19 12H5M12 19l-7-7 7-7"/>
                    </svg>
                </a>
                <div class="flex items-center gap-3 flex-1">
                    {move || {
                        let name = service_name();
                        let info = live_info();
                        let (dot, status_text) = match info.as_ref().map(|i| &i.latest_status.status) {
                            Some(CheckStatus::Healthy) => ("bg-emerald-400", "Healthy"),
                            Some(CheckStatus::Degraded) => ("bg-amber-400", "Degraded"),
                            Some(CheckStatus::Unhealthy) => ("bg-red-500", "Unhealthy"),
                            _ => ("bg-slate-500", "Unknown"),
                        };
                        let svc_type = info.as_ref().map(|i| i.service_type.to_string()).unwrap_or_default();
                        let group = info.as_ref().and_then(|i| i.group.clone()).unwrap_or_default();
                        let rt = info.as_ref().map(|i| i.latest_status.response_time as u64).unwrap_or(0);
                        view! {
                            <div class=format!("w-2.5 h-2.5 rounded-full {}", dot)></div>
                            <span class="text-lg font-semibold text-slate-100">{name}</span>
                            <span class="text-[10px] px-1.5 py-0.5 rounded bg-slate-800/80 text-slate-500 uppercase">{svc_type}</span>
                            <span class="text-[10px] px-1.5 py-0.5 rounded bg-slate-800/80 text-slate-500">{group}</span>
                            <span class="text-xs text-slate-400 ml-auto font-mono-num">{format!("{}ms", rt)}</span>
                            <span class="text-[10px] text-slate-600 uppercase">{status_text}</span>
                        }.into_any()
                    }}
                </div>
            </div>

            // Time range selector + stats
            <div class="flex items-center justify-between mb-4">
                <div class="flex items-center gap-1">
                    <button on:click=move |_| set_time_range.set("1h".to_string()) class=move || range_pill("1h")>"1h"</button>
                    <button on:click=move |_| set_time_range.set("6h".to_string()) class=move || range_pill("6h")>"6h"</button>
                    <button on:click=move |_| set_time_range.set("24h".to_string()) class=move || range_pill("24h")>"24h"</button>
                    <button on:click=move |_| set_time_range.set("7d".to_string()) class=move || range_pill("7d")>"7d"</button>
                </div>
                <div class="flex items-center gap-4 text-[10px] text-slate-500">
                    <span>{move || format!("{} checks", history.get().len())}</span>
                    {move || if loading.get() {
                        view! { <span class="text-accent">"Loading..."</span> }.into_any()
                    } else {
                        view! { <span></span> }.into_any()
                    }}
                </div>
            </div>

            // Quick stats
            <div class="grid grid-cols-3 sm:grid-cols-6 gap-2 mb-4">
                <div class="flex items-center gap-3 rounded-lg px-3 py-2.5" style="background: var(--surface-2)">
                    <div class="w-1.5 h-1.5 rounded-full bg-emerald-400 flex-shrink-0"></div>
                    <div>
                        <div class="text-[9px] text-slate-600 uppercase tracking-wider">Uptime</div>
                        <div class="text-sm font-bold text-emerald-400 font-mono-num">{uptime_pct}</div>
                    </div>
                </div>
                <div class="flex items-center gap-3 rounded-lg px-3 py-2.5" style="background: var(--surface-2)">
                    <div class="w-1.5 h-1.5 rounded-full bg-cyan-400 flex-shrink-0"></div>
                    <div>
                        <div class="text-[9px] text-slate-600 uppercase tracking-wider">Avg Latency</div>
                        <div class="text-sm font-bold text-slate-200 font-mono-num">{move || format!("{}ms", avg_rt())}</div>
                    </div>
                </div>
                <div class="flex items-center gap-3 rounded-lg px-3 py-2.5" style="background: var(--surface-2)">
                    <div class="w-1.5 h-1.5 rounded-full bg-green-400 flex-shrink-0"></div>
                    <div>
                        <div class="text-[9px] text-slate-600 uppercase tracking-wider">Min / Max</div>
                        <div class="text-sm font-bold text-slate-200 font-mono-num">{move || format!("{}/{}", min_rt(), max_rt())}</div>
                    </div>
                </div>
                <div class="flex items-center gap-3 rounded-lg px-3 py-2.5" style="background: var(--surface-2)">
                    <div class="w-1.5 h-1.5 rounded-full bg-violet-400 flex-shrink-0"></div>
                    <div>
                        <div class="text-[9px] text-slate-600 uppercase tracking-wider">CPU</div>
                        <div class="text-sm font-bold text-slate-200 font-mono-num">{move || format!("{:.1}%", live_cpu())}</div>
                    </div>
                </div>
                <div class="flex items-center gap-3 rounded-lg px-3 py-2.5" style="background: var(--surface-2)">
                    <div class="w-1.5 h-1.5 rounded-full bg-rose-400 flex-shrink-0"></div>
                    <div>
                        <div class="text-[9px] text-slate-600 uppercase tracking-wider">Memory</div>
                        <div class="text-sm font-bold text-slate-200 font-mono-num">{move || {
                            let (used, limit) = live_mem();
                            let mb = used as f64 / 1_048_576.0;
                            if limit > 0 {
                                let limit_mb = limit as f64 / 1_048_576.0;
                                let pct = (used as f64 / limit as f64) * 100.0;
                                format!("{:.0}/{:.0}M ({:.0}%)", mb, limit_mb, pct)
                            } else if used > 0 {
                                format!("{:.0}M", mb)
                            } else {
                                "-".to_string()
                            }
                        }}</div>
                    </div>
                </div>
                <div class="flex items-center gap-3 rounded-lg px-3 py-2.5" style="background: var(--surface-2)">
                    <div class="w-1.5 h-1.5 rounded-full bg-amber-400 flex-shrink-0"></div>
                    <div>
                        <div class="text-[9px] text-slate-600 uppercase tracking-wider">Checks</div>
                        <div class="text-sm font-bold text-slate-200 font-mono-num">{move || history.get().len()}</div>
                    </div>
                </div>
            </div>

            // Charts
            <div class="grid grid-cols-1 lg:grid-cols-3 gap-3 mb-4">
                <div class="lg:col-span-2 rounded-lg p-4" style="background: var(--surface-1); border: 1px solid var(--border-subtle)">
                    <h2 class="text-xs font-medium text-slate-400 uppercase tracking-wider mb-3">Response Time</h2>
                    <div class="h-56">
                        {move || {
                            let data = response_time_trend();
                            if data.is_empty() {
                                view! { <div class="w-full h-full flex items-center justify-center"><p class="text-[11px] text-slate-600">{if loading.get() { "Loading..." } else { "No historical data yet" }}</p></div> }.into_any()
                            } else {
                                view! { <LineChart data=data /> }.into_any()
                            }
                        }}
                    </div>
                </div>
                <div class="rounded-lg p-4" style="background: var(--surface-1); border: 1px solid var(--border-subtle)">
                    <h2 class="text-xs font-medium text-slate-400 uppercase tracking-wider mb-3">Status Distribution</h2>
                    <div class="h-56">
                        {move || {
                            let data = status_distribution();
                            view! { <DoughnutChart data=data /> }
                        }}
                    </div>
                </div>
            </div>

            // CPU & Memory trend charts
            <div class="grid grid-cols-1 lg:grid-cols-2 gap-3 mb-4">
                <div class="rounded-lg p-4" style="background: var(--surface-1); border: 1px solid var(--border-subtle)">
                    <div class="flex items-center justify-between mb-3">
                        <h2 class="text-xs font-medium text-slate-400 uppercase tracking-wider">CPU Usage</h2>
                        <span class="text-[10px] font-mono-num text-slate-500">{move || format!("avg {:.1}%", avg_cpu())}</span>
                    </div>
                    <div class="h-44">
                        {move || {
                            let data = cpu_trend();
                            if data.is_empty() {
                                view! { <div class="w-full h-full flex items-center justify-center"><p class="text-[11px] text-slate-600">"No metrics data yet"</p></div> }.into_any()
                            } else {
                                view! { <LineChart data=data label="CPU %" /> }.into_any()
                            }
                        }}
                    </div>
                </div>
                <div class="rounded-lg p-4" style="background: var(--surface-1); border: 1px solid var(--border-subtle)">
                    <div class="flex items-center justify-between mb-3">
                        <h2 class="text-xs font-medium text-slate-400 uppercase tracking-wider">Memory Usage</h2>
                        <span class="text-[10px] font-mono-num text-slate-500">{move || format!("avg {:.0}M", avg_mem() as f64 / 1_048_576.0)}</span>
                    </div>
                    <div class="h-44">
                        {move || {
                            let data = memory_trend();
                            if data.is_empty() {
                                view! { <div class="w-full h-full flex items-center justify-center"><p class="text-[11px] text-slate-600">"No metrics data yet"</p></div> }.into_any()
                            } else {
                                view! { <LineChart data=data label="Memory (MB)" /> }.into_any()
                            }
                        }}
                    </div>
                </div>
            </div>

            // History table
            <div class="rounded-lg overflow-hidden" style="background: var(--surface-1); border: 1px solid var(--border-subtle)">
                <div class="px-4 py-2.5" style="border-bottom: 1px solid var(--border-subtle)">
                    <span class="text-xs font-medium text-slate-400 uppercase tracking-wider">Check History</span>
                </div>
                <div class="max-h-80 overflow-y-auto">
                    <table class="w-full">
                        <thead>
                            <tr class="text-[10px] text-slate-600 uppercase tracking-wider" style="border-bottom: 1px solid var(--border-subtle)">
                                <th class="text-left px-4 py-1.5 font-medium">Time</th>
                                <th class="text-left px-4 py-1.5 font-medium">Type</th>
                                <th class="text-left px-4 py-1.5 font-medium">Status</th>
                                <th class="text-right px-4 py-1.5 font-medium">Response</th>
                                <th class="text-left px-4 py-1.5 font-medium">Message</th>
                            </tr>
                        </thead>
                        <tbody>
                            {move || {
                                let records = history.get();
                                if records.is_empty() {
                                    view! {
                                        <tr><td colspan="5" class="px-4 py-6 text-center text-[11px] text-slate-600">
                                            {if loading.get() { "Loading history..." } else { "No data for this time range" }}
                                        </td></tr>
                                    }.into_any()
                                } else {
                                    records.into_iter().rev().take(100).map(|r| {
                                        let sc = match r.status.as_str() {
                                            "Healthy" => "text-emerald-400",
                                            "Degraded" => "text-amber-400",
                                            "Unhealthy" => "text-red-400",
                                            _ => "text-slate-500",
                                        };
                                        let ts = chrono::DateTime::from_timestamp_millis(r.timestamp)
                                            .map(|dt| dt.format("%H:%M:%S").to_string())
                                            .unwrap_or_else(|| "-".to_string());
                                        view! {
                                            <tr class="hover:bg-slate-800/20 transition-colors" style="border-bottom: 1px solid rgba(148,163,184,0.04)">
                                                <td class="px-4 py-1.5 text-[10px] font-mono-num text-slate-400">{ts}</td>
                                                <td class="px-4 py-1.5 text-[10px] text-slate-600 uppercase">{r.service_type}</td>
                                                <td class="px-4 py-1.5"><span class=format!("text-[10px] font-medium uppercase {}", sc)>{r.status}</span></td>
                                                <td class="px-4 py-1.5 text-right text-xs font-mono-num text-slate-300">{format!("{}ms", r.response_time_ms)}</td>
                                                <td class="px-4 py-1.5 text-[10px] text-slate-600 truncate max-w-xs">{r.status_message}</td>
                                            </tr>
                                        }
                                    }).collect_view().into_any()
                                }
                            }}
                        </tbody>
                    </table>
                </div>
            </div>
        </div>
    }
}
