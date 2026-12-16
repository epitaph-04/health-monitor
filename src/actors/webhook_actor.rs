#[cfg(feature = "ssr")]
pub mod webhook {
    use actix::prelude::*;
    use log::{info, error};
    use serde::Serialize;
    use crate::types::{WebhookSettings, CheckStatus};

    #[derive(Message, Clone)]
    #[rtype(result = "()")]
    pub struct WebhookAlert {
        pub service_name: String,
        pub status: CheckStatus,
        pub message: String,
        pub is_recovery: bool,
    }

    #[derive(Serialize)]
    struct WebhookPayload {
        service: String,
        status: String,
        message: String,
        is_recovery: bool,
        timestamp: String,
    }

    pub struct WebhookActor {
        configs: Vec<WebhookSettings>,
    }

    impl WebhookActor {
        pub fn new(configs: Vec<WebhookSettings>) -> Self {
            WebhookActor { configs }
        }
    }

    impl Actor for WebhookActor {
        type Context = Context<Self>;

        fn started(&mut self, _ctx: &mut Self::Context) {
            let enabled_count = self.configs.iter().filter(|c| c.enabled).count();
            info!("Webhook actor started with {} enabled webhook(s)", enabled_count);
        }
    }

    impl Handler<WebhookAlert> for WebhookActor {
        type Result = ();

        fn handle(&mut self, msg: WebhookAlert, _ctx: &mut Context<Self>) {
            let payload = WebhookPayload {
                service: msg.service_name.clone(),
                status: msg.status.to_string(),
                message: msg.message.clone(),
                is_recovery: msg.is_recovery,
                timestamp: chrono::Utc::now().to_rfc3339(),
            };

            for config in &self.configs {
                if !config.enabled {
                    continue;
                }
                if msg.is_recovery && !config.on_recovery {
                    continue;
                }
                if !msg.is_recovery && !config.on_unhealthy {
                    continue;
                }

                let url = config.url.clone();
                let method = config.method.clone().unwrap_or_else(|| "POST".to_string());
                let headers: Vec<String> = config.headers.clone();

                match serde_json::to_string(&payload) {
                    Ok(body) => {
                        let url = url.clone();
                        tokio::spawn(async move {
                            let client = match reqwest::ClientBuilder::new()
                                .timeout(std::time::Duration::from_secs(10))
                                .build()
                            {
                                Ok(c) => c,
                                Err(e) => {
                                    error!("Webhook client build error: {}", e);
                                    return;
                                }
                            };

                            let mut request = match method.to_uppercase().as_str() {
                                "POST" => client.post(&url),
                                "PUT" => client.put(&url),
                                _ => client.post(&url),
                            };

                            request = request.header("Content-Type", "application/json");
                            for header in &headers {
                                if let Some((key, value)) = header.split_once(':') {
                                    request = request.header(key.trim(), value.trim());
                                }
                            }

                            match request.body(body).send().await {
                                Ok(resp) => {
                                    info!("Webhook sent to {}: status={}", url, resp.status());
                                }
                                Err(e) => {
                                    error!("Webhook failed for {}: {}", url, e);
                                }
                            }
                        });
                    }
                    Err(e) => {
                        error!("Failed to serialize webhook payload: {}", e);
                    }
                }
            }
        }
    }
}
