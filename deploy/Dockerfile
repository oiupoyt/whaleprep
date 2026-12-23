# Build from the repo root:  docker build -f deploy/Dockerfile -t whaleprep .
# Run, with bank.db already in /srv/whaleprep and that folder writable by user 10001:
#   docker run -p 127.0.0.1:8222:8080 -v /srv/whaleprep:/data --env-file whaleprep.env whaleprep
# static/qimg is not in git. Put it in place before building, or mount it at /app/static/qimg.
FROM rust:1-slim-bookworm AS build
RUN apt-get update && apt-get install -y --no-install-recommends cmake make && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY Cargo.toml Cargo.lock build.rs ./
COPY src ./src
COPY templates ./templates
COPY migrations ./migrations
RUN cargo build --release --locked

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl && rm -rf /var/lib/apt/lists/* \
    && useradd -u 10001 app
WORKDIR /app
COPY --from=build /app/target/release/whaleprep ./
COPY static ./static
USER app
VOLUME /data
ENV WHALEPREP_ADDR=0.0.0.0:8080 WHALEPREP_DB=/data/app.db WHALEPREP_BANK=/data/bank.db WHALEPREP_STATIC=/app/static
EXPOSE 8080
HEALTHCHECK --interval=30s --timeout=5s --start-period=10s CMD curl -fsS http://127.0.0.1:8080/healthz || exit 1
CMD ["./whaleprep"]
