# syntax=docker/dockerfile:1.7

# =============================================================================
# Stage 1: Build Svelte + Vite Frontend
# =============================================================================
FROM node:22-bookworm-slim AS frontend-builder

WORKDIR /build/frontend

COPY frontend/package.json frontend/package-lock.json ./
RUN npm ci

COPY frontend/ ./
RUN npm run build

# =============================================================================
# Stage 2: Build Rust Workspace (bellwether-server)
# =============================================================================
FROM rust:1-bookworm AS backend-builder

RUN apt-get update && apt-get install -y --no-install-recommends \
    pkg-config \
    libssl-dev \
    ca-certificates \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /build/backend

COPY backend/Cargo.toml backend/Cargo.lock ./
COPY backend/crates/bellwether-data ./crates/bellwether-data
COPY backend/crates/bellwether-server ./crates/bellwether-server
RUN cargo build --release --bin bellwether-server --locked

# =============================================================================
# Stage 3: Minimal Production Runtime
# =============================================================================
FROM debian:bookworm-slim AS runtime

RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates \
    libssl3 \
    curl \
    tzdata \
    && rm -rf /var/lib/apt/lists/* \
    && groupadd --system --gid 10001 bellwether \
    && useradd --system --uid 10001 --gid bellwether --home-dir /app --shell /usr/sbin/nologin bellwether \
    && mkdir -p /app/static /data \
    && chown -R bellwether:bellwether /app /data

COPY --from=backend-builder /build/backend/target/release/bellwether-server /usr/local/bin/bellwether-server
COPY --from=frontend-builder /build/frontend/dist /app/static

ENV PORT=8080 \
    DATABASE_URL="sqlite:///data/bellwether.db?mode=rwc" \
    STATIC_DIR="/app/static" \
    SEC_USER_AGENT="BellwetherResearch/0.1 (research@bellwether.local)" \
    NEWS_REFRESH_HOURS=24 \
    RUST_LOG="info,bellwether_server=info,bellwether_data=info"

VOLUME ["/data"]
EXPOSE 8080

USER bellwether
WORKDIR /app

HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 \
    CMD curl -fsS "http://127.0.0.1:${PORT:-8080}/api/health" || exit 1

ENTRYPOINT ["/usr/local/bin/bellwether-server"]
