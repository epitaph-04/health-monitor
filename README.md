# RxMonitor

**RxMonitor** is a real-time infrastructure and application health dashboard built with Rust, Leptos, Axum, and Actix.

It monitors HTTP endpoints and TCP/database-style endpoints, presents live status and dependency health in a browser UI, collects container or Kubernetes resource usage, and retains health and metrics history in compressed Parquet files.

> The repository currently includes an example configuration for the RxConnect environment. Adapt `config.toml` and the runtime environment variables for your deployment.

## Vision

RxMonitor aims to be a low-overhead, self-hosted operations view that makes service health understandable at a glance:

- show whether applications and infrastructure dependencies are healthy;
- distinguish temporary degradation from confirmed failures;
- correlate service availability with CPU and memory usage;
- preserve enough history to investigate incidents and performance trends;
- integrate with existing identity and notification infrastructure;
- remain deployable as a small single-process application.

## What it does today

### Live service monitoring

- Runs HTTP checks and TCP connection checks on configurable intervals.
- Applies a per-service consecutive-failure threshold:
  - the first failures are reported as `Degraded`;
  - the service becomes `Unhealthy` after the configured threshold.
- Supports custom HTTP headers and per-service timeouts.
- Parses ASP.NET Core `/health/ready` JSON responses, including overall status and dependency entries.
- Records the latest status, response time, recent status history, configured dependencies, and live dependency status.

### Browser dashboard

The Leptos UI provides:

- an at-a-glance dashboard with health counts, uptime score, and average latency;
- a filterable service inventory;
- per-service detail pages with response-time and status history;
- analytics for response time, status distribution, group uptime, and service performance;
- a dependency view grouped by application, gateway, proxy, auth, database, messaging, observability, and integration;
- live service and resource alerts with an in-browser alert history.

Updates are delivered to the browser through Server-Sent Events (SSE).

### Resource metrics

The metrics collector supports Docker/Podman and Kubernetes modes:

- Docker mode reads container statistics through the Docker-compatible socket.
- Kubernetes mode queries the Kubernetes Metrics API and pod specifications for CPU and memory limits.
- Container/pod targets are mapped to configured service names using explicit IDs or name matching.
- Browser metrics are refreshed every 30 seconds and resource thresholds generate alerts.

Alert thresholds are currently:

- CPU `>= 85%`: warning;
- CPU `>= 95%`: critical;
- memory `>= 80%` of a known limit: warning;
- memory `>= 90%` of a known limit: critical.

### Historical storage

When storage is enabled, RxMonitor:

- buffers health checks and resource metrics in memory;
- flushes them as Zstandard-compressed Parquet files;
- separates health data under `health/` and metrics under `metrics/`;
- combines buffered and persisted records for API queries;
- removes Parquet files older than the configured retention period;
- supports service and timestamp-range filters.

### Authentication

OIDC authentication can be enabled for a compatible provider such as Keycloak:

- performs authorization-code login;
- validates JWT access tokens against the provider's JWKS endpoint;
- refreshes expired access tokens;
- protects the dashboard and API routes;
- returns `401` JSON for unauthenticated API requests and redirects browser routes to login.

Static assets remain available without authentication.

### Notifications

The configuration model and Webhook actor support JSON webhook delivery for unhealthy and recovered states. The notification wiring should be considered partially implemented: the actor is started, but the health-check-to-webhook transition currently is not connected in `main.rs`.

## Current state

The project is an active Rust application rather than a template. Its primary implementation is complete for local/live operation, but some areas are still evolving:

- browser-generated alerts are the active alerting path;
- persistent alert storage and alert state are not implemented;
- webhook configuration exists, but unhealthy/recovery events are not yet forwarded to the webhook actor;
- metrics support is Docker and Kubernetes oriented; `host` is a documented default in settings but has no collector implementation;
- the checked-in `config.toml` is a deployment example and contains environment-specific names and credentials;
- no end-to-end or unit test suite is present in the repository at this stage;
- history and metrics queries are implemented directly over local Parquet files through DataFusion.

## Architecture

```text
                         Browser
                            |
             HTTP/SSE, JSON APIs, Leptos UI
                            |
                            v
+---------------------------------------------------+
| Axum server                                       |
| - SSR/Hydrated Leptos routes                      |
| - /api/events SSE                                 |
| - /api/history                                    |
| - /api/metrics/current                            |
| - /api/metrics/history                            |
| - optional OIDC login/callback/logout middleware  |
+----------------------------+----------------------+
                             |
                             v
+---------------------------------------------------+
| Actix actor system                                |
|                                                   |
| Orchestrator -> Health-check actors               |
|                       |                           |
|                       v                           |
|             Broadcast actor                       |
|               /              \                     |
|              v                v                    |
|       broadcast channel   Storage actor           |
|         -> browser        -> Parquet files        |
|                                                   |
| Metrics actor -> Docker/Kubernetes API -> Storage  |
| Webhook actor (configuration exists; not wired    |
| to health transitions)                            |
+---------------------------------------------------+
```

### Request and update flow

1. `main.rs` loads configuration and starts the Actix actor system.
2. The orchestrator creates one health-check actor per configured service.
3. Each actor periodically performs an HTTP or TCP check and applies its failure threshold.
4. Updated status is sent to the broadcast actor.
5. The broadcast actor stores it and publishes it to a Tokio broadcast channel.
6. Axum exposes the channel as SSE and sends the current state to new subscribers.
7. The Leptos browser subscribes to SSE, renders live state, and generates status/resource alerts.
8. When storage is enabled, health and metric events are buffered and later flushed to Parquet.

