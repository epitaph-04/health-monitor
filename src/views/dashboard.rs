use leptos::prelude::*;
use crate::types::{Alert, AlertLevel, CheckStatus, ResourceMetric, ServiceHealthCheckInfo};
use crate::sse_provider::use_sse;
use std::collections::HashMap;

#[component]
pub fn Dashboard() -> impl IntoView {
    let sse = use_sse();

    let stats = move || {
        let s = sse.services.get();
        let total = s.len();
        if total == 0 { return (0usize, 0usize, 0usize, 0usize, 100usize, 0u128); }
        let (mut healthy, mut degraded, mut unhealthy, mut unknown) = (0, 0, 0, 0);
        let mut total_rt: u128 = 0;
        for service in s.values() {
            let info = service.get();
            total_rt += info.latest_status.response_time;
            match info.latest_status.status {
                CheckStatus::Healthy => healthy += 1,
                CheckStatus::Degraded => degraded += 1,
                CheckStatus::Unhealthy => unhealthy += 1,
                CheckStatus::Unknown => unknown += 1,
            }
        }
        let score = if total > 0 { (healthy * 100) / total } else { 100 };
        let avg_rt = if total > 0 { total_rt / total as u128 } else { 0 };
        (healthy, degraded, unhealthy, unknown, score, avg_rt)
    };

    let stats_bar = move || view! { <StatsBar stats=Signal::derive(stats) total=Signal::derive(move || sse.services.get().len()) /> }.into_any();
    let table = move || view! { <ServicesTable services=sse.services metrics=sse.metrics /> }.into_any();
    let alerts_panel = move || view! { <AlertsPanel alerts=sse.alerts /> }.into_any();

    view! {
        <div>
            {stats_bar}
            <div class="grid grid-cols-1 xl:grid-cols-4 gap-4 mt-4">
                <div class="xl:col-span-3">
                    {table}
                </div>
                <div>
                    {alerts_panel}
                </div>
            </div>
        </div>
    }
}

