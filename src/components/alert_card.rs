use leptos::prelude::*;
use crate::types::{Alert, AlertLevel};

#[component]
pub fn AlertCard(alert: Alert) -> impl IntoView {
    let level = alert.level.clone();

    let border_color = match level {
        AlertLevel::Critical => "border-red-500",
        AlertLevel::Error => "border-red-400",
        AlertLevel::Warning => "border-amber-500",
        AlertLevel::Info => "border-blue-400",
    };

    let icon_color = match level {
        AlertLevel::Critical => "text-red-500",
        AlertLevel::Error => "text-red-400",
        AlertLevel::Warning => "text-amber-500",
        AlertLevel::Info => "text-blue-400",
    };

    let icon_svg = match level {
        AlertLevel::Critical => view! {
            <svg xmlns="http://www.w3.org/2000/svg" fill="none" viewBox="0 0 24 24" stroke-width="2" stroke="currentColor" class=format!("w-4 h-4 flex-shrink-0 {icon_color}")>
                <path stroke-linecap="round" stroke-linejoin="round" d="M12 9v3.75m-9.303 3.376c-.866 1.5.217 3.374 1.948 3.374h14.71c1.73 0 2.813-1.874 1.948-3.374L13.949 3.378c-.866-1.5-3.032-1.5-3.898 0L2.697 16.126zM12 15.75h.007v.008H12v-.008z" />
            </svg>
        }.into_any(),
        AlertLevel::Error => view! {
            <svg xmlns="http://www.w3.org/2000/svg" fill="none" viewBox="0 0 24 24" stroke-width="2" stroke="currentColor" class=format!("w-4 h-4 flex-shrink-0 {icon_color}")>
                <path stroke-linecap="round" stroke-linejoin="round" d="M12 9v3.75m9-.75a9 9 0 11-18 0 9 9 0 0118 0zm-9 3.75h.008v.008H12v-.008z" />
            </svg>
        }.into_any(),
        AlertLevel::Warning => view! {
            <svg xmlns="http://www.w3.org/2000/svg" fill="none" viewBox="0 0 24 24" stroke-width="2" stroke="currentColor" class=format!("w-4 h-4 flex-shrink-0 {icon_color}")>
                <path stroke-linecap="round" stroke-linejoin="round" d="M12 9v3.75m-9.303 3.376c-.866 1.5.217 3.374 1.948 3.374h14.71c1.73 0 2.813-1.874 1.948-3.374L13.949 3.378c-.866-1.5-3.032-1.5-3.898 0L2.697 16.126zM12 15.75h.007v.008H12v-.008z" />
            </svg>
        }.into_any(),
        AlertLevel::Info => view! {
            <svg xmlns="http://www.w3.org/2000/svg" fill="none" viewBox="0 0 24 24" stroke-width="2" stroke="currentColor" class=format!("w-4 h-4 flex-shrink-0 {icon_color}")>
                <path stroke-linecap="round" stroke-linejoin="round" d="M11.25 11.25l.041-.02a.75.75 0 011.063.852l-.708 2.836a.75.75 0 001.063.853l.041-.021M21 12a9 9 0 11-18 0 9 9 0 0118 0zm-9-3.75h.008v.008H12V8.25z" />
            </svg>
        }.into_any(),
    };

    let timestamp_str = alert.timestamp.format("%H:%M:%S").to_string();

    view! {
        <div class=format!("border-l-2 {border_color} bg-slate-800/50 hover:bg-slate-800 transition-colors duration-150 px-3 py-2")>
            <div class="flex items-center gap-2 min-w-0">
                {icon_svg}
                <div class="flex items-center gap-2 min-w-0 flex-1">
                    <span class="text-xs font-semibold text-slate-200 whitespace-nowrap">{alert.service_name.clone()}</span>
                    <span class="text-xs text-slate-400 truncate">{alert.message.clone()}</span>
                </div>
                <span class="text-[10px] text-slate-500 font-mono whitespace-nowrap flex-shrink-0">{timestamp_str}</span>
            </div>
            {alert.details.map(|d| view! {
                <p class="text-[11px] text-slate-500 mt-0.5 ml-6 truncate">{d}</p>
            })}
        </div>
    }
}
