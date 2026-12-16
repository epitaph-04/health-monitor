use leptos::prelude::*;
use leptos_router::hooks::use_location;

#[component]
pub fn NavLink(
    href: &'static str,
    text: &'static str,
    icon: &'static str,
) -> impl IntoView {
    let location = use_location();
    let is_active = move || {
        let path = location.pathname.get();
        if href == "/" {
            path == "/"
        } else {
            path.starts_with(href)
        }
    };

    view! {
        <a
            href=href
            class=move || {
                if is_active() {
                    "nav-active flex items-center gap-1.5 px-3 py-1.5 text-sm font-medium text-slate-100 rounded-md transition-all duration-200"
                } else {
                    "flex items-center gap-1.5 px-3 py-1.5 text-sm font-medium text-slate-400 hover:text-slate-200 rounded-md transition-all duration-200 hover:bg-slate-800/50"
                }
            }
        >
            <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" class="opacity-70 flex-shrink-0">
                <path d=icon />
            </svg>
            <span class="hidden md:inline whitespace-nowrap">{text}</span>
        </a>
    }
}