#[component]
fn StatsBar(stats: Signal<(usize, usize, usize, usize, usize, u128)>, total: Signal<usize>) -> impl IntoView {
    view! {
        <div class="grid grid-cols-3 sm:grid-cols-6 gap-2">
            {move || {
                let (healthy, degraded, unhealthy, unknown, score, avg_rt) = stats.get();
                let t = total.get();
                view! {
                    <div class="flex items-center gap-3 rounded-lg px-4 py-3" style="background: var(--surface-2)">
                        <div class="w-8 h-8 rounded-md bg-emerald-500/10 flex items-center justify-center">
                            <span class="text-emerald-400 text-sm font-bold font-mono-num">{healthy}</span>
                        </div>
                        <div>
                            <div class="text-[10px] text-slate-500 uppercase tracking-wider">Healthy</div>
                            <div class="text-xs text-slate-400 font-mono-num">{format!("{}/{}", healthy, t)}</div>
                        </div>
                    </div>
                    <div class="flex items-center gap-3 rounded-lg px-4 py-3" style="background: var(--surface-2)">
                        <div class="w-8 h-8 rounded-md bg-amber-500/10 flex items-center justify-center">
                            <span class="text-amber-400 text-sm font-bold font-mono-num">{degraded}</span>
                        </div>
                        <div>
                            <div class="text-[10px] text-slate-500 uppercase tracking-wider">Degraded</div>
                            <div class="text-xs text-slate-400 font-mono-num">{format!("{}/{}", degraded, t)}</div>
                        </div>
                    </div>
                    <div class="flex items-center gap-3 rounded-lg px-4 py-3" style="background: var(--surface-2)">
                        <div class="w-8 h-8 rounded-md bg-red-500/10 flex items-center justify-center">
                            <span class="text-red-400 text-sm font-bold font-mono-num">{unhealthy}</span>
                        </div>
                        <div>
                            <div class="text-[10px] text-slate-500 uppercase tracking-wider">Critical</div>
                            <div class="text-xs text-slate-400 font-mono-num">{format!("{}/{}", unhealthy, t)}</div>
                        </div>
                    </div>
                    <div class="flex items-center gap-3 rounded-lg px-4 py-3" style="background: var(--surface-2)">
                        <div class="w-8 h-8 rounded-md bg-slate-500/10 flex items-center justify-center">
                            <span class="text-slate-400 text-sm font-bold font-mono-num">{unknown}</span>
                        </div>
                        <div>
                            <div class="text-[10px] text-slate-500 uppercase tracking-wider">Unknown</div>
                            <div class="text-xs text-slate-400 font-mono-num">{format!("{}/{}", unknown, t)}</div>
                        </div>
                    </div>
                    <div class="flex items-center gap-3 rounded-lg px-4 py-3" style="background: var(--surface-2)">
                        <div class=move || {
                            let color = if score >= 90 { "bg-emerald-500/10" } else if score >= 70 { "bg-amber-500/10" } else { "bg-red-500/10" };
                            format!("w-8 h-8 rounded-md flex items-center justify-center {}", color)
                        }>
                            <span class=move || {
                                let color = if score >= 90 { "text-emerald-400" } else if score >= 70 { "text-amber-400" } else { "text-red-400" };
                                format!("text-xs font-bold font-mono-num {}", color)
                            }>{move || format!("{}%", score)}</span>
                        </div>
                        <div>
                            <div class="text-[10px] text-slate-500 uppercase tracking-wider">Uptime</div>
                            <div class="text-xs text-slate-400">Score</div>
                        </div>
                    </div>
                    <div class="flex items-center gap-3 rounded-lg px-4 py-3" style="background: var(--surface-2)">
                        <div class="w-8 h-8 rounded-md bg-accent-subtle flex items-center justify-center">
                            <svg class="w-4 h-4 text-accent" fill="none" stroke="currentColor" viewBox="0 0 24 24" stroke-width="2">
                                <circle cx="12" cy="12" r="10" /><polyline points="12 6 12 12 16 14" />
                            </svg>
                        </div>
                        <div>
                            <div class="text-[10px] text-slate-500 uppercase tracking-wider">Avg Latency</div>
                            <div class="text-xs text-slate-300 font-mono-num">{format!("{}ms", avg_rt)}</div>
                        </div>
                    </div>
                }.into_any()
            }}
        </div>
    }
}

