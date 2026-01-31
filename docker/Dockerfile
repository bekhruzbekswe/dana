FROM rust:1.93-bookworm AS builder

WORKDIR /opt/dana
COPY Cargo.toml Cargo.lock ./
COPY src ./src
COPY migrations ./migrations
COPY templates ./templates

RUN cargo build --release

FROM debian:bookworm-slim

RUN apt-get update \
    && apt-get install -y --no-install-recommends \
        ca-certificates \
        curl \
        git \
        nginx \
        nodejs \
        npm \
        sudo \
        sqlite3 \
        procps \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /opt/dana
COPY --from=builder /opt/dana/target/release/danad /usr/local/bin/danad
COPY templates /opt/dana/templates
COPY docker/entrypoint.sh /usr/local/bin/entrypoint.sh
COPY docker/systemctl /usr/local/bin/systemctl
COPY docker/journalctl /usr/local/bin/journalctl

RUN chmod +x /usr/local/bin/entrypoint.sh /usr/local/bin/systemctl /usr/local/bin/journalctl \
    && mkdir -p /etc/nginx/conf.d/dana /etc/dana /var/log/dana /run/dana

ENV PATH="/usr/local/bin:${PATH}"
ENV DANAD_CONFIG=/etc/dana/danad.toml

EXPOSE 8080 80

ENTRYPOINT ["/usr/local/bin/entrypoint.sh"]
