# ---- Build stage ----
FROM rust:1-slim AS builder
WORKDIR /app

COPY Cargo.toml Cargo.lock* ./
COPY migrations ./migrations
COPY src ./src

RUN cargo build --release

# ---- Runtime stage ----
FROM debian:bookworm-slim
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /app
COPY --from=builder /app/target/release/smsbank /usr/local/bin/smsbank

ENV DATABASE_URL=sqlite:///data/smsbank.db?mode=rwc
ENV BIND_ADDR=0.0.0.0:8080

EXPOSE 8080
VOLUME ["/data"]

CMD ["smsbank", "serve"]
