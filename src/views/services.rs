use leptos::prelude::*;
use crate::components::service_card::ServiceCard;
use crate::sse_provider::use_sse;

#[component]
pub fn Services() -> impl IntoView {
    let sse = use_sse();
    let (filter_group, set_filter_group) = signal(String::from("all"));

    let available_groups = move || {
        let s = sse.services.get();
        let mut groups: Vec<String> = s.values()
            .map(|v| v.get().group.clone().unwrap_or_else(|| "other".to_string()))
            .collect::<std::collections::HashSet<_>>()
            .into_iter()
            .collect();
        groups.sort();
        groups
    };

    let filtered_services = move || {
        let f = filter_group.get();
        sse.services.get().into_iter().filter(|(_, v)| {
            if f == "all" { return true; }
            v.get().group.as_deref().unwrap_or("other") == f
        }).collect::<Vec<_>>()
    };

    let pill = move |key: &str| {
        let f = filter_group.get();
        if f == key {
            "px-2.5 py-1 rounded-full text-[10px] font-medium bg-accent-muted text-accent ring-1 ring-accent capitalize"
        } else {
            "px-2.5 py-1 rounded-full text-[10px] font-medium text-slate-500 hover:text-slate-400 capitalize"
        }
    };

    view! {
        <div>
            <div class="flex items-center justify-between mb-3">
                <div class="flex items-center gap-1.5 flex-wrap">
                    <button
                        on:click=move |_| set_filter_group.set("all".to_string())
                        class=move || pill("all")
                    >"All"</button>
                    <For
                        each=available_groups
                        key=|g| g.clone()
                        children=move |group| {
                            let gc = group.clone();
                            let gd = group.clone();
                            view! {
                                <button
                                    on:click=move |_| set_filter_group.set(gc.clone())
                                    class=move || pill(&group)
                                >{gd}</button>
                            }
                        }
                    />
                </div>
                <span class="text-[10px] text-slate-600 font-mono-num">{move || format!("{} services", sse.services.get().len())}</span>
            </div>

            <div class="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 xl:grid-cols-4 gap-2">
                <For
                    each=filtered_services
                    key=|state| state.0.clone()
                    children=move |(_, val)| {
                        view! { <ServiceCard info=val /> }.into_any()
                    }
                />
            </div>
        </div>
    }
}
