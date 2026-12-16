#[cfg(feature = "ssr")]
pub mod storage {
    use actix::prelude::*;
    use log::{info, error};
    use std::sync::Arc;
    use std::time::Duration as StdDuration;
    use tokio_stream::wrappers::IntervalStream;
    use tokio_stream::StreamExt;

    use datafusion::arrow::array::{AsArray, Int64Builder, StringBuilder, Float64Builder, UInt64Builder};
    use datafusion::arrow::datatypes::{DataType, Field, Float64Type, Int64Type, Schema, UInt64Type};
    use datafusion::arrow::record_batch::RecordBatch;
    use datafusion::config::TableParquetOptions;
    use datafusion::dataframe::DataFrameWriteOptions;
    use datafusion::prelude::*;

    use crate::actors::HealthCheckInfo;
    use crate::types::{ResourceMetric, StorageSettings};

    // ── Messages ──

    #[derive(Message, Clone)]
    #[rtype(result = "()")]
    pub struct StoreCheckResult(pub HealthCheckInfo);

    #[derive(Message, Clone)]
    #[rtype(result = "()")]
    pub struct StoreMetric(pub ResourceMetric);

    #[derive(Message)]
    #[rtype(result = "()")]
    struct Flush;

    #[derive(Message)]
    #[rtype(result = "()")]
    pub struct Shutdown;

    #[derive(Message)]
    #[rtype(result = "Result<Vec<HistoryRecord>, String>")]
    pub struct QueryHistory {
        pub service_name: Option<String>,
        pub from_ts: i64,
        pub to_ts: i64,
    }

    #[derive(Message)]
    #[rtype(result = "Result<Vec<MetricsRecord>, String>")]
    pub struct QueryMetrics {
        pub service_name: Option<String>,
        pub from_ts: i64,
        pub to_ts: i64,
    }

    // ── Record types ──

    #[derive(Clone, Debug, serde::Serialize)]
    pub struct HistoryRecord {
        pub timestamp: i64,
        pub service_name: String,
        pub service_type: String,
        pub group: String,
        pub status: String,
        pub status_message: String,
        pub response_time_ms: i64,
    }

    #[derive(Clone, Debug, serde::Serialize)]
    pub struct MetricsRecord {
        pub timestamp: i64,
        pub service_name: String,
        pub target_name: String,
        pub cpu_percent: f64,
        pub memory_bytes: u64,
        pub memory_limit_bytes: u64,
    }

    // ── Buffered row types ──

    struct HealthRow {
        timestamp: i64,
        service_name: String,
        service_type: String,
        group: String,
        status: String,
        status_message: String,
        response_time_ms: i64,
        dependencies_json: String,
    }

    struct MetricRow {
        timestamp: i64,
        service_name: String,
        target_name: String,
        cpu_percent: f64,
        memory_bytes: u64,
        memory_limit_bytes: u64,
    }

    // ── Actor ──

    pub struct StorageActor {
        config: StorageSettings,
        health_buffer: Vec<HealthRow>,
        metrics_buffer: Vec<MetricRow>,
        health_schema: Arc<Schema>,
        metrics_schema: Arc<Schema>,
    }

    const MAX_BUFFER_SIZE: usize = 100_000;

    impl StorageActor {
        pub fn new(config: StorageSettings) -> Self {
            let health_schema = Arc::new(Schema::new(vec![
                Field::new("timestamp", DataType::Int64, false),
                Field::new("service_name", DataType::Utf8, false),
                Field::new("service_type", DataType::Utf8, false),
                Field::new("group", DataType::Utf8, false),
                Field::new("status", DataType::Utf8, false),
                Field::new("status_message", DataType::Utf8, false),
                Field::new("response_time_ms", DataType::Int64, false),
                Field::new("dependencies_json", DataType::Utf8, true),
            ]));

            let metrics_schema = Arc::new(Schema::new(vec![
                Field::new("timestamp", DataType::Int64, false),
                Field::new("service_name", DataType::Utf8, false),
                Field::new("target_name", DataType::Utf8, false),
                Field::new("cpu_percent", DataType::Float64, false),
                Field::new("memory_bytes", DataType::UInt64, false),
                Field::new("memory_limit_bytes", DataType::UInt64, false),
            ]));

            StorageActor {
                config,
                health_buffer: Vec::with_capacity(1024),
                metrics_buffer: Vec::with_capacity(256),
                health_schema,
                metrics_schema,
            }
        }
    }