#[component]
fn ServicesTable(
    services: ReadSignal<HashMap<String, RwSignal<ServiceHealthCheckInfo>>>,
    metrics: ReadSignal<HashMap<String, ResourceMetric>>,
) -> impl IntoView {
    let status_dot = |status: CheckStatus| match status {
        CheckStatus::Healthy => "bg-emerald-400",
        CheckStatus::Degraded => "bg-amber-400",
        CheckStatus::Unhealthy => "bg-red-500",
        _ => "bg-slate-500",
    };

    view! {
        <div class="rounded-lg overflow-hidden" style="background: var(--surface-1); border: 1px solid var(--border-subtle)">
            <div class="px-4 py-2.5 flex items-center justify-between" style="border-bottom: 1px solid var(--border-subtle)">
                <span class="text-xs font-medium text-slate-400 uppercase tracking-wider">Key Services</span>
                <a href="/services" class="text-[10px] text-accent hover:text-accent-hover transition-colors">
                    {move || format!("View all {} \u{2192}", services.get().len())}
                </a>
            </div>
            <div class="max-h-[520px] overflow-y-auto">
                <table class="w-full">
                    <thead class="sticky top-0 z-10" style="background: var(--surface-1)">
                        <tr class="text-[10px] text-slate-600 uppercase tracking-wider" style="border-bottom: 1px solid var(--border-subtle)">
                            <th class="text-left px-4 py-2 font-medium">Service</th>
                            <th class="text-left px-4 py-2 font-medium">Group</th>
                            <th class="text-right px-4 py-2 font-medium">Response</th>
                            <th class="text-right px-4 py-2 font-medium">CPU</th>
                            <th class="text-right px-4 py-2 font-medium">Memory</th>
                            <th class="text-right px-4 py-2 font-medium">Status</th>
                        </tr>
                    </thead>
                    <tbody>
                        <For
                            each=move || {
                                let key_services = ["main-api", "sales-service", "identity-service", "portal-web", "mongodb", "keycloak"];
                                let all = services.get();
                                let mut filtered: Vec<_> = all.into_iter()
                                    .filter(|(name, _)| key_services.contains(&name.as_str()))
                                    .collect();
                                filtered.sort_by(|a, b| {
                                    let a_idx = key_services.iter().position(|&k| k == a.0).unwrap_or(99);
                                    let b_idx = key_services.iter().position(|&k| k == b.0).unwrap_or(99);
                                    a_idx.cmp(&b_idx)
                                });
                                filtered
                            }
                            key=|s| s.0.clone()
                            children=move |(_, service)| {
                                view! {
                                    <tr class="hover:bg-slate-800/30 transition-colors text-sm cursor-pointer" style="border-bottom: 1px solid rgba(148,163,184,0.04)" on:click=move |_| {
                                        let name = service.get().name;
                                        let window = web_sys::window().unwrap();
                                        let _ = window.location().set_href(&format!("/services/{}", name));
                                    }>
                                        <td class="px-4 py-2">
                                            <div class="flex items-center gap-2">
                                                <div class=move || format!("w-1.5 h-1.5 rounded-full flex-shrink-0 {}", status_dot(service.get().latest_status.status))></div>
                                                <span class="text-slate-200 font-medium text-xs">{move || service.get().name}</span>
                                                <span class="text-[10px] text-slate-600">{move || service.get().service_type.to_string()}</span>
                                            </div>
                                        </td>
                                        <td class="px-4 py-2">
                                            <span class="text-[10px] px-1.5 py-0.5 rounded bg-slate-800/80 text-slate-500">{move || service.get().group.unwrap_or_default()}</span>
                                        </td>
                                        <td class="px-4 py-2 text-right">
                                            <span class="text-xs font-mono-num text-slate-300">{move || format!("{}ms", service.get().latest_status.response_time)}</span>
                                        </td>
                                        <td class="px-4 py-2 text-right">
                                            <span class="text-[10px] font-mono-num text-slate-400">{move || {
                                                let name = service.get().name;
                                                metrics.with(|m| m.get(&name).map(|r| format!("{:.1}%", r.cpu_percent)).unwrap_or_else(|| "-".to_string()))
                                            }}</span>
                                        </td>
                                        <td class="px-4 py-2 text-right">
                                            <span class="text-[10px] font-mono-num text-slate-400">{move || {
                                                let name = service.get().name;
                                                metrics.with(|m| m.get(&name).map(|r| {
                                                    let mb = r.memory_bytes as f64 / 1_048_576.0;
                                                    if r.memory_limit_bytes > 0 {
                                                        let limit_mb = r.memory_limit_bytes as f64 / 1_048_576.0;
                                                        let pct = (r.memory_bytes as f64 / r.memory_limit_bytes as f64) * 100.0;
                                                        format!("{:.0}/{:.0}M ({:.0}%)", mb, limit_mb, pct)
                                                    } else {
                                                        format!("{:.0}M", mb)
                                                    }
                                                }).unwrap_or_else(|| "-".to_string()))
                                            }}</span>
                                        </td>
                                        <td class="px-4 py-2 text-right">
                                            <span class=move || {
                                                let s = service.get().latest_status.status;
                                                let color = match s {
                                                    CheckStatus::Healthy => "text-emerald-400",
                                                    CheckStatus::Degraded => "text-amber-400",
                                                    CheckStatus::Unhealthy => "text-red-400",
                                                    CheckStatus::Unknown => "text-slate-500",
                                                };
                                                format!("text-[10px] font-medium uppercase {}", color)
                                            }>{move || service.get().latest_status.status.to_string()}</span>
                                        </td>
                                    </tr>
                                }.into_any()
                            }
                        />
                    </tbody>
                </table>
            </div>
        </div>
    }
}

