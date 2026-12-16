use axum::extract::Request;
use axum::http::StatusCode;
use axum::middleware::Next;
use axum::response::{IntoResponse, Redirect, Response};
use axum_extra::extract::cookie::{Cookie, CookieJar};
use jsonwebtoken::{decode, Algorithm, DecodingKey, Validation};
use std::sync::Arc;

use crate::types::UserInfo;
use super::config::OidcConfig;

/// Cached JWKS keys for token validation.
#[derive(Clone)]
pub struct JwksKeys {
    pub keys: Vec<JwkKey>,
}

#[derive(Clone)]
pub struct JwkKey {
    pub kid: String,
    pub decoding_key: DecodingKey,
    pub algorithm: Algorithm,
}

/// Keycloak JWT claims we care about.
#[derive(Debug, serde::Deserialize)]
struct KeycloakClaims {
    sub: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    preferred_username: Option<String>,
    #[serde(default)]
    email: Option<String>,
    #[allow(dead_code)]
    exp: u64,
}

impl JwksKeys {
    pub async fn fetch(issuer_url: &str) -> anyhow::Result<Self> {
        let jwks_url = format!(
            "{}/protocol/openid-connect/certs",
            issuer_url
        );
        let http_client = reqwest::Client::new();
        let resp_bytes = http_client.get(&jwks_url).send().await?.bytes().await?;
        let resp: serde_json::Value = serde_json::from_slice(&resp_bytes)?;

        let keys = resp["keys"]
            .as_array()
            .ok_or_else(|| anyhow::anyhow!("No keys in JWKS response"))?;

        let mut jwk_keys = Vec::new();
        for key in keys {
            let kty = key["kty"].as_str().unwrap_or("");
            let kid = key["kid"].as_str().unwrap_or("").to_string();
            let alg = key["alg"].as_str().unwrap_or("RS256");

            let algorithm = match alg {
                "RS256" => Algorithm::RS256,
                "RS384" => Algorithm::RS384,
                "RS512" => Algorithm::RS512,
                _ => continue,
            };

            if kty == "RSA" {
                let n = key["n"].as_str().unwrap_or("");
                let e = key["e"].as_str().unwrap_or("");
                if let Ok(decoding_key) = DecodingKey::from_rsa_components(n, e) {
                    jwk_keys.push(JwkKey {
                        kid,
                        decoding_key,
                        algorithm,
                    });
                }
            }
        }

        Ok(Self { keys: jwk_keys })
    }

    fn find_key(&self, kid: &str) -> Option<&JwkKey> {
        self.keys.iter().find(|k| k.kid == kid)
    }

    pub fn validate_token(&self, token: &str, issuer: &str) -> Option<UserInfo> {
        // Decode header to find kid
        let header = match jsonwebtoken::decode_header(token) {
            Ok(h) => h,
            Err(e) => {
                log::warn!("JWT header decode failed: {}", e);
                return None;
            }
        };
        let kid = match header.kid {
            Some(k) => k,
            None => {
                log::warn!("JWT missing kid in header");
                return None;
            }
        };

        let jwk = match self.find_key(&kid) {
            Some(k) => k,
            None => {
                log::warn!("No JWKS key found for kid={}", kid);
                return None;
            }
        };

        let mut validation = Validation::new(jwk.algorithm);
        validation.set_issuer(&[issuer]);
        validation.validate_exp = true;
        validation.validate_aud = false;

        let token_data = match decode::<KeycloakClaims>(token, &jwk.decoding_key, &validation) {
            Ok(d) => d,
            Err(e) => {
                log::warn!("JWT validation failed: {}", e);
                return None;
            }
        };
        let claims = token_data.claims;

        Some(UserInfo {
            sub: claims.sub,
            name: claims.name
                .or(claims.preferred_username)
                .unwrap_or_else(|| "Unknown".to_string()),
            email: claims.email,
        })
    }
}

pub type SharedJwksKeys = Arc<JwksKeys>;

