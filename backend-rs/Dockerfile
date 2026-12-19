# Stage 1: Build release binary with cargo
FROM rust:1-bookworm AS builder

WORKDIR /app

COPY Cargo.toml Cargo.lock ./
RUN mkdir -p src && \
    echo "pub fn placeholder() {}" > src/lib.rs && \
    echo "fn main() {}" > src/main.rs && \
    cargo build --release --locked && \
    rm -rf src

COPY src ./src
RUN touch src/lib.rs src/main.rs && \
    cargo build --release --locked --bin smartcheckin-api && \
    strip target/release/smartcheckin-api

# Stage 2: Minimal distroless runtime image (non-root)
FROM gcr.io/distroless/cc-debian12:nonroot

WORKDIR /app
COPY --from=builder /app/target/release/smartcheckin-api /usr/local/bin/smartcheckin-api

ENV PORT=8081 \
    RUST_LOG=info

EXPOSE 8081

USER nonroot:nonroot

HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 \
  CMD ["/usr/local/bin/smartcheckin-api", "--healthcheck"]

ENTRYPOINT ["/usr/local/bin/smartcheckin-api"]
