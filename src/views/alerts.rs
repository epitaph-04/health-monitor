use leptos::prelude::*;
use crate::components::AlertCard;
use crate::types::AlertLevel;
use crate::sse_provider::use_sse;

#[component]
pub fn Alerts() -> impl IntoView {
    let sse = use_sse();
    let (filter, set_filter) = signal(String::from("all"));

    let filtered_alerts = move || {
        let f = filter.get();
        sse.alerts.get().into_iter().filter(|a| {
            match f.as_str() {
                "critical" => a.level == AlertLevel::Critical,
                "warning" => a.level == AlertLevel::Warning,
                "info" => a.level == AlertLevel::Info,
                "error" => a.level == AlertLevel::Error,
                _ => true,
            }
        }).collect::<Vec<_>>()
    };

    let alert_counts = move || {
        let all = sse.alerts.get();
        let critical = all.iter().filter(|a| a.level == AlertLevel::Critical).count();
        let warning = all.iter().filter(|a| a.level == AlertLevel::Warning).count();
        let error = all.iter().filter(|a| a.level == AlertLevel::Error).count();
        let info = all.iter().filter(|a| a.level == AlertLevel::Info).count();
        (all.len(), critical, warning, error, info)
    };

    let pill = move |key: &'static str| {
        let f = filter.get();
        let base = "px-2.5 py-1 rounded-full text-[10px] font-medium transition-all cursor-pointer";
        if f == key {
            match key {
                "critical" => format!("{base} bg-red-500/20 text-red-400 ring-1 ring-red-500/50"),
                "warning" => format!("{base} bg-amber-500/20 text-amber-400 ring-1 ring-amber-500/50"),
                "error" => format!("{base} bg-red-400/20 text-red-300 ring-1 ring-red-400/50"),
                "info" => format!("{base} bg-blue-500/20 text-blue-400 ring-1 ring-blue-500/50"),
                _ => format!("{base} bg-accent-muted text-accent ring-1 ring-accent"),
            }
        } else {
            format!("{base} text-slate-500 hover:text-slate-400")
        }
    };

    view! {
        <div>
            // Stats + filters inline
            <div class="flex items-center justify-between mb-3">
                <div class="flex items-center gap-4">
                    <div class="flex items-center gap-1.5">
                        <button on:click=move |_| set_filter.set("all".to_string()) class=move || pill("all")>
                            {move || format!("All {}", alert_counts().0)}
                        </button>
                        <button on:click=move |_| set_filter.set("critical".to_string()) class=move || pill("critical")>
                            {move || format!("Critical {}", alert_counts().1)}
                        </button>
                        <button on:click=move |_| set_filter.set("warning".to_string()) class=move || pill("warning")>
                            {move || format!("Warning {}", alert_counts().2)}
                        </button>
                        <button on:click=move |_| set_filter.set("error".to_string()) class=move || pill("error")>
                            {move || format!("Error {}", alert_counts().3)}
                        </button>
                        <button on:click=move |_| set_filter.set("info".to_string()) class=move || pill("info")>
                            {move || format!("Recovery {}", alert_counts().4)}
                        </button>
                    </div>
                </div>
            </div>

            // Alert list
            <div class="rounded-lg overflow-hidden" style="background: var(--surface-1); border: 1px solid var(--border-subtle)">
                {move || {
                    let alerts = filtered_alerts();
                    if alerts.is_empty() {
                        view! {
                            <div class="flex flex-col items-center justify-center py-12">
                                <svg xmlns="http://www.w3.org/2000/svg" class="h-8 w-8 text-emerald-500/40 mb-2" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="1.5">
                                    <path stroke-linecap="round" stroke-linejoin="round" d="M9 12l2 2 4-4m6 2a9 9 0 11-18 0 9 9 0 0118 0z" />
                                </svg>
                                <p class="text-xs text-slate-500">No alerts</p>
                            </div>
                        }.into_any()
                    } else {
                        view! {
                            <For
                                each=move || filtered_alerts()
                                key=|a| format!("{}-{}-{:?}", a.service_name, a.timestamp.timestamp_millis(), a.level)
                                children=move |alert| view! { <AlertCard alert=alert/> }
                            />
                        }.into_any()
                    }
                }}
            </div>
        </div>
    }
}
