use leptos::prelude::*;
use crate::types::UserInfo;

#[server(BeginLogout)]
pub async fn begin_logout() -> Result<(), ServerFnError> {
    use axum::Extension;
    use leptos_axum::extract;

    let Extension(config) = extract::<Extension<crate::auth::handlers::SharedOidcConfig>>().await?;

    // Read id_token from cookie for the logout hint
    let headers: axum::http::HeaderMap = extract().await?;
    let id_token = headers
        .get_all(axum::http::header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|s| s.split(';'))
        .find_map(|cookie| {
            let cookie = cookie.trim();
            cookie.strip_prefix("id_token=").map(|v| v.to_string())
        });

    // Clear auth cookies
    let response_options = expect_context::<leptos_axum::ResponseOptions>();
    for name in &["access_token", "id_token", "refresh_token"] {
        response_options.append_header(
            axum::http::header::SET_COOKIE,
            axum::http::HeaderValue::from_str(&format!(
                "{}=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0",
                name
            )).unwrap(),
        );
    }

    // Build Keycloak end_session_endpoint URL
    let end_session_url = format!(
        "{}/protocol/openid-connect/logout",
        config.issuer_url
    );

    let mut logout_url = url::Url::parse(&end_session_url)
        .map_err(|e| ServerFnError::new(format!("Invalid logout URL: {}", e)))?;
    logout_url
        .query_pairs_mut()
        .append_pair("client_id", &config.client_id)
        .append_pair("post_logout_redirect_uri", &config.post_logout_redirect);

    if let Some(id_token) = id_token {
        logout_url
            .query_pairs_mut()
            .append_pair("id_token_hint", &id_token);
    }

    leptos_axum::redirect(logout_url.as_str());
    Ok(())
}

#[component]
pub fn UserMenu() -> impl IntoView {
    let user = use_context::<Resource<Result<Option<UserInfo>, ServerFnError>>>();
    let logout_action = ServerAction::<BeginLogout>::new();

    view! {
        {move || {
            let Some(user_resource) = user else {
                return view! {}.into_any();
            };
            match user_resource.get() {
                Some(Ok(Some(info))) => view! {
                    <div class="flex items-center gap-3">
                        <div class="flex items-center gap-2">
                            <div class="w-6 h-6 rounded-full bg-accent-subtle flex items-center justify-center">
                                <span class="text-xs font-medium text-accent">
                                    {info.name.chars().next().unwrap_or('U').to_uppercase().to_string()}
                                </span>
                            </div>
                            <span class="text-xs text-slate-300">{info.name.clone()}</span>
                        </div>
                        <ActionForm action=logout_action>
                            <button
                                type="submit"
                                title="Logout"
                                class="text-slate-500 hover:text-slate-300 transition-colors cursor-pointer"
                            >
                                <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                                    <path d="M9 21H5a2 2 0 01-2-2V5a2 2 0 012-2h4"/>
                                    <polyline points="16 17 21 12 16 7"/>
                                    <line x1="21" y1="12" x2="9" y2="12"/>
                                </svg>
                            </button>
                        </ActionForm>
                    </div>
                }.into_any(),
                _ => view! {}.into_any(),
            }
        }}
    }
}
