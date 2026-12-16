#Stage 1: Setup
FROM rust:1.94-bookworm AS setup
WORKDIR /app
RUN rustup target add wasm32-unknown-unknown
RUN curl -L --proto '=https' --tlsv1.2 -sSf https://raw.githubusercontent.com/cargo-bins/cargo-binstall/main/install-from-binstall-release.sh | bash
RUN cargo binstall cargo-chef
RUN cargo binstall cargo-leptos --no-confirm
RUN curl -fsSL https://bun.sh/install | bash
ENV PATH="/root/.bun/bin:${PATH}"

FROM setup AS planner
COPY . .
RUN cargo chef prepare --recipe-path recipe.json

# Stage 2: Build
FROM setup AS builder
COPY --from=planner /app/recipe.json recipe.json
RUN cargo chef cook --release --bin=rxmonitor --no-default-features --features=ssr --recipe-path recipe.json
RUN cargo chef cook --profile=wasm-release --target=wasm32-unknown-unknown --no-default-features --features=hydrate --target wasm32-unknown-unknown --recipe-path recipe.json
COPY . .
RUN bun install
RUN bunx @tailwindcss/cli -i tailwind.css -o style/main.css
RUN cargo leptos build --release

# Stage 3: Runtime
FROM debian:bookworm-slim
RUN apt-get update && \
    apt-get install -y --no-install-recommends ca-certificates && \
    rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY --from=builder /app/target/release/rxmonitor ./rxmonitor
COPY --from=builder /app/target/site ./target/site
ENV LEPTOS_SITE_ADDR="0.0.0.0:3000"
ENV LEPTOS_SITE_ROOT="target/site"
ENV RUST_LOG="info"
ENV MONITOR_CONFIG_PATH="/etc/monitor/config.toml"
EXPOSE 3000
CMD ["./rxmonitor"]