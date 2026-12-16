use leptos::prelude::*;

#[component]
pub fn NotFound() -> impl IntoView {
    #[cfg(feature = "ssr")]
    {
        let resp = expect_context::<leptos_axum::ResponseOptions>();
        resp.set_status(axum::http::StatusCode::NOT_FOUND);
    }

    view! {
        <div class="flex flex-col items-center justify-center min-h-[60vh] text-center">
            <div class="text-6xl font-bold text-slate-700 mb-2 font-mono-num">404</div>
            <h1 class="text-xl font-semibold text-slate-300 mb-2">Page not found</h1>
            <p class="text-sm text-slate-500 mb-6">The page you are looking for does not exist.</p>
            <a
                href="/"
                class="inline-flex items-center gap-2 px-4 py-2 text-sm font-medium text-accent bg-accent-subtle rounded-lg hover:bg-accent-muted transition-colors"
            >
                <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                    <path d="M19 12H5M12 19l-7-7 7-7"/>
                </svg>
                "Back to Dashboard"
            </a>
        </div>
    }
}