    // ── Batch building ──

    fn build_health_batch(buffer: &[HealthRow], schema: &Arc<Schema>) -> Option<RecordBatch> {
        if buffer.is_empty() { return None; }

        let n = buffer.len();
        let mut ts = Int64Builder::with_capacity(n);
        let mut name = StringBuilder::with_capacity(n, n * 20);
        let mut stype = StringBuilder::with_capacity(n, n * 5);
        let mut group = StringBuilder::with_capacity(n, n * 15);
        let mut status = StringBuilder::with_capacity(n, n * 10);
        let mut msg = StringBuilder::with_capacity(n, n * 50);
        let mut rt = Int64Builder::with_capacity(n);
        let mut deps = StringBuilder::with_capacity(n, n * 100);

        for row in buffer {
            ts.append_value(row.timestamp);
            name.append_value(&row.service_name);
            stype.append_value(&row.service_type);
            group.append_value(&row.group);
            status.append_value(&row.status);
            msg.append_value(&row.status_message);
            rt.append_value(row.response_time_ms);
            deps.append_value(&row.dependencies_json);
        }

        RecordBatch::try_new(schema.clone(), vec![
            Arc::new(ts.finish()), Arc::new(name.finish()), Arc::new(stype.finish()),
            Arc::new(group.finish()), Arc::new(status.finish()), Arc::new(msg.finish()),
            Arc::new(rt.finish()), Arc::new(deps.finish()),
        ]).ok()
    }

    fn build_metrics_batch(buffer: &[MetricRow], schema: &Arc<Schema>) -> Option<RecordBatch> {
        if buffer.is_empty() { return None; }

        let n = buffer.len();
        let mut ts = Int64Builder::with_capacity(n);
        let mut sname = StringBuilder::with_capacity(n, n * 20);
        let mut tname = StringBuilder::with_capacity(n, n * 20);
        let mut cpu = Float64Builder::with_capacity(n);
        let mut mem = UInt64Builder::with_capacity(n);
        let mut mem_limit = UInt64Builder::with_capacity(n);

        for row in buffer {
            ts.append_value(row.timestamp);
            sname.append_value(&row.service_name);
            tname.append_value(&row.target_name);
            cpu.append_value(row.cpu_percent);
            mem.append_value(row.memory_bytes);
            mem_limit.append_value(row.memory_limit_bytes);
        }

        RecordBatch::try_new(schema.clone(), vec![
            Arc::new(ts.finish()), Arc::new(sname.finish()), Arc::new(tname.finish()),
            Arc::new(cpu.finish()), Arc::new(mem.finish()), Arc::new(mem_limit.finish()),
        ]).ok()
    }

    // ── Async parquet I/O ──

    async fn write_parquet_async(batch: RecordBatch, dir_path: &str) -> bool {
        if let Err(e) = tokio::fs::create_dir_all(dir_path).await {
            error!("Failed to create dir {}: {}", dir_path, e);
            return false;
        }

        let ctx = SessionContext::new();
        let df = match ctx.read_batch(batch) {
            Ok(df) => df,
            Err(e) => { error!("Read batch error: {}", e); return false; }
        };

        let mut parquet_opts = TableParquetOptions::default();
        parquet_opts.global.compression = Some("zstd(4)".to_string());

        match df.write_parquet(dir_path, DataFrameWriteOptions::new(), Some(parquet_opts)).await {
            Ok(_) => true,
            Err(e) => { error!("Parquet write error: {}", e); false }
        }
    }

