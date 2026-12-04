# Build from the repo root:  docker build -f server/ingest/Dockerfile -t uplink-ingest .
FROM rust:1-slim AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates crates
COPY server server
# The CLI pulls in TLS and process crates the server doesn't need; build only the server.
RUN cargo build --release -p uplink-ingest

FROM debian:stable-slim
RUN useradd --system --home /data uplink && mkdir -p /data && chown uplink /data
COPY --from=build /src/target/release/uplink-ingest /usr/local/bin/uplink-ingest
USER uplink
ENV UPLINK_INGEST_BIND=0.0.0.0:8787 \
    UPLINK_INGEST_DATA=/data \
    UPLINK_INGEST_PLUGINS=uplink-test
VOLUME /data
EXPOSE 8787
CMD ["uplink-ingest"]
