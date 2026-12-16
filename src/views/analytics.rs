use leptos::prelude::*;
use crate::components::{LineChart, BarChart, DoughnutChart};
use crate::types::{CheckStatus, ServiceHealthCheckInfo};
use crate::sse_provider::use_sse;
use std::collections::HashMap;

#[component]
pub fn Analytics() -> impl IntoView {
    let sse = use_sse();
    let (response_history, set_response_history) = signal(Vec::<(f64, f64)>::new());
    let (tick, set_tick) = signal(0u64);

    // Track average response time across all services over time
    Effect::new(move |_| {
        let services = sse.services.get();
        if services.is_empty() { return; }

        let total_rt: f64 = services.values()
            .map(|v| v.get().latest_status.response_time as f64)
            .sum();
        let avg_rt = total_rt / services.len() as f64;

        set_tick.update(|t| *t += 1);
        let t = tick.get_untracked() as f64;

        set_response_history.update(|h| {
            h.push((t, avg_rt));
            if h.len() > 60 { h.remove(0); }
        });
    });

    let response_time_data = move || {
        let s = sse.services.get();
        let mut data: Vec<(String, f64)> = s.values()
            .map(|v| { let i = v.get(); (i.name.clone(), i.latest_status.response_time as f64) })
            .collect();
        data.sort_by(|a, b| a.0.cmp(&b.0));
        data
    };

    let status_distribution = move || {
        let s = sse.services.get();
        let (mut h, mut d, mut u, mut k) = (0.0, 0.0, 0.0, 0.0);
        for v in s.values() {
            match v.get().latest_status.status {
                CheckStatus::Healthy => h += 1.0,
                CheckStatus::Degraded => d += 1.0,
                CheckStatus::Unhealthy => u += 1.0,
                CheckStatus::Unknown => k += 1.0,
            }
        }
        let mut r = vec![];
        if h > 0.0 { r.push(("Healthy".to_string(), h)); }
        if d > 0.0 { r.push(("Degraded".to_string(), d)); }
        if u > 0.0 { r.push(("Unhealthy".to_string(), u)); }
        if k > 0.0 { r.push(("Unknown".to_string(), k)); }
        if r.is_empty() { r.push(("No Data".to_string(), 1.0)); }
        r
    };

    let group_stats = move || {
        let s = sse.services.get();
        let mut groups: HashMap<String, (usize, usize)> = HashMap::new();
        for v in s.values() {
            let info = v.get();
            let group = info.group.clone().unwrap_or_else(|| "ungrouped".to_string());
            let entry = groups.entry(group).or_insert((0, 0));
            entry.0 += 1;
            if info.latest_status.status == CheckStatus::Healthy { entry.1 += 1; }
        }
        let mut result: Vec<(String, f64)> = groups.into_iter()
            .map(|(g, (t, h))| (g, if t > 0 { (h as f64 / t as f64) * 100.0 } else { 0.0 }))
            .collect();
        result.sort_by(|a, b| a.0.cmp(&b.0));
        result
    };

    let avg_rt = move || {
        let s = sse.services.get();
        if s.is_empty() { return 0u64; }
        let total: u128 = s.values().map(|v| v.get().latest_status.response_time).sum();
        (total / s.len() as u128) as u64
    };

    let uptime = move || {
        let s = sse.services.get();
        if s.is_empty() { return 100usize; }
        let h = s.values().filter(|v| v.get().latest_status.status == CheckStatus::Healthy).count();
        (h * 100) / s.len()
    };

    let fastest = move || {
        sse.services.get().values()
            .map(|v| { let i = v.get(); (i.name.clone(), i.latest_status.response_time) })
            .min_by_key(|(_, rt)| *rt)
            .map(|(n, rt)| (n, rt as u64))
    };

    let slowest = move || {
        sse.services.get().values()
            .map(|v| { let i = v.get(); (i.name.clone(), i.latest_status.response_time) })
            .max_by_key(|(_, rt)| *rt)
            .map(|(n, rt)| (n, rt as u64))
    };

    let table_data = move || {
        let s = sse.services.get();
        let mut rows: Vec<ServiceHealthCheckInfo> = s.values().map(|v| v.get()).collect();
        rows.sort_by(|a, b| a.name.cmp(&b.name));
        rows
    };

    view! {
        <div>
            // Stats row
            <div class="grid grid-cols-3 sm:grid-cols-5 gap-2 mb-4">
                <div class="flex items-center gap-3 rounded-lg px-3 py-2.5" style="background: var(--surface-2)">
                    <div class="w-1.5 h-1.5 rounded-full bg-accent flex-shrink-0"></div>
                    <div>
                        <div class="text-[9px] text-slate-600 uppercase tracking-wider">Services</div>
                        <div class="text-sm font-bold text-slate-200 font-mono-num">{move || sse.services.get().len()}</div>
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
                    <div class="w-1.5 h-1.5 rounded-full bg-emerald-400 flex-shrink-0"></div>
                    <div>
                        <div class="text-[9px] text-slate-600 uppercase tracking-wider">Uptime</div>
                        <div class="text-sm font-bold text-emerald-400 font-mono-num">{move || format!("{}%", uptime())}</div>
                    </div>
                </div>
                <div class="flex items-center gap-3 rounded-lg px-3 py-2.5" style="background: var(--surface-2)">
                    <div class="w-1.5 h-1.5 rounded-full bg-green-400 flex-shrink-0"></div>
                    <div>
                        <div class="text-[9px] text-slate-600 uppercase tracking-wider">Fastest</div>
                        {move || match fastest() {
                            Some((n, rt)) => view! { <div class="text-xs text-slate-300 truncate"><span class="font-mono-num">{rt}</span><span class="text-slate-600">"ms "</span><span class="text-slate-500">{n}</span></div> }.into_any(),
                            None => view! { <div class="text-xs text-slate-600">-</div> }.into_any(),
                        }}
                    </div>
                </div>
                <div class="flex items-center gap-3 rounded-lg px-3 py-2.5" style="background: var(--surface-2)">
                    <div class="w-1.5 h-1.5 rounded-full bg-amber-400 flex-shrink-0"></div>
                    <div>
                        <div class="text-[9px] text-slate-600 uppercase tracking-wider">Slowest</div>
                        {move || match slowest() {
                            Some((n, rt)) => view! { <div class="text-xs text-slate-300 truncate"><span class="font-mono-num">{rt}</span><span class="text-slate-600">"ms "</span><span class="text-slate-500">{n}</span></div> }.into_any(),
                            None => view! { <div class="text-xs text-slate-600">-</div> }.into_any(),
                        }}
                    </div>
                </div>
            </div>

            // Charts - 2x2
            <div class="grid grid-cols-1 lg:grid-cols-2 gap-3 mb-3">
                <div class="rounded-lg p-4" style="background: var(--surface-1); border: 1px solid var(--border-subtle)">
                    <h2 class="text-xs font-medium text-slate-400 uppercase tracking-wider mb-3">Response Time Trend</h2>
                    <div class="h-52">
                        {move || {
                            let data = response_history.get();
                            if data.is_empty() {
                                view! { <div class="w-full h-full flex items-center justify-center"><p class="text-[11px] text-slate-600">Collecting data...</p></div> }.into_any()
                            } else {
                                view! { <LineChart data=data/> }.into_any()
                            }
                        }}
                    </div>
                </div>
                <div class="rounded-lg p-4" style="background: var(--surface-1); border: 1px solid var(--border-subtle)">
                    <h2 class="text-xs font-medium text-slate-400 uppercase tracking-wider mb-3">Response Time by Service</h2>
                    <div class="h-52">
                        {move || {
                            let data = response_time_data();
                            if data.is_empty() {
                                view! { <div class="w-full h-full flex items-center justify-center"><p class="text-[11px] text-slate-600">Collecting data...</p></div> }.into_any()
                            } else {
                                view! { <BarChart data=data/> }.into_any()
                            }
                        }}
                    </div>
                </div>
            </div>
            <div class="grid grid-cols-1 lg:grid-cols-2 gap-3 mb-4">
                <div class="rounded-lg p-4" style="background: var(--surface-1); border: 1px solid var(--border-subtle)">
                    <h2 class="text-xs font-medium text-slate-400 uppercase tracking-wider mb-3">Status Distribution</h2>
                    <div class="h-52">
                        {move || { let data = status_distribution(); view! { <DoughnutChart data=data/> } }}
                    </div>
                </div>
                <div class="rounded-lg p-4" style="background: var(--surface-1); border: 1px solid var(--border-subtle)">
                    <h2 class="text-xs font-medium text-slate-400 uppercase tracking-wider mb-3">Uptime by Group</h2>
                    <div class="h-52">
                        {move || {
                            let data = group_stats();
                            if data.is_empty() {
                                view! { <div class="w-full h-full flex items-center justify-center"><p class="text-[11px] text-slate-600">Collecting data...</p></div> }.into_any()
                            } else {
                                view! { <BarChart data=data color="rgb(34,197,94)"/> }.into_any()
                            }
                        }}
                    </div>
                </div>
            </div>

            // Performance table
            <div class="rounded-lg overflow-hidden" style="background: var(--surface-1); border: 1px solid var(--border-subtle)">
                <div class="px-4 py-2.5" style="border-bottom: 1px solid var(--border-subtle)">
                    <span class="text-xs font-medium text-slate-400 uppercase tracking-wider">Service Performance</span>
                </div>
                <table class="w-full">
                    <thead>
                        <tr class="text-[10px] text-slate-600 uppercase tracking-wider" style="border-bottom: 1px solid var(--border-subtle)">
                            <th class="text-left px-4 py-1.5 font-medium">Name</th>
                            <th class="text-left px-4 py-1.5 font-medium">Group</th>
                            <th class="text-left px-4 py-1.5 font-medium">Status</th>
                            <th class="text-right px-4 py-1.5 font-medium">Response</th>
                            <th class="text-right px-4 py-1.5 font-medium">Checked</th>
                        </tr>
                    </thead>
                    <tbody>
                        {move || {
                            let rows = table_data();
                            if rows.is_empty() {
                                view! { <tr><td colspan="5" class="px-4 py-6 text-center text-[11px] text-slate-600">Waiting for data...</td></tr> }.into_any()
                            } else {
                                rows.into_iter().map(|svc| {
                                    let sc = match svc.latest_status.status {
                                        CheckStatus::Healthy => "text-emerald-400",
                                        CheckStatus::Degraded => "text-amber-400",
                                        CheckStatus::Unhealthy => "text-red-400",
                                        CheckStatus::Unknown => "text-slate-500",
                                    };
                                    let group = svc.group.clone().unwrap_or_default();
                                    let rt = svc.latest_status.response_time as u64;
                                    let ts = svc.latest_status.timestamp.format("%H:%M:%S").to_string();
                                    let status = svc.latest_status.status.to_string();
                                    view! {
                                        <tr class="hover:bg-slate-800/30 transition-colors" style="border-bottom: 1px solid rgba(148,163,184,0.04)">
                                            <td class="px-4 py-1.5 text-xs font-medium text-slate-200">{svc.name}</td>
                                            <td class="px-4 py-1.5"><span class="text-[10px] px-1.5 py-0.5 rounded bg-slate-800/80 text-slate-500">{group}</span></td>
                                            <td class="px-4 py-1.5"><span class=format!("text-[10px] font-medium uppercase {}", sc)>{status}</span></td>
                                            <td class="px-4 py-1.5 text-right text-xs font-mono-num text-slate-300">{format!("{}ms", rt)}</td>
                                            <td class="px-4 py-1.5 text-right text-[10px] font-mono-num text-slate-600">{ts}</td>
                                        </tr>
                                    }
                                }).collect_view().into_any()
                            }
                        }}
                    </tbody>
                </table>
            </div>
        </div>
    }
}