    async fn cleanup_old_files_async(base_path: &str, retention_days: u32) {
        let max_age = StdDuration::from_secs(retention_days as u64 * 86400);

        for subdir in &["health", "metrics"] {
            let dir = format!("{}/{}", base_path, subdir);
            let mut entries = match tokio::fs::read_dir(&dir).await {
                Ok(e) => e,
                Err(_) => continue,
            };
            while let Ok(Some(entry)) = entries.next_entry().await {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) != Some("parquet") {
                    continue;
                }
                let age = match entry.metadata().await.ok().and_then(|m| m.modified().ok()) {
                    Some(modified) => modified.elapsed().unwrap_or_default(),
                    None => continue,
                };
                if age > max_age {
                    info!("Cleanup: removing {}/{}", subdir, path.file_name().unwrap_or_default().to_string_lossy());
                    let _ = tokio::fs::remove_file(&path).await;
                }
            }
        }
    }

    fn str_val(col: &dyn datafusion::arrow::array::Array, i: usize) -> String {
        match col.data_type() {
            DataType::Utf8 => col.as_string::<i32>().value(i).to_string(),
            DataType::LargeUtf8 => col.as_string::<i64>().value(i).to_string(),
            DataType::Utf8View => col.as_string_view().value(i).to_string(),
            other => panic!("unexpected string column type: {:?}", other),
        }
    }

    // ── DataFusion queries ──

    async fn query_health_parquet(
        base_path: &str, service_name: Option<&str>, from_ts: i64, to_ts: i64,
    ) -> Result<Vec<HistoryRecord>, String> {
        let health_path = format!("{}/health", base_path);
        if !std::path::Path::new(&health_path).exists() { return Ok(Vec::new()); }

        let has_files = std::fs::read_dir(&health_path)
            .map(|rd| rd.flatten().any(|f| f.path().extension().and_then(|e| e.to_str()) == Some("parquet")))
            .unwrap_or(false);
        if !has_files { return Ok(Vec::new()); }

        let ctx = SessionContext::new();
        ctx.register_parquet("checks", &format!("{}/", health_path), Default::default()).await
            .map_err(|e| format!("Register health parquet: {}", e))?;

        let mut df = ctx.table("checks").await.map_err(|e| e.to_string())?
            .filter(col("timestamp").gt_eq(lit(from_ts)).and(col("timestamp").lt_eq(lit(to_ts))))
            .map_err(|e| e.to_string())?;

        if let Some(name) = service_name {
            df = df.filter(col("service_name").eq(lit(name))).map_err(|e| e.to_string())?;
        }

        let df = df.select_columns(&["timestamp", "service_name", "service_type", "group", "status", "status_message", "response_time_ms"])
            .map_err(|e| e.to_string())?
            .sort(vec![col("timestamp").sort(true, false)])
            .map_err(|e| e.to_string())?;

        let batches = df.collect().await.map_err(|e| e.to_string())?;
        let mut records = Vec::new();
        for batch in &batches {
            for i in 0..batch.num_rows() {
                records.push(HistoryRecord {
                    timestamp: batch.column(0).as_primitive::<Int64Type>().value(i),
                    service_name: str_val(batch.column(1).as_ref(), i),
                    service_type: str_val(batch.column(2).as_ref(), i),
                    group: str_val(batch.column(3).as_ref(), i),
                    status: str_val(batch.column(4).as_ref(), i),
                    status_message: str_val(batch.column(5).as_ref(), i),
                    response_time_ms: batch.column(6).as_primitive::<Int64Type>().value(i),
                });
            }
        }
        Ok(records)
    }

    async fn query_metrics_parquet(
        base_path: &str, service_name: Option<&str>, from_ts: i64, to_ts: i64,
    ) -> Result<Vec<MetricsRecord>, String> {
        let metrics_path = format!("{}/metrics", base_path);
        if !std::path::Path::new(&metrics_path).exists() { return Ok(Vec::new()); }

        let has_files = std::fs::read_dir(&metrics_path)
            .map(|rd| rd.flatten().any(|f| f.path().extension().and_then(|e| e.to_str()) == Some("parquet")))
            .unwrap_or(false);
        if !has_files { return Ok(Vec::new()); }

        let ctx = SessionContext::new();
        ctx.register_parquet("metrics", &format!("{}/", metrics_path), Default::default()).await
            .map_err(|e| format!("Register metrics parquet: {}", e))?;

        let mut df = ctx.table("metrics").await.map_err(|e| e.to_string())?
            .filter(col("timestamp").gt_eq(lit(from_ts)).and(col("timestamp").lt_eq(lit(to_ts))))
            .map_err(|e| e.to_string())?;

        if let Some(name) = service_name {
            df = df.filter(col("service_name").eq(lit(name))).map_err(|e| e.to_string())?;
        }

        let df = df.sort(vec![col("timestamp").sort(true, false)]).map_err(|e| e.to_string())?;
        let batches = df.collect().await.map_err(|e| e.to_string())?;

        let mut records = Vec::new();
        for batch in &batches {
            for i in 0..batch.num_rows() {
                records.push(MetricsRecord {
                    timestamp: batch.column(0).as_primitive::<Int64Type>().value(i),
                    service_name: str_val(batch.column(1).as_ref(), i),
                    target_name: str_val(batch.column(2).as_ref(), i),
                    cpu_percent: batch.column(3).as_primitive::<Float64Type>().value(i),
                    memory_bytes: batch.column(4).as_primitive::<UInt64Type>().value(i),
                    memory_limit_bytes: batch.column(5).as_primitive::<UInt64Type>().value(i),
                });
            }
        }
        Ok(records)
    }

    // ── Actor impls ──

    impl Actor for StorageActor {
        type Context = Context<Self>;

        fn started(&mut self, ctx: &mut Self::Context) {
            info!(
                "Storage actor started: path={}, flush={}s, retention={}d",
                self.config.path, self.config.flush_interval_seconds, self.config.retention_days
            );
            let _ = std::fs::create_dir_all(format!("{}/health", self.config.path));
            let _ = std::fs::create_dir_all(format!("{}/metrics", self.config.path));

            let stream = IntervalStream::new(
                tokio::time::interval(StdDuration::from_secs(self.config.flush_interval_seconds))
            ).map(|_| Flush);
            ctx.add_stream(stream);
        }
    }

    impl Handler<Shutdown> for StorageActor {
        type Result = ResponseActFuture<Self, ()>;

        fn handle(&mut self, _msg: Shutdown, _ctx: &mut Context<Self>) -> Self::Result {
            info!("Storage actor shutting down — flushing {} health + {} metrics rows",
                self.health_buffer.len(), self.metrics_buffer.len());

            let health_buf = std::mem::take(&mut self.health_buffer);
            let metrics_buf = std::mem::take(&mut self.metrics_buffer);
            let health_schema = self.health_schema.clone();
            let metrics_schema = self.metrics_schema.clone();
            let path = self.config.path.clone();

            Box::pin(async move {
                if let Some(batch) = build_health_batch(&health_buf, &health_schema) {
                    let n = health_buf.len();
                    let dir = format!("{}/health", path);
                    if write_parquet_async(batch, &dir).await {
                        info!("Shutdown health flush: wrote {} rows", n);
                    }
                }
                if let Some(batch) = build_metrics_batch(&metrics_buf, &metrics_schema) {
                    let n = metrics_buf.len();
                    let dir = format!("{}/metrics", path);
                    if write_parquet_async(batch, &dir).await {
                        info!("Shutdown metrics flush: wrote {} rows", n);
                    }
                }
            }.into_actor(self)
            .map(|_, _, ctx| ctx.stop()))
        }
    }

    impl StreamHandler<Flush> for StorageActor {
        fn handle(&mut self, _msg: Flush, ctx: &mut Context<Self>) {
            let health_buf = std::mem::take(&mut self.health_buffer);
            let metrics_buf = std::mem::take(&mut self.metrics_buffer);
            let health_schema = self.health_schema.clone();
            let metrics_schema = self.metrics_schema.clone();
            let path = self.config.path.clone();
            let retention = self.config.retention_days;

            ctx.spawn(async move {
                if let Some(batch) = build_health_batch(&health_buf, &health_schema) {
                    let n = health_buf.len();
                    let dir = format!("{}/health", path);
                    if write_parquet_async(batch, &dir).await {
                        info!("Health flush: wrote {} rows", n);
                    }
                }
                if let Some(batch) = build_metrics_batch(&metrics_buf, &metrics_schema) {
                    let n = metrics_buf.len();
                    let dir = format!("{}/metrics", path);
                    if write_parquet_async(batch, &dir).await {
                        info!("Metrics flush: wrote {} rows", n);
                    }
                }
                cleanup_old_files_async(&path, retention).await;
            }.into_actor(self));
        }
    }

    impl Handler<StoreCheckResult> for StorageActor {
        type Result = ();

        fn handle(&mut self, msg: StoreCheckResult, _ctx: &mut Context<Self>) {
            let info = msg.0;
            if self.health_buffer.len() >= MAX_BUFFER_SIZE {
                let drop = self.health_buffer.len() - (MAX_BUFFER_SIZE / 2);
                self.health_buffer.drain(..drop);
                log::warn!("Health buffer overflow: dropped {} oldest rows", drop);
            }
            self.health_buffer.push(HealthRow {
                timestamp: info.latest_status.timestamp.timestamp_millis(),
                service_name: info.name,
                service_type: info.service_type.to_string(),
                group: info.group.unwrap_or_default(),
                status: info.latest_status.status.to_string(),
                status_message: info.latest_status.status_message,
                response_time_ms: info.latest_status.response_time as i64,
                dependencies_json: serde_json::to_string(&info.dependencies).unwrap_or_default(),
            });
        }
    }

    impl Handler<StoreMetric> for StorageActor {
        type Result = ();

        fn handle(&mut self, msg: StoreMetric, _ctx: &mut Context<Self>) {
            if self.metrics_buffer.len() >= MAX_BUFFER_SIZE {
                let drop = self.metrics_buffer.len() - (MAX_BUFFER_SIZE / 2);
                self.metrics_buffer.drain(..drop);
                log::warn!("Metrics buffer overflow: dropped {} oldest rows", drop);
            }
            let m = msg.0;
            self.metrics_buffer.push(MetricRow {
                timestamp: m.timestamp,
                service_name: m.service_name,
                target_name: m.target_name,
                cpu_percent: m.cpu_percent,
                memory_bytes: m.memory_bytes,
                memory_limit_bytes: m.memory_limit_bytes,
            });
        }
    }

    impl Handler<QueryHistory> for StorageActor {
        type Result = ResponseFuture<Result<Vec<HistoryRecord>, String>>;

        fn handle(&mut self, msg: QueryHistory, _ctx: &mut Context<Self>) -> Self::Result {
            let path = self.config.path.clone();
            let in_memory: Vec<HistoryRecord> = self.health_buffer.iter()
                .filter(|r| {
                    r.timestamp >= msg.from_ts && r.timestamp <= msg.to_ts
                        && msg.service_name.as_ref().map_or(true, |n| r.service_name == *n)
                })
                .map(|r| HistoryRecord {
                    timestamp: r.timestamp, service_name: r.service_name.clone(),
                    service_type: r.service_type.clone(), group: r.group.clone(),
                    status: r.status.clone(), status_message: r.status_message.clone(),
                    response_time_ms: r.response_time_ms,
                })
                .collect();

            Box::pin(async move {
                let mut records = query_health_parquet(&path, msg.service_name.as_deref(), msg.from_ts, msg.to_ts)
                    .await.unwrap_or_else(|e| { log::warn!("Health parquet query: {}", e); Vec::new() });
                records.extend(in_memory);
                records.sort_by_key(|r| r.timestamp);
                Ok(records)
            })
        }
    }

    impl Handler<QueryMetrics> for StorageActor {
        type Result = ResponseFuture<Result<Vec<MetricsRecord>, String>>;

        fn handle(&mut self, msg: QueryMetrics, _ctx: &mut Context<Self>) -> Self::Result {
            let path = self.config.path.clone();
            let in_memory: Vec<MetricsRecord> = self.metrics_buffer.iter()
                .filter(|r| {
                    r.timestamp >= msg.from_ts && r.timestamp <= msg.to_ts
                        && msg.service_name.as_ref().map_or(true, |n| r.service_name == *n)
                })
                .map(|r| MetricsRecord {
                    timestamp: r.timestamp, service_name: r.service_name.clone(),
                    target_name: r.target_name.clone(), cpu_percent: r.cpu_percent,
                    memory_bytes: r.memory_bytes, memory_limit_bytes: r.memory_limit_bytes,
                })
                .collect();

            Box::pin(async move {
                let mut records = query_metrics_parquet(&path, msg.service_name.as_deref(), msg.from_ts, msg.to_ts)
                    .await.unwrap_or_else(|e| { log::warn!("Metrics parquet query: {}", e); Vec::new() });
                records.extend(in_memory);
                records.sort_by_key(|r| r.timestamp);
                Ok(records)
            })
        }
    }
}
