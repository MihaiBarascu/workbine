FROM node:22-bookworm-slim AS frontend

WORKDIR /app
COPY package.json package-lock.json ./
RUN npm ci
COPY resources ./resources
COPY public ./public
COPY tsconfig.json vite.config.ts ./
RUN npm run build && npm prune --omit=dev

FROM rust:1.100-bookworm AS builder

RUN apt-get update \
    && apt-get install -y --no-install-recommends pkg-config libssl-dev libsqlite3-dev \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /app
COPY Cargo.toml Cargo.lock build.rs rustfmt.toml ./
COPY .cargo ./.cargo
COPY src ./src
COPY database ./database
COPY resources/views ./resources/views
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    --mount=type=cache,target=/root/.cargo/build \
    --mount=type=cache,target=/app/target \
    CARGO_BUILD_JOBS=$(nproc) cargo build --release --bin workbine \
    && cp /app/target/release/workbine /usr/local/bin/workbine

FROM debian:bookworm-slim AS runtime

RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl libssl3 supervisor \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /app
COPY --from=builder /usr/local/bin/workbine /usr/local/bin/workbine
COPY --from=frontend /usr/local/bin/node /usr/local/bin/node
COPY --from=frontend /app/public ./public
COPY --from=frontend /app/bootstrap/ssr ./bootstrap/ssr
COPY --from=frontend /app/node_modules ./node_modules
COPY --from=frontend /app/package.json ./package.json
COPY resources/views ./resources/views
COPY docker/supervisord.conf /etc/supervisor/conf.d/workbine.conf
COPY docker/entrypoint.sh /usr/local/bin/workbine-entrypoint
RUN chmod +x /usr/local/bin/workbine-entrypoint \
    && mkdir -p /app/storage/app/public /app/storage/logs

ENV APP_PORT=80
ENV INERTIA_SSR=true

# Set last so a new release revision does not invalidate the dependency and build layers.
ARG WORKBINE_REVISION=
ENV WORKBINE_REVISION=${WORKBINE_REVISION}

EXPOSE 80

HEALTHCHECK --interval=30s --timeout=5s --start-period=20s --retries=3 \
    CMD curl -fsS http://127.0.0.1/up && curl -fsS http://127.0.0.1:13714/health || exit 1

ENTRYPOINT ["workbine-entrypoint"]
CMD ["supervisord", "-n", "-c", "/etc/supervisor/conf.d/workbine.conf"]
