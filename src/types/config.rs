#[cfg(feature = "ssr")]
pub mod configs {
    use anyhow::Result;
    use serde::{Deserialize, Serialize};
    use crate::types::ServiceType;

    #[derive(Clone, Debug, Serialize, Deserialize)]
    pub struct GlobalSettings {
        #[serde(default = "default_check_interval")]
        pub check_interval_seconds: u64,
        #[serde(default = "default_timeout")]
        pub timeout_seconds: u64,
        #[serde(default = "default_failure_threshold")]
        pub failure_threshold: u32,
        #[serde(default = "default_history_capacity")]
        pub history_capacity: u64,
    }

    fn default_check_interval() -> u64 { 30 }
    fn default_timeout() -> u64 { 5 }
    fn default_failure_threshold() -> u32 { 3 }
    fn default_history_capacity() -> u64 { 100 }

    impl Default for GlobalSettings {
        fn default() -> Self {
            Self {
                check_interval_seconds: default_check_interval(),
                timeout_seconds: default_timeout(),
                failure_threshold: default_failure_threshold(),
                history_capacity: default_history_capacity(),
            }
        }
    }

    #[derive(Clone, Debug, Serialize, Deserialize)]
    pub struct ServiceSettings {
        pub name: String,
        pub url: String,
        #[serde(default)]
        pub group: Option<String>,
        pub check_interval_seconds: Option<u16>,
        pub timeout_seconds: Option<u64>,
        pub response_code: Option<u64>,
        #[serde(rename = "type")]
        pub service_type: ServiceType,
        #[serde(default)]
        pub headers: Vec<String>,
        #[serde(default)]
        pub depends_on: Vec<String>,
        pub failure_threshold: Option<u32>,
        #[serde(default)]
        pub parse_health_json: bool,
        #[serde(default)]
        pub id: Option<String>,
    }

    #[derive(Clone, Debug, Serialize, Deserialize, Default)]
    pub struct WebhookSettings {
        #[serde(default)]
        pub enabled: bool,
        #[serde(default)]
        pub url: String,
        #[serde(default)]
        pub method: Option<String>,
        #[serde(default)]
        pub headers: Vec<String>,
        #[serde(default)]
        pub on_unhealthy: bool,
        #[serde(default)]
        pub on_recovery: bool,
    }

    #[derive(Clone, Debug, Serialize, Deserialize)]
    pub struct StorageSettings {
        #[serde(default = "default_storage_enabled")]
        pub enabled: bool,
        #[serde(default = "default_storage_path")]
        pub path: String,
        #[serde(default = "default_flush_interval")]
        pub flush_interval_seconds: u64,
        #[serde(default = "default_retention_days")]
        pub retention_days: u32,
    }

    fn default_storage_enabled() -> bool { true }
    fn default_storage_path() -> String { "./data/history".to_string() }
    fn default_flush_interval() -> u64 { 3600 }
    fn default_retention_days() -> u32 { 7 }

    impl Default for StorageSettings {
        fn default() -> Self {
            Self {
                enabled: default_storage_enabled(),
                path: default_storage_path(),
                flush_interval_seconds: default_flush_interval(),
                retention_days: default_retention_days(),
            }
        }
    }

    #[derive(Clone, Debug, Serialize, Deserialize)]
    pub struct DockerMetricsSettings {
        #[serde(default = "default_docker_socket")]
        pub socket: String,
    }
    fn default_docker_socket() -> String { "unix:///var/run/docker.sock".to_string() }
    impl Default for DockerMetricsSettings {
        fn default() -> Self { Self { socket: default_docker_socket() } }
    }

    #[derive(Clone, Debug, Serialize, Deserialize)]
    pub struct KubernetesMetricsSettings {
        #[serde(default = "default_k8s_namespace")]
        pub namespace: String,
    }
    fn default_k8s_namespace() -> String { "rxconnect".to_string() }
    impl Default for KubernetesMetricsSettings {
        fn default() -> Self { Self { namespace: default_k8s_namespace() } }
    }

    #[derive(Clone, Debug, Serialize, Deserialize)]
    pub struct MetricsSettings {
        #[serde(default)]
        pub enabled: bool,
        #[serde(default = "default_metrics_mode")]
        pub mode: String,
        #[serde(default = "default_metrics_interval")]
        pub collection_interval_seconds: u64,
        #[serde(default)]
        pub docker: DockerMetricsSettings,
        #[serde(default)]
        pub kubernetes: KubernetesMetricsSettings,
    }
    fn default_metrics_mode() -> String { "host".to_string() }
    fn default_metrics_interval() -> u64 { 30 }
    impl Default for MetricsSettings {
        fn default() -> Self {
            Self {
                enabled: false,
                mode: default_metrics_mode(),
                collection_interval_seconds: default_metrics_interval(),
                docker: DockerMetricsSettings::default(),
                kubernetes: KubernetesMetricsSettings::default(),
            }
        }
    }

    #[derive(Clone, Debug, Serialize, Deserialize)]
    pub struct OidcSettings {
        #[serde(default = "default_oidc_enabled")]
        pub enabled: bool,
        #[serde(default)]
        pub issuer_url: String,
        #[serde(default)]
        pub client_id: String,
        #[serde(default)]
        pub client_secret: String,
        #[serde(default)]
        pub redirect_uri: String,
        #[serde(default = "default_post_logout_redirect")]
        pub post_logout_redirect: String,
        #[serde(default = "default_oidc_scopes")]
        pub scopes: Vec<String>,
    }

    fn default_oidc_enabled() -> bool { false }
    fn default_post_logout_redirect() -> String { "/".to_string() }
    fn default_oidc_scopes() -> Vec<String> {
        vec!["openid".to_string(), "profile".to_string(), "email".to_string(), "offline_access".to_string()]
    }

    impl Default for OidcSettings {
        fn default() -> Self {
            Self {
                enabled: default_oidc_enabled(),
                issuer_url: String::new(),
                client_id: String::new(),
                client_secret: String::new(),
                redirect_uri: String::new(),
                post_logout_redirect: default_post_logout_redirect(),
                scopes: default_oidc_scopes(),
            }
        }
    }

    #[derive(Clone, Debug, Serialize, Deserialize)]
    pub struct ServiceConfiguration {
        #[serde(rename = "globalsettings")]
        pub global: GlobalSettings,
        #[serde(rename = "services")]
        pub services: Vec<ServiceSettings>,
        #[serde(default)]
        pub webhooks: Vec<WebhookSettings>,
        #[serde(default)]
        pub storage: StorageSettings,
        #[serde(default)]
        pub metrics: MetricsSettings,
        #[serde(default)]
        pub oidc: OidcSettings,
    }

    impl ServiceConfiguration {
        pub fn load_from_file(path: &str) -> Result<Self> {
            let config = config::Config::builder()
                .add_source(config::File::with_name(path))
                .add_source(
                    config::Environment::with_prefix("MONITOR")
                        .separator("__")
                        .try_parsing(true),
                )
                .build()?;
            Ok(config.try_deserialize()?)
        }
    }
}
