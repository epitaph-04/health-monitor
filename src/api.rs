pub mod server_api {
    use std::convert::Infallible;
    use std::sync::Arc;
    use actix::Addr;
    use axum::extract::Query;
    use axum::response::sse::{Event, KeepAlive, Sse};
    use axum::response::{IntoResponse, Json};
    use axum::http::StatusCode;
    use tokio::sync::broadcast;
    use tokio_stream::wrappers::BroadcastStream;
    use futures_util::{stream, StreamExt};
    use crate::actors::{CheckStatus, HealthCheckInfo, OrchestratorActor};
    use crate::actors::{StorageActor, QueryHistory, QueryMetrics};
    use crate::actors::{MetricsActor, GetCurrentMetrics};

    #[cfg(feature = "ssr")]
    #[derive(Clone)]
    pub struct AppState {
        pub sender: broadcast::Sender<HealthCheckInfo>,
        pub actor: Addr<OrchestratorActor>,
        pub storage: Option<Addr<StorageActor>>,
        pub metrics: Option<Addr<MetricsActor>>,
    }

    pub async fn sse_handler(
        _req: axum::extract::Request,
        app_state: Arc<AppState>,
    ) -> impl IntoResponse {
        let receiver = app_state.sender.subscribe();

        let mut initial_data = vec![];
        if let Ok(Ok(resp)) = app_state.actor.send(CheckStatus).await {
            initial_data = resp.into_iter().map(|s| {
                match serde_json::to_string(&s) {
                    Ok(json) => Ok::<_, Infallible>(Event::default().event("sse").data(json)),
                    Err(_) => Ok(Event::default().event("error").data("serialization error")),
                }
            }).collect();
        }

        let broadcast_stream = BroadcastStream::new(receiver)
            .map(|event_result| {
                match event_result {
                    Ok(server_event) => {
                        match serde_json::to_string(&server_event) {
                            Ok(json) => Ok::<_, Infallible>(Event::default().event("sse").data(json)),
                            Err(_) => Ok(Event::default().event("error").data("serialization error")),
                        }
                    }
                    Err(tokio_stream::wrappers::errors::BroadcastStreamRecvError::Lagged(n)) => {
                        log::warn!("SSE client lagged by {} messages", n);
                        Ok(Event::default().event("error").data(format!("lagged {}", n)))
                    }
                }
            });

        let combined = stream::iter(initial_data).chain(broadcast_stream);
        Sse::new(combined).keep_alive(KeepAlive::default())
    }

    #[derive(serde::Deserialize)]
    pub struct HistoryQuery {
        service: Option<String>,
        from: Option<i64>,
        to: Option<i64>,
    }

    pub async fn history_handler(
        Query(query): Query<HistoryQuery>,
        app_state: Arc<AppState>,
    ) -> impl IntoResponse {
        let Some(ref storage) = app_state.storage else {
            return (StatusCode::SERVICE_UNAVAILABLE, Json(serde_json::json!({"error": "Storage not enabled"}))).into_response();
        };

        let now = chrono::Utc::now().timestamp_millis();
        let from = query.from.unwrap_or(now - 86_400_000);
        let to = query.to.unwrap_or(now);

        match storage.send(QueryHistory {
            service_name: query.service,
            from_ts: from,
            to_ts: to,
        }).await {
            Ok(Ok(records)) => Json(records).into_response(),
            Ok(Err(e)) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({"error": e}))).into_response(),
            Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({"error": format!("Mailbox: {}", e)}))).into_response(),
        }
    }

    pub async fn metrics_handler(
        _req: axum::extract::Request,
        app_state: Arc<AppState>,
    ) -> impl IntoResponse {
        let Some(ref metrics) = app_state.metrics else {
            return (StatusCode::SERVICE_UNAVAILABLE, Json(serde_json::json!({"error": "Metrics not enabled"}))).into_response();
        };

        match metrics.send(GetCurrentMetrics).await {
            Ok(records) => Json(records).into_response(),
            Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({"error": format!("Mailbox: {}", e)}))).into_response(),
        }
    }

    #[derive(serde::Deserialize)]
    pub struct MetricsHistoryQuery {
        service: Option<String>,
        from: Option<i64>,
        to: Option<i64>,
    }

    pub async fn metrics_history_handler(
        Query(query): Query<MetricsHistoryQuery>,
        app_state: Arc<AppState>,
    ) -> impl IntoResponse {
        let Some(ref storage) = app_state.storage else {
            return (StatusCode::SERVICE_UNAVAILABLE, Json(serde_json::json!({"error": "Storage not enabled"}))).into_response();
        };

        let now = chrono::Utc::now().timestamp_millis();
        let from = query.from.unwrap_or(now - 86_400_000);
        let to = query.to.unwrap_or(now);

        match storage.send(QueryMetrics {
            service_name: query.service,
            from_ts: from,
            to_ts: to,
        }).await {
            Ok(Ok(records)) => Json(records).into_response(),
            Ok(Err(e)) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({"error": e}))).into_response(),
            Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({"error": format!("Mailbox: {}", e)}))).into_response(),
        }
    }
}
