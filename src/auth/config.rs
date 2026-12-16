use openidconnect::{
    ClientId, ClientSecret, IssuerUrl, RedirectUrl,
    core::CoreProviderMetadata,
};
use crate::types::config::configs::OidcSettings;

#[derive(Clone)]
pub struct OidcConfig {
    pub issuer_url: String,
    pub client_id: String,
    pub client_secret: String,
    pub redirect_uri: String,
    pub post_logout_redirect: String,
    pub scopes: Vec<String>,
}

impl From<OidcSettings> for OidcConfig {
    fn from(settings: OidcSettings) -> Self {
        Self {
            issuer_url: settings.issuer_url,
            client_id: settings.client_id,
            client_secret: settings.client_secret,
            redirect_uri: settings.redirect_uri,
            post_logout_redirect: settings.post_logout_redirect,
            scopes: settings.scopes,
        }
    }
}

impl OidcConfig {
    /// Discover OIDC provider and build a configured client.
    pub async fn discover_client(&self) -> anyhow::Result<super::handlers::OidcDiscoveredClient> {
        let issuer_url = IssuerUrl::new(self.issuer_url.clone())?;
        let http_client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .build()?;
        let provider_metadata =
            CoreProviderMetadata::discover_async(issuer_url, &http_client).await?;

        let client = openidconnect::core::CoreClient::from_provider_metadata(
            provider_metadata,
            ClientId::new(self.client_id.clone()),
            Some(ClientSecret::new(self.client_secret.clone())),
        )
        .set_redirect_uri(RedirectUrl::new(self.redirect_uri.clone())?);

        Ok(client)
    }
}