## Project structure

```text
src/
  main.rs                 Axum startup and actor wiring
  lib.rs                  Feature-based server/browser module exports
  app.rs                  Root Leptos application and routes
  api.rs                  SSE and history/metrics HTTP handlers
  sse_provider.rs         Browser SSE state and alert generation
  auth/                   OIDC discovery, login, callback, logout, middleware
  actors/                 Health, orchestrator, broadcast, metrics, storage, webhook
  types/                  Configuration and shared domain types
  views/                  Dashboard, services, details, analytics, alerts, dependencies
  components/             Reusable UI components and Chart.js wrappers
assets/                   Static assets
style/                    Compiled Tailwind/Leptos CSS
tailwind.css             Tailwind source
config.toml              Example deployment configuration
Dockerfile               Cargo Chef, Leptos, Bun, and runtime build
```

## Configuration

RxMonitor reads `config.toml` by default. Set `MONITOR_CONFIG_PATH` to use another TOMl file.

Configuration may also be overridden through environment variables using the `config` crate convention. For example:

```bash
MONITOR_CONFIG_PATH=/etc/monitor/config.toml
MONITOR__STORAGE__ENABLED=true
MONITOR__METRICS__ENABLED=true
```

The main configuration sections are:

| Section | Purpose |
| --- | --- |
| `globalSettings` | Default check interval, timeout, failure threshold, and in-memory history capacity |
| `oidc` | OIDC issuer, client credentials, redirect URIs, and scopes |
| `metrics` | Docker/Kubernetes metrics mode and collection interval |
| `storage` | Parquet path, flush interval, and retention |
| `services` | HTTP/TCP targets, intervals, headers, dependencies, and health JSON parsing |
| `webhooks` | Optional notification endpoint configuration |

Example service entries:

```toml
[[services]]
name = "application-api"
type = "http"
url = "http://application-api:8080/health/ready"
group = "application"
check_interval_seconds = 15
timeout_seconds = 5
parse_health_json = true
depends_on = ["database", "cache"]

[[services]]
name = "postgres"
type = "tcp"
url = "postgres:5432"
group = "database"
check_interval_seconds = 30
timeout_seconds = 5
```

Keep real OIDC secrets and webhook URLs out of source control. Use deployment-specific secret management and mount a restricted configuration file at runtime.

## Running locally

The project uses the Leptos and Rust toolchain:

- Rust nightly-compatible toolchain;
- `cargo-leptos`;
- the WASM target `wasm32-unknown-unknown`;
- Bun for the Tailwind build in containerized development.

Install the expected targets/tools with:

```bash
rustup target add wasm32-unknown-unknown
cargo install cargo-leptos --locked
curl -fsSL https://bun.sh/install | bash
cd <repository>
bun install
```

Start the development server:

```bash
cargo leptos watch
```

The default server address is `http://localhost:3000`.

The current example `config.toml` expects service hostnames such as `main-api`, `postgres`, `redis`, and `keycloak`. For a local run outside that network, replace those URLs with addresses reachable from the monitor process.

## Docker

Build the release image:

```bash
docker build -t rxmonitor .
```

Run it with a deployment-specific configuration and Docker metrics socket:

```bash
docker run --rm \
  -p 3000:3000 \
  -v "$(pwd)/config.toml:/etc/monitor/config.toml:ro" \
  -v /var/run/docker.sock:/docker.sock \
  -v rxmonitor-history:/app/data/history \
  rxmonitor
```

The container listens on `0.0.0.0:3000` and expects configuration at `/etc/monitor/config.toml`.

For Docker metrics, ensure the mounted socket path matches `[metrics.docker].socket`. For Kubernetes metrics, run the monitor with an in-cluster identity that can read pod specs and the `metrics.k8s.io` pod metrics API.

## HTTP API

| Endpoint | Purpose |
| --- | --- |
| `GET /api/events` | SSE stream of live health-check updates |
| `GET /api/history?service=<name>&from=<ms>&to=<ms>` | Health history as JSON |
| `GET /api/metrics/current` | Latest resource metrics |
| `GET /api/metrics/history?service=<name>&from=<ms>&to=<ms>` | Resource metrics history as JSON |

When OIDC is disabled, routes are publicly accessible. When enabled, API requests require a valid access-token cookie.

## User interface routes

| Route | View |
| --- | --- |
| `/` | Operations dashboard |
| `/services` | Service inventory and filtering |
| `/services/:name` | Per-service health, latency, and resource history |
| `/analytics` | Cross-service performance charts |
| `/alerts` | Live in-browser alert history |
| `/dependencies` | Dependency map grouped by infrastructure role |

## Technology

- **Rust 2021**
- **Leptos 0.8** for SSR and hydration
- **Axum 0.8** for HTTP routing and SSE
- **Actix 0.13** for the health-check, metrics, storage, broadcast, and webhook actors
- **Tokio** for async runtime and scheduling
- **DataFusion 53** and **Apache Arrow/Parquet** for history storage and queries
- **Bollard** for Docker-compatible metrics
- **kube-rs** for Kubernetes metrics and pod data
- **OpenID Connect** and `jsonwebtoken` for authentication
- **Tailwind CSS 4** and Chart.js for the dashboard
