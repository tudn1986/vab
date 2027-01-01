FROM rust:1.100.0-slim-bookworm@sha256:bb875b0f8ce726053e259034848c471840e96bfe591fd52556178ae9a05e6126 AS build
WORKDIR /src
RUN apt-get update && apt-get install -y --no-install-recommends pkg-config ca-certificates && rm -rf /var/lib/apt/lists/*
COPY . .
RUN cargo build --release --locked -p vab-server -p vab-cli

FROM debian:bookworm-slim@sha256:8fc23199a66929a35c183c2592c022cd5a99f07fd512fc0e1b9cee4b7329fe2c
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl && rm -rf /var/lib/apt/lists/* \
    && useradd --system --uid 10001 --home-dir /vab vab && mkdir -p /vab && chown vab /vab
COPY --from=build /src/target/release/vab /usr/local/bin/vab
COPY --from=build /src/target/release/vab-cli /usr/local/bin/vab-cli
USER vab
VOLUME /vab
EXPOSE 8080
HEALTHCHECK --interval=30s --timeout=5s --start-period=20s --retries=3 CMD curl -fsS http://127.0.0.1:8080/api/v1/health | grep -q '"status":"ok"' || exit 1
ENTRYPOINT ["vab", "--root", "/vab", "--no-browser", "--bind", "0.0.0.0", "--port", "8080", "--allow-host", "localhost:8080", "--allow-host", "127.0.0.1:8080"]
