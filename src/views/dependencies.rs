use leptos::prelude::*;
use std::collections::HashMap;
use crate::types::{CheckStatus, ServiceHealthCheckInfo};
use crate::sse_provider::use_sse;

#[component]
pub fn Dependencies() -> impl IntoView {
    let sse = use_sse();

    let grouped_services = move || {
        let s = sse.services.get();
        let mut groups: HashMap<String, Vec<ServiceHealthCheckInfo>> = HashMap::new();
        for sig in s.values() {
            let service = sig.get();
            let group = service.group.clone().unwrap_or_else(|| "other".to_string());
            groups.entry(group).or_default().push(service);
        }
        for services in groups.values_mut() {
            services.sort_by(|a, b| a.name.cmp(&b.name));
        }
        let mut result: Vec<(String, Vec<ServiceHealthCheckInfo>)> = groups.into_iter().collect();
        let order = ["application", "gateway", "proxy", "auth", "database", "messaging", "observability", "integration", "other"];
        result.sort_by(|a, b| {
            let a_idx = order.iter().position(|&o| o == a.0).unwrap_or(99);
            let b_idx = order.iter().position(|&o| o == b.0).unwrap_or(99);
            a_idx.cmp(&b_idx)
        });
        result
    };

    let dot = |status: &CheckStatus| match status {
        CheckStatus::Healthy => "bg-emerald-400",
        CheckStatus::Degraded => "bg-amber-400",
        CheckStatus::Unhealthy => "bg-red-500",
        CheckStatus::Unknown => "bg-slate-500",
    };

    let status_text_color = |status: &CheckStatus| match status {
        CheckStatus::Healthy => "text-emerald-400",
        CheckStatus::Degraded => "text-amber-400",
        CheckStatus::Unhealthy => "text-red-400",
        CheckStatus::Unknown => "text-slate-500",
    };

    let group_label = |group: &str| match group {
        "proxy" => "Proxy",
        "gateway" => "Gateway",
        "application" => "Application",
        "auth" => "Auth",
        "messaging" => "Messaging",
        "database" => "Database",
        "observability" => "Observability",
        "integration" => "Integration",
        _ => "Other",
    };

    view! {
        <div>
            {move || {
                let groups = grouped_services();
                if groups.is_empty() {
                    view! {
                        <div class="flex items-center justify-center py-20">
                            <p class="text-xs text-slate-600">Waiting for service data...</p>
                        </div>
                    }.into_any()
                } else {
                    // Build a flat list of all services with group info for a single table
                    view! {
                        <div class="rounded-lg overflow-hidden" style="background: var(--surface-1); border: 1px solid var(--border-subtle)">
                            <div class="max-h-[calc(100vh-120px)] overflow-y-auto">
                                <table class="w-full" style="table-layout: fixed">
                                    <colgroup>
                                        <col style="width: 18%" />
                                        <col style="width: 8%" />
                                        <col style="width: 10%" />
                                        <col style="width: 10%" />
                                        <col style="width: 54%" />
                                    </colgroup>
                                    <thead class="sticky top-0 z-10" style="background: var(--surface-1)">
                                        <tr class="text-[10px] text-slate-600 uppercase tracking-wider" style="border-bottom: 1px solid var(--border-subtle)">
                                            <th class="text-left px-4 py-2 font-medium">Service</th>
                                            <th class="text-left px-4 py-2 font-medium">Type</th>
                                            <th class="text-right px-4 py-2 font-medium">Response</th>
                                            <th class="text-right px-4 py-2 font-medium">Status</th>
                                            <th class="text-left px-4 py-2 font-medium">Dependencies</th>
                                        </tr>
                                    </thead>
                                    <tbody>
                                        {groups.into_iter().map(|(group, services_in_group)| {
                                            let label = group_label(&group);
                                            let healthy = services_in_group.iter().filter(|s| s.latest_status.status == CheckStatus::Healthy).count();
                                            let total = services_in_group.len();

                                            view! {
                                                // Group header row
                                                <tr style="background: var(--surface-2)">
                                                    <td colspan="5" class="px-4 py-1.5">
                                                        <div class="flex items-center justify-between">
                                                            <span class="text-[10px] font-semibold text-slate-400 uppercase tracking-widest">{label}</span>
                                                            <span class=move || {
                                                                let c = if healthy == total { "text-emerald-500" } else { "text-amber-500" };
                                                                format!("text-[9px] font-mono-num {}", c)
                                                            }>{format!("{}/{}", healthy, total)}</span>
                                                        </div>
                                                    </td>
                                                </tr>
                                                // Service rows
                                                {services_in_group.into_iter().map(|svc| {
                                                    let d = dot(&svc.latest_status.status);
                                                    let sc = status_text_color(&svc.latest_status.status);
                                                    let name = svc.name.clone();
                                                    let svc_type = svc.service_type.to_string();
                                                    let rt = format!("{}ms", svc.latest_status.response_time);
                                                    let status = svc.latest_status.status.to_string();
                                                    let deps = svc.depends_on.clone();
                                                    let live_deps = svc.dependencies.clone();
                                                    let has_deps = !deps.is_empty() || !live_deps.is_empty();
                                                    let svc_services = sse.services;

                                                    view! {
                                                        <tr class="hover:bg-slate-800/20 transition-colors" style="border-bottom: 1px solid rgba(148,163,184,0.04)">
                                                            <td class="px-4 py-2">
                                                                <div class="flex items-center gap-2">
                                                                    <div class=format!("w-1.5 h-1.5 rounded-full flex-shrink-0 {}", d)></div>
                                                                    <span class="text-xs font-medium text-slate-200">{name}</span>
                                                                </div>
                                                            </td>
                                                            <td class="px-4 py-2">
                                                                <span class="text-[10px] text-slate-600 uppercase">{svc_type}</span>
                                                            </td>
                                                            <td class="px-4 py-2 text-right">
                                                                <span class="text-xs font-mono-num text-slate-400">{rt}</span>
                                                            </td>
                                                            <td class="px-4 py-2 text-right">
                                                                <span class=format!("text-[10px] font-medium uppercase {}", sc)>{status}</span>
                                                            </td>
                                                            <td class="px-4 py-2">
                                                                {if has_deps {
                                                                    view! {
                                                                        <div class="flex flex-wrap gap-1">
                                                                            {live_deps.iter().map(|dep| {
                                                                                let dc = dot(&dep.status);
                                                                                let dn = dep.name.clone();
                                                                                view! {
                                                                                    <span class="inline-flex items-center gap-0.5 px-1.5 py-0.5 rounded text-[9px] text-slate-400" style="background: var(--surface-0)">
                                                                                        <span class=format!("w-1 h-1 rounded-full {}", dc)></span>
                                                                                        {dn}
                                                                                    </span>
                                                                                }
                                                                            }).collect::<Vec<_>>()}
                                                                            {deps.iter().map(|dep| {
                                                                                let dep_status = svc_services.with(|s| {
                                                                                    s.get(dep).map(|d| d.get().latest_status.status.clone()).unwrap_or(CheckStatus::Unknown)
                                                                                });
                                                                                let dc = dot(&dep_status);
                                                                                let dn = dep.clone();
                                                                                view! {
                                                                                    <span class="inline-flex items-center gap-0.5 px-1.5 py-0.5 rounded text-[9px] text-slate-500" style="background: var(--surface-0)">
                                                                                        <span class=format!("w-1 h-1 rounded-full {}", dc)></span>
                                                                                        {dn}
                                                                                    </span>
                                                                                }
                                                                            }).collect::<Vec<_>>()}
                                                                        </div>
                                                                    }.into_any()
                                                                } else {
                                                                    view! { <span class="text-[9px] text-slate-700">"\u{2014}"</span> }.into_any()
                                                                }}
                                                            </td>
                                                        </tr>
                                                    }
                                                }).collect::<Vec<_>>()}
                                            }
                                        }).collect::<Vec<_>>()}
                                    </tbody>
                                </table>
                            </div>
                        </div>

                    }.into_any()
                }
            }}
        </div>
    }
}