#[component]
fn AlertsPanel(alerts: ReadSignal<Vec<Alert>>) -> impl IntoView {
    let dot = |level: AlertLevel| match level {
        AlertLevel::Critical => "bg-red-500",
        AlertLevel::Error => "bg-red-400",
        AlertLevel::Warning => "bg-amber-400",
        AlertLevel::Info => "bg-sky-400",
    };
    let label = |level: AlertLevel| match level {
        AlertLevel::Critical => "CRIT",
        AlertLevel::Error => "ERR",
        AlertLevel::Warning => "WARN",
        AlertLevel::Info => "INFO",
    };
    let label_color = |level: AlertLevel| match level {
        AlertLevel::Critical => "text-red-400",
        AlertLevel::Error => "text-red-300",
        AlertLevel::Warning => "text-amber-300",
        AlertLevel::Info => "text-sky-300",
    };

    view! {
        <div class="rounded-lg overflow-hidden" style="background: var(--surface-1); border: 1px solid var(--border-subtle)">
            <div class="px-4 py-2.5 flex items-center justify-between" style="border-bottom: 1px solid var(--border-subtle)">
                <span class="text-xs font-medium text-slate-400 uppercase tracking-wider">Alerts</span>
                <a href="/alerts" class="text-[10px] text-accent hover:text-accent-hover transition-colors">
                    {move || format!("All {} \u{2192}", alerts.with(|a| a.len()))}
                </a>
            </div>
            <div class="max-h-[520px] overflow-y-auto">
                {move || {
                    if alerts.with(|a| a.is_empty()) {
                        view! {
                            <div class="px-4 py-8 text-center">
                                <div class="text-emerald-500/30 mb-1">
                                    <svg class="w-6 h-6 mx-auto" fill="none" stroke="currentColor" viewBox="0 0 24 24" stroke-width="1.5">
                                        <path stroke-linecap="round" stroke-linejoin="round" d="M9 12l2 2 4-4m6 2a9 9 0 11-18 0 9 9 0 0118 0z"/>
                                    </svg>
                                </div>
                                <p class="text-[11px] text-slate-600">All clear</p>
                            </div>
                        }.into_any()
                    } else {
                        view! {
                            <For
                                each=move || {
                                    let mut sorted = alerts.get();
                                    sorted.sort_by_key(|a| match a.level {
                                        AlertLevel::Critical => 0,
                                        AlertLevel::Error => 1,
                                        AlertLevel::Warning => 2,
                                        AlertLevel::Info => 3,
                                    });
                                    sorted.into_iter().take(5).collect::<Vec<_>>().into_iter()
                                }
                                key=|a| format!("{}-{}", a.service_name, a.timestamp.timestamp_millis())
                                children=move |alert| {
                                    let d = dot(alert.level);
                                    let l = label(alert.level);
                                    let lc = label_color(alert.level);
                                    view! {
                                        <div class="px-3 py-2 hover:bg-slate-800/30 transition-colors" style="border-bottom: 1px solid rgba(148,163,184,0.04)">
                                            <div class="flex items-center gap-2">
                                                <div class=format!("w-1 h-1 rounded-full flex-shrink-0 {}", d)></div>
                                                <span class=format!("text-[9px] font-bold font-mono-num {}", lc)>{l}</span>
                                                <span class="text-[11px] text-slate-300 truncate flex-1">{alert.service_name.clone()}</span>
                                                <span class="text-[9px] font-mono-num text-slate-600 flex-shrink-0">{alert.timestamp.format("%H:%M:%S").to_string()}</span>
                                            </div>
                                            <p class="text-[10px] text-slate-600 truncate ml-5 mt-0.5">{alert.message.clone()}</p>
                                        </div>
                                    }
                                }
                            />
                        }.into_any()
                    }
                }}
            </div>
        </div>
    }
}
