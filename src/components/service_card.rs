use leptos::prelude::*;
use crate::types::service_event::{CheckStatus, ServiceHealthCheckInfo};

#[component]
pub fn ServiceCard(info: RwSignal<ServiceHealthCheckInfo>) -> impl IntoView {
    let border_color = move || match info.get().latest_status.status {
        CheckStatus::Healthy => "border-emerald-500",
        CheckStatus::Degraded => "border-amber-500",
        CheckStatus::Unhealthy => "border-red-500",
        CheckStatus::Unknown => "border-slate-500",
    };

    let dot_color = move || match info.get().latest_status.status {
        CheckStatus::Healthy => "bg-emerald-500",
        CheckStatus::Degraded => "bg-amber-500",
        CheckStatus::Unhealthy => "bg-red-500",
        CheckStatus::Unknown => "bg-slate-500",
    };

    let badge_class = move || {
        let base = "text-[10px] font-medium px-1.5 py-0.5 rounded-full";
        match info.get().latest_status.status {
            CheckStatus::Healthy => format!("{base} bg-emerald-500/10 text-emerald-400 ring-1 ring-emerald-500/20"),
            CheckStatus::Degraded => format!("{base} bg-amber-500/10 text-amber-400 ring-1 ring-amber-500/20"),
            CheckStatus::Unhealthy => format!("{base} bg-red-500/10 text-red-400 ring-1 ring-red-500/20"),
            CheckStatus::Unknown => format!("{base} bg-slate-500/10 text-slate-400 ring-1 ring-slate-500/20"),
        }
    };

    view! {
        <a href=move || format!("/services/{}", info.get().name) class=move || format!(
            "block border-l-2 {} bg-slate-800/50 hover:bg-slate-800 rounded-r-lg transition-colors duration-150 p-3 space-y-2 cursor-pointer no-underline",
            border_color()
        )>
            // Top: status dot + name + group badge
            <div class="flex items-center gap-2 min-w-0">
                <span class=move || format!("w-2 h-2 rounded-full flex-shrink-0 {}", dot_color())></span>
                <span class="text-sm font-semibold text-slate-100 truncate">{move || info.get().name}</span>
                {move || info.get().group.map(|g| view! {
                    <span class="text-[10px] px-1.5 py-0.5 rounded-full bg-slate-600 text-slate-300 flex-shrink-0">{g}</span>
                })}
            </div>

            // Middle: URL + status badge
            <div class="flex items-center justify-between gap-2">
                <p class="text-[11px] text-slate-500 truncate min-w-0" title=move || info.get().url.clone()>
                    <span class="text-slate-400 font-medium">{move || info.get().service_type.to_string()}</span>
                    <span class="text-slate-600 mx-0.5">"://"</span>
                    <span>{move || {
                        let url = info.get().url;
                        url.replace("http://", "").replace("https://", "")
                    }}</span>
                </p>
                <span class=badge_class>
                    {move || info.get().latest_status.status.to_string()}
                </span>
            </div>

            // Bottom: response time, timestamp, interval
            <div class="flex items-center justify-between text-[11px] text-slate-500">
                <div class="flex items-center gap-3">
                    <span class="flex items-center gap-1">
                        <svg xmlns="http://www.w3.org/2000/svg" width="10" height="10" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="text-slate-600">
                            <circle cx="12" cy="12" r="10" />
                            <polyline points="12 6 12 12 16 14" />
                        </svg>
                        <span class="font-mono">{move || format!("{}ms", info.get().latest_status.response_time)}</span>
                    </span>
                    <span class="flex items-center gap-1">
                        <svg xmlns="http://www.w3.org/2000/svg" width="10" height="10" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="text-slate-600">
                            <rect x="3" y="4" width="18" height="18" rx="2" ry="2" />
                            <line x1="16" y1="2" x2="16" y2="6" />
                            <line x1="8" y1="2" x2="8" y2="6" />
                            <line x1="3" y1="10" x2="21" y2="10" />
                        </svg>
                        <span class="font-mono">{move || info.get().latest_status.timestamp.format("%H:%M:%S").to_string()}</span>
                    </span>
                </div>
                <span class="text-slate-600 font-mono">{move || format!("{}s interval", info.get().interval_seconds)}</span>
            </div>
        </a>
    }
}
