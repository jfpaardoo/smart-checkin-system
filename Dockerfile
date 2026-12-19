# ==============================================================================
# Multi-stage Dockerfile for Distribution Academy (Smart Check-in System v2.0)
# Stage 1: Build Preact (Vite) frontend with Node.js 22
# Stage 2: Build Rust (Axum + SQLx + Tokio) backend binary
# Stage 3: Minimal distroless runtime image (non-root)
# ==============================================================================

# STAGE 1: Build Frontend
FROM node:25-alpine AS frontend-builder

WORKDIR /app/frontend

COPY frontend/package*.json ./
RUN npm ci --no-audit --no-fund

COPY frontend ./
RUN npm run build

# STAGE 2: Build Rust Backend Binary
FROM rust:1-bookworm AS backend-builder

WORKDIR /app

COPY backend-rs/Cargo.toml backend-rs/Cargo.lock ./
RUN mkdir -p src && \
    echo "pub fn placeholder() {}" > src/lib.rs && \
    echo "fn main() {}" > src/main.rs && \
    cargo build --release --locked && \
    rm -rf src

COPY backend-rs/src ./src
RUN touch src/lib.rs src/main.rs && \
    cargo build --release --locked --bin smartcheckin-api && \
    strip target/release/smartcheckin-api && \
    mkdir -p /app/uploads/signatures

# STAGE 3: Minimal Distroless Runtime (non-root)
FROM gcr.io/distroless/cc-debian12:nonroot AS runner

WORKDIR /app

COPY --from=backend-builder /app/target/release/smartcheckin-api /usr/local/bin/smartcheckin-api
COPY --from=frontend-builder /app/frontend/build /app/static
COPY --from=backend-builder --chown=65532:65532 /app/uploads /app/uploads

ENV PORT=8080 \
    STATIC_DIR=/app/static \
    APP_UPLOAD_DIR=/app/uploads/signatures \
    ENVIRONMENT=prod \
    RUST_LOG=info

EXPOSE 8080

USER nonroot:nonroot

HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 \
  CMD ["/usr/local/bin/smartcheckin-api", "--healthcheck"]

ENTRYPOINT ["/usr/local/bin/smartcheckin-api"]
