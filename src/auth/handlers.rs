use axum::extract::Query;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Redirect};
use axum::Extension;
use axum_extra::extract::cookie::{Cookie, CookieJar, SameSite};
use openidconnect::{
    AuthenticationFlow, AuthorizationCode, CsrfToken, EndpointMaybeSet, EndpointNotSet,
    EndpointSet, Nonce, OAuth2TokenResponse, Scope, TokenResponse,
    core::CoreClient,
};
use std::sync::Arc;

use super::config::OidcConfig;

/// The fully-resolved client type after OIDC discovery + set_redirect_uri.
pub type OidcDiscoveredClient = CoreClient<
    EndpointSet,       // has authorization endpoint
    EndpointNotSet,    // no device authorization endpoint
    EndpointNotSet,    // no introspection endpoint
    EndpointNotSet,    // no revocation endpoint
    EndpointMaybeSet,  // token endpoint (maybe)
    EndpointMaybeSet,  // userinfo endpoint (maybe)
>;

pub type SharedOidcClient = Arc<OidcDiscoveredClient>;
pub type SharedOidcConfig = Arc<OidcConfig>;

pub async fn login_handler(
    jar: CookieJar,
    Extension(client): Extension<SharedOidcClient>,
    Extension(config): Extension<SharedOidcConfig>,
) -> impl IntoResponse {
    let mut auth_request = client.authorize_url(
        AuthenticationFlow::<openidconnect::core::CoreResponseType>::AuthorizationCode,
        CsrfToken::new_random,
        Nonce::new_random,
    );

    for scope in &config.scopes {
        auth_request = auth_request.add_scope(Scope::new(scope.clone()));
    }

    let (auth_url, csrf_token, nonce) = auth_request.url();

    let jar = jar
        .add(
            Cookie::build(("oidc_csrf", csrf_token.secret().to_string()))
                .path("/")
                .http_only(true)
                .same_site(SameSite::Lax),
        )
        .add(
            Cookie::build(("oidc_nonce", nonce.secret().to_string()))
                .path("/")
                .http_only(true)
                .same_site(SameSite::Lax),
        );

    (jar, Redirect::temporary(auth_url.as_str()))
}

#[derive(serde::Deserialize)]
pub struct CallbackParams {
    pub code: String,
    pub state: String,
}

pub async fn callback_handler(
    jar: CookieJar,
    Extension(client): Extension<SharedOidcClient>,
    Query(params): Query<CallbackParams>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    // Verify CSRF state
    let csrf_cookie = jar
        .get("oidc_csrf")
        .ok_or((StatusCode::BAD_REQUEST, "Missing CSRF cookie".to_string()))?;

    if csrf_cookie.value() != params.state {
        return Err((StatusCode::BAD_REQUEST, "CSRF state mismatch".to_string()));
    }

    let nonce_cookie = jar
        .get("oidc_nonce")
        .ok_or((StatusCode::BAD_REQUEST, "Missing nonce cookie".to_string()))?;
    let nonce = Nonce::new(nonce_cookie.value().to_string());

    // Exchange code for tokens
    let http_client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("HTTP client error: {}", e)))?;

    let token_response = client
        .exchange_code(AuthorizationCode::new(params.code))
        .map_err(|_| (StatusCode::INTERNAL_SERVER_ERROR, "Token endpoint not configured".to_string()))?
        .request_async(&http_client)
        .await
        .map_err(|e| {
            log::error!("Token exchange failed: {:?}", e);
            (StatusCode::INTERNAL_SERVER_ERROR, format!("Token exchange failed: {}", e))
        })?;

    // Validate ID token
    let id_token = token_response
        .id_token()
        .ok_or((StatusCode::INTERNAL_SERVER_ERROR, "Missing ID token".to_string()))?;

    let _claims = id_token
        .claims(&client.id_token_verifier(), &nonce)
        .map_err(|e| {
            log::error!("ID token validation failed: {:?}", e);
            (StatusCode::INTERNAL_SERVER_ERROR, format!("ID token validation failed: {}", e))
        })?;

    let access_token = OAuth2TokenResponse::access_token(&token_response).secret().to_string();
    let id_token_str = id_token.to_string();

    // Build response cookies — clear CSRF/nonce, set tokens
    let mut jar = jar
        .remove(Cookie::build("oidc_csrf").path("/"))
        .remove(Cookie::build("oidc_nonce").path("/"));

    jar = jar
        .add(
            Cookie::build(("access_token", access_token))
                .path("/")
                .http_only(true)
                .same_site(SameSite::Lax),
        )
        .add(
            Cookie::build(("id_token", id_token_str))
                .path("/")
                .http_only(true)
                .same_site(SameSite::Lax),
        );

    if let Some(refresh_token) = OAuth2TokenResponse::refresh_token(&token_response) {
        jar = jar.add(
            Cookie::build(("refresh_token", refresh_token.secret().to_string()))
                .path("/")
                .http_only(true)
                .same_site(SameSite::Lax),
        );
    }

    // Redirect to return_to or /
    let redirect_to = jar
        .get("return_to")
        .map(|c| c.value().to_string())
        .unwrap_or_else(|| "/".to_string());

    jar = jar.remove(Cookie::build("return_to").path("/"));

    Ok((jar, Redirect::temporary(&redirect_to)))
}

pub async fn logout_handler(
    jar: CookieJar,
    Extension(config): Extension<SharedOidcConfig>,
) -> impl IntoResponse {
    let id_token = jar.get("id_token").map(|c| c.value().to_string());

    // Clear all auth cookies
    let jar = jar
        .remove(Cookie::build("access_token").path("/"))
        .remove(Cookie::build("id_token").path("/"))
        .remove(Cookie::build("refresh_token").path("/"));

    // Build Keycloak end_session_endpoint URL
    let end_session_url = format!(
        "{}/protocol/openid-connect/logout",
        config.issuer_url
    );

    let mut logout_url = url::Url::parse(&end_session_url).unwrap();
    logout_url
        .query_pairs_mut()
        .append_pair("client_id", &config.client_id)
        .append_pair("post_logout_redirect_uri", &config.post_logout_redirect);

    if let Some(id_token) = id_token {
        logout_url
            .query_pairs_mut()
            .append_pair("id_token_hint", &id_token);
    }

    (jar, Redirect::temporary(logout_url.as_str()))
}