/// Axum middleware function for authentication.
pub async fn auth_middleware(
    jar: CookieJar,
    axum::Extension(jwks): axum::Extension<SharedJwksKeys>,
    axum::Extension(config): axum::Extension<Arc<OidcConfig>>,
    mut request: Request,
    next: Next,
) -> Response {
    let path = request.uri().path().to_string();

    // Skip auth for auth routes and static assets
    if path.starts_with("/auth/")
        || path.starts_with("/pkg/")
        || path.starts_with("/assets/")
    {
        return next.run(request).await;
    }

    let is_api = path.starts_with("/api/");

    // Try to validate access token
    if let Some(access_token) = jar.get("access_token") {
        if let Some(user_info) = jwks.validate_token(access_token.value(), &config.issuer_url) {
            request.extensions_mut().insert(user_info);
            return next.run(request).await;
        }

        // Token invalid/expired — try refresh
        if let Some(refresh_token) = jar.get("refresh_token") {
            match refresh_tokens(&config, refresh_token.value()).await {
                Ok((new_access, new_refresh, new_id_token)) => {
                    if let Some(user_info) = jwks.validate_token(&new_access, &config.issuer_url) {
                        request.extensions_mut().insert(user_info);

                        let mut response = next.run(request).await;

                        // Set updated token cookies on the response
                        let mut jar = CookieJar::new();
                        jar = jar.add(
                            Cookie::build(("access_token", new_access))
                                .path("/")
                                .http_only(true)
                                .same_site(axum_extra::extract::cookie::SameSite::Lax),
                        );
                        if let Some(rt) = new_refresh {
                            jar = jar.add(
                                Cookie::build(("refresh_token", rt))
                                    .path("/")
                                    .http_only(true)
                                    .same_site(axum_extra::extract::cookie::SameSite::Lax),
                            );
                        }
                        if let Some(idt) = new_id_token {
                            jar = jar.add(
                                Cookie::build(("id_token", idt))
                                    .path("/")
                                    .http_only(true)
                                    .same_site(axum_extra::extract::cookie::SameSite::Lax),
                            );
                        }

                        // Merge cookie headers into the response
                        for cookie in jar.iter() {
                            if let Ok(val) = axum::http::HeaderValue::from_str(
                                &cookie.to_string(),
                            ) {
                                response
                                    .headers_mut()
                                    .append(axum::http::header::SET_COOKIE, val);
                            }
                        }

                        return response;
                    }
                }
                Err(e) => {
                    log::warn!("Token refresh failed: {}", e);
                }
            }
        }
    } else if let Some(refresh_token) = jar.get("refresh_token") {
        // No access token but have refresh token — try refresh
        match refresh_tokens(&config, refresh_token.value()).await {
            Ok((new_access, new_refresh, new_id_token)) => {
                if let Some(user_info) = jwks.validate_token(&new_access, &config.issuer_url) {
                    request.extensions_mut().insert(user_info);

                    let mut response = next.run(request).await;

                    let mut jar = CookieJar::new();
                    jar = jar.add(
                        Cookie::build(("access_token", new_access))
                            .path("/")
                            .http_only(true)
                            .same_site(axum_extra::extract::cookie::SameSite::Lax),
                    );
                    if let Some(rt) = new_refresh {
                        jar = jar.add(
                            Cookie::build(("refresh_token", rt))
                                .path("/")
                                .http_only(true)
                                .same_site(axum_extra::extract::cookie::SameSite::Lax),
                        );
                    }
                    if let Some(idt) = new_id_token {
                        jar = jar.add(
                            Cookie::build(("id_token", idt))
                                .path("/")
                                .http_only(true)
                                .same_site(axum_extra::extract::cookie::SameSite::Lax),
                        );
                    }

                    for cookie in jar.iter() {
                        if let Ok(val) =
                            axum::http::HeaderValue::from_str(&cookie.to_string())
                        {
                            response
                                .headers_mut()
                                .append(axum::http::header::SET_COOKIE, val);
                        }
                    }

                    return response;
                }
            }
            Err(e) => {
                log::warn!("Token refresh failed: {}", e);
            }
        }
    }

    // No valid auth — redirect or 401
    if is_api {
        (
            StatusCode::UNAUTHORIZED,
            axum::Json(serde_json::json!({"error": "authentication_required"})),
        )
            .into_response()
    } else {
        let return_to_cookie = Cookie::build(("return_to", path))
            .path("/")
            .http_only(true)
            .max_age(time::Duration::minutes(10))
            .same_site(axum_extra::extract::cookie::SameSite::Lax);
        let jar = CookieJar::new().add(return_to_cookie);
        (jar, Redirect::temporary("/auth/login")).into_response()
    }
}

/// Refresh tokens using Keycloak's token endpoint.
async fn refresh_tokens(
    config: &OidcConfig,
    refresh_token: &str,
) -> anyhow::Result<(String, Option<String>, Option<String>)> {
    let token_url = format!(
        "{}/protocol/openid-connect/token",
        config.issuer_url
    );

    let http_client = reqwest::Client::new();
    let resp = http_client
        .post(&token_url)
        .form(&[
            ("grant_type", "refresh_token"),
            ("client_id", &config.client_id),
            ("client_secret", &config.client_secret),
            ("refresh_token", refresh_token),
        ])
        .send()
        .await?;

    if !resp.status().is_success() {
        let body = resp.text().await.unwrap_or_default();
        anyhow::bail!("Token refresh failed: {}", body);
    }

    let resp_bytes = resp.bytes().await?;
    let body: serde_json::Value = serde_json::from_slice(&resp_bytes)?;
    let access_token = body["access_token"]
        .as_str()
        .ok_or_else(|| anyhow::anyhow!("No access_token in refresh response"))?
        .to_string();
    let new_refresh = body["refresh_token"].as_str().map(|s| s.to_string());
    let new_id_token = body["id_token"].as_str().map(|s| s.to_string());

    Ok((access_token, new_refresh, new_id_token))
}
