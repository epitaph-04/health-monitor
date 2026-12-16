use leptos::prelude::*;
use leptos_meta::{provide_meta_context, Stylesheet, Title};
use leptos_router::{
    components::{Route, Router, Routes},
    StaticSegment, ParamSegment, WildcardSegment,
};
use crate::views::{Alerts, Analytics, Dashboard, Dependencies, NotFound, ServiceDetail, Services};
use crate::components::{NavLink, UserMenu};
use crate::sse_provider::{SseProvider, use_sse};
use crate::types::UserInfo;

#[server(GetCurrentUser)]
pub async fn get_current_user() -> Result<Option<UserInfo>, ServerFnError> {
    use leptos_axum::extract;
    let user: Result<axum::Extension<UserInfo>, _> = extract().await;
    Ok(user.ok().map(|ext| ext.0))
}

#[component]
pub fn App() -> impl IntoView {
    provide_meta_context();

    let user_resource = Resource::new(|| (), |_| get_current_user());
    provide_context(user_resource);

    view! {
        <Stylesheet id="leptos" href="/pkg/rxmonitor.css"/>
        <Title text="RxConnect Monitor"/>
        <Router>
            <SseProvider>
                <AppShell />
            </SseProvider>
        </Router>
    }
}

#[component]
fn AppShell() -> impl IntoView {
    let header = move || view! { <Header /> }.into_any();
    let routes = move || view! {
        <Routes fallback=move || view! { <NotFound/> }>
            <Route path=StaticSegment("") view=Dashboard/>
            <Route path=StaticSegment("services") view=Services/>
            <Route path=(StaticSegment("services"), ParamSegment("name")) view=ServiceDetail/>
            <Route path=StaticSegment("analytics") view=Analytics/>
            <Route path=StaticSegment("alerts") view=Alerts/>
            <Route path=StaticSegment("dependencies") view=Dependencies/>
            <Route path=WildcardSegment("any") view=NotFound/>
        </Routes>
    }.into_any();

    view! {
        <div class="min-h-screen text-slate-100" style="background: var(--surface-0)">
            {header}
            <main class="max-w-screen-2xl mx-auto px-4 sm:px-6 lg:px-8 py-6">
                {routes}
            </main>
        </div>
    }
}

#[component]
fn Header() -> impl IntoView {
    let sse = use_sse();

    view! {
        <header class="sticky top-0 z-50 border-b" style="background: var(--surface-1); border-color: var(--border)">
            <div class="max-w-screen-2xl mx-auto px-4 sm:px-6 lg:px-8">
                <div class="flex items-center justify-between h-14">
                    <div class="flex items-center gap-8">
                        <a href="/" class="flex items-center gap-2.5">
                            <div class="w-7 h-7 rounded-lg bg-accent-subtle flex items-center justify-center">
                                <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round" class="text-accent">
                                    <path d="M22 12h-4l-3 9L9 3l-3 9H2"/>
                                </svg>
                            </div>
                            <span class="text-sm font-semibold tracking-tight text-slate-100">RxConnect</span>
                        </a>
                        <nav class="flex items-center gap-1 overflow-x-auto">
                            {view! { <NavLink href="/" text="Dashboard" icon="M3 12l2-2m0 0l7-7 7 7M5 10v10a1 1 0 001 1h3m10-11l2 2m-2-2v10a1 1 0 01-1 1h-3m-4 0a1 1 0 01-1-1v-4a1 1 0 011-1h2a1 1 0 011 1v4a1 1 0 01-1 1" /> }.into_any()}
                            {view! { <NavLink href="/services" text="Services" icon="M5 12h14M5 12a2 2 0 01-2-2V6a2 2 0 012-2h14a2 2 0 012 2v4a2 2 0 01-2 2M5 12a2 2 0 00-2 2v4a2 2 0 002 2h14a2 2 0 002-2v-4a2 2 0 00-2-2m-2-4h.01M17 16h.01" /> }.into_any()}
                            {view! { <NavLink href="/analytics" text="Analytics" icon="M9 19v-6a2 2 0 00-2-2H5a2 2 0 00-2 2v6a2 2 0 002 2h2a2 2 0 002-2zm0 0V9a2 2 0 012-2h2a2 2 0 012 2v10m-6 0a2 2 0 002 2h2a2 2 0 002-2m0 0V5a2 2 0 012-2h2a2 2 0 012 2v14a2 2 0 01-2 2h-2a2 2 0 01-2-2z" /> }.into_any()}
                            {view! { <NavLink href="/alerts" text="Alerts" icon="M15 17h5l-1.405-1.405A2.032 2.032 0 0118 14.158V11a6.002 6.002 0 00-4-5.659V5a2 2 0 10-4 0v.341C7.67 6.165 6 8.388 6 11v3.159c0 .538-.214 1.055-.595 1.436L4 17h5m6 0v1a3 3 0 11-6 0v-1m6 0H9" /> }.into_any()}
                            {view! { <NavLink href="/dependencies" text="Dependencies" icon="M4 6a2 2 0 012-2h2a2 2 0 012 2v2a2 2 0 01-2 2H6a2 2 0 01-2-2V6zm10 0a2 2 0 012-2h2a2 2 0 012 2v2a2 2 0 01-2 2h-2a2 2 0 01-2-2V6zM4 16a2 2 0 012-2h2a2 2 0 012 2v2a2 2 0 01-2 2H6a2 2 0 01-2-2v-2zm10 0a2 2 0 012-2h2a2 2 0 012 2v2a2 2 0 01-2 2h-2a2 2 0 01-2-2v-2z" /> }.into_any()}
                        </nav>
                    </div>
                    <div class="flex items-center gap-4">
                        <div class="flex items-center gap-2 text-xs">
                            {move || {
                                if sse.is_connected.get() {
                                    view! {
                                        <div class="live-dot"></div>
                                        <span class="text-emerald-400 font-medium">Live</span>
                                    }.into_any()
                                } else {
                                    view! {
                                        <div class="w-2 h-2 rounded-full bg-red-500"></div>
                                        <span class="text-red-400 font-medium">Disconnected</span>
                                    }.into_any()
                                }
                            }}
                        </div>
                        <span class="text-xs text-slate-500 font-mono-num">
                            {move || sse.last_updated.get().format("%H:%M:%S").to_string()}
                        </span>
                        <UserMenu />
                    </div>
                </div>
            </div>
        </header>
    }
}
