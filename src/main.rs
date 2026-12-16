#[cfg(feature = "ssr")]
#[tokio::main]
async fn main() -> std::io::Result<()> {
    use actix::Actor;
    use axum::Router;
    use leptos::config::get_configuration;
    use leptos_axum::{generate_route_list, LeptosRoutes};
    use tower_http::compression::CompressionLayer;
    use tower_http::services::ServeDir;
    use rxmonitor::actors::*;
    use rxmonitor::api::server_api;
    use rxmonitor::app::App;
    use rxmonitor::types::config::configs::ServiceConfiguration;
    use std::sync::Arc;
    use tokio::sync::broadcast;

    env_logger::init_from_env(env_logger::Env::new().default_filter_or("info"));

    let config_path = std::env::var("MONITOR_CONFIG_PATH")
        .unwrap_or_else(|_| "config.toml".to_string());

    let conf = get_configuration(None).unwrap();
    let addr = conf.leptos_options.site_addr;
    let leptos_options = conf.leptos_options.clone();

    let config = ServiceConfiguration::load_from_file(&config_path)
        .map_err(|e| std::io::Error::other(format!("{:?}", e)))?;

    // Start actix system on a dedicated thread for actors
    let (actor_tx, actor_rx) = tokio::sync::oneshot::channel();
    let config_clone = config.clone();

    std::thread::spawn(move || {
        let sys = actix_rt::System::new();
        sys.block_on(async {
            let (sender, _) = broadcast::channel::<HealthCheckInfo>(100);
            let orchestrator_addr = OrchestratorActor::default().start();

            let storage_actor = if config_clone.storage.enabled {
                let actor = StorageActor::new(config_clone.storage.clone()).start();
                log::info!("Storage actor started: path={}", config_clone.storage.path);
                Some(actor)
            } else {
                None
            };

            let broadcast_actor = BroadcastActor::new(sender.clone(), storage_actor.clone()).start();

            let metrics_actor = if config_clone.metrics.enabled {
                let service_names: Vec<String> = config_clone.services.iter().map(|s| s.name.clone()).collect();
                let id_map: std::collections::HashMap<String, String> = config_clone.services.iter()
                    .filter_map(|s| s.id.as_ref().map(|id| (id.clone(), s.name.clone())))
                    .collect();
                let actor = MetricsActor::new(config_clone.metrics.clone(), service_names, id_map, storage_actor.clone()).start();
                log::info!("Metrics actor started: mode={}", config_clone.metrics.mode);
                Some(actor)
            } else {
                None
            };

            if !config_clone.webhooks.is_empty() {
                let _webhook = WebhookActor::new(config_clone.webhooks.clone()).start();
                log::info!("Webhook actor started with {} webhook(s)", config_clone.webhooks.len());
            }

            log::info!("Loading {} services", config_clone.services.len());

            for service in &config_clone.services {
                let interval = service.check_interval_seconds
                    .map(|v| v as u64)
                    .unwrap_or(config_clone.global.check_interval_seconds);
                let timeout = service.timeout_seconds
                    .unwrap_or(config_clone.global.timeout_seconds);
                let capacity = config_clone.global.history_capacity;
                let failure_threshold = service.failure_threshold
                    .unwrap_or(config_clone.global.failure_threshold);

                let actor_addr = HttpHealthCheckActor::new(
                    service.name.clone(),
                    service.url.clone(),
                    service.service_type.clone(),
                    interval,
                    timeout,
                    capacity,
                    failure_threshold,
                    broadcast_actor.clone(),
                    service.group.clone(),
                    service.depends_on.clone(),
                    service.headers.clone(),
                    service.parse_health_json,
                ).start();
                orchestrator_addr.do_send(RegisterActor(actor_addr));
            }

            let storage_for_shutdown = storage_actor.clone();

            let app_state = server_api::AppState {
                sender: sender.clone(),
                actor: orchestrator_addr,
                storage: storage_actor,
                metrics: metrics_actor,
            };

            let _ = actor_tx.send(app_state);

            // Keep actix system running until ctrl-c
            tokio::signal::ctrl_c().await.ok();

            // Gracefully flush storage before shutdown
            if let Some(storage) = storage_for_shutdown {
                use rxmonitor::actors::Shutdown;
                let _ = storage.send(Shutdown).await;
            }
        });
    });

    let app_state = actor_rx.await
        .map_err(|_| std::io::Error::other("Failed to receive actor state"))?;

    let app_state = Arc::new(app_state);

    // Build axum router
    let site_root = leptos_options.site_root.clone().to_string();

    let oidc_enabled = config.oidc.enabled;

    let leptos_shell = {
        let leptos_options = leptos_options.clone();
        move || {
            use leptos::prelude::*;
            use leptos_meta::MetaTags;
            view! {
                <!DOCTYPE html>
                <html lang="en">
                    <head>
                        <meta charset="utf-8" />
                        <meta name="viewport" content="width=device-width, initial-scale=1" />
                        <HydrationScripts options=leptos_options.clone() />
                        <script src="https://cdn.jsdelivr.net/npm/chart.js@4.4.7/dist/chart.umd.min.js"></script>
                        <MetaTags />
                    </head>
                    <body>
                        <App />
                    </body>
                </html>
            }
        }
    };

    let api_routes = Router::new()
        .route("/api/events", axum::routing::get({
            let state = app_state.clone();
            move |req| server_api::sse_handler(req, state)
        }))
        .route("/api/history", axum::routing::get({
            let state = app_state.clone();
            move |req| server_api::history_handler(req, state)
        }))
        .route("/api/metrics/current", axum::routing::get({
            let state = app_state.clone();
            move |req| server_api::metrics_handler(req, state)
        }))
        .route("/api/metrics/history", axum::routing::get({
            let state = app_state.clone();
            move |req| server_api::metrics_history_handler(req, state)
        }));

    let app = if oidc_enabled {
        use axum::middleware;
        use rxmonitor::auth::{OidcConfig, JwksKeys, auth_middleware};
        use rxmonitor::auth::handlers::{login_handler, callback_handler, logout_handler};

        let oidc_config = OidcConfig::from(config.oidc.clone());
        log::info!("OIDC enabled: issuer={}", oidc_config.issuer_url);

        let oidc_client = oidc_config.discover_client().await
            .map_err(|e| std::io::Error::other(format!("OIDC discovery failed: {:?}", e)))?;
        log::info!("OIDC discovery completed successfully");

        let jwks_keys = JwksKeys::fetch(&oidc_config.issuer_url).await
            .map_err(|e| std::io::Error::other(format!("JWKS fetch failed: {:?}", e)))?;
        log::info!("JWKS keys loaded: {} key(s)", jwks_keys.keys.len());

        let shared_client = Arc::new(oidc_client);
        let shared_config = Arc::new(oidc_config);
        let shared_jwks = Arc::new(jwks_keys);

        let auth_routes = Router::new()
            .route("/auth/login", axum::routing::get(login_handler))
            .route("/auth/callback", axum::routing::get(callback_handler))
            .route("/auth/logout", axum::routing::get(logout_handler))
            .layer(axum::Extension(shared_client.clone()))
            .layer(axum::Extension(shared_config.clone()));

        let protected_routes = api_routes
            .leptos_routes(&leptos_options, generate_route_list(App), leptos_shell)
            .layer(middleware::from_fn(auth_middleware))
            .layer(axum::Extension(shared_jwks))
            .layer(axum::Extension(shared_config))
            .layer(axum::Extension(shared_client));

        Router::new()
            .merge(auth_routes)
            .nest_service("/pkg", ServeDir::new(format!("{site_root}/pkg")))
            .nest_service("/assets", ServeDir::new(&site_root))
            .merge(protected_routes)
            .layer(CompressionLayer::new())
            .with_state(leptos_options)
    } else {
        log::info!("OIDC disabled (OIDC_ENABLED=false)");

        api_routes
            .nest_service("/pkg", ServeDir::new(format!("{site_root}/pkg")))
            .nest_service("/assets", ServeDir::new(&site_root))
            .leptos_routes(&leptos_options, generate_route_list(App), leptos_shell)
            .layer(CompressionLayer::new())
            .with_state(leptos_options)
    };

    log::info!("listening on http://{}", &addr);

    let listener = tokio::net::TcpListener::bind(&addr).await?;
    axum::serve(listener, app.into_make_service()).await?;

    Ok(())
}

#[cfg(not(any(feature = "ssr", feature = "csr")))]
pub fn main() {}

#[cfg(all(not(feature = "ssr"), feature = "csr"))]
pub fn main() {
    use rxmonitor::app::*;
    use log::Level;

    console_error_panic_hook::set_once();
    _ = console_log::init_with_level(Level::Debug);

    leptos::mount_to_body(App);
}
