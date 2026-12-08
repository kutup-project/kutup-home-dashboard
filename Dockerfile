# Builds kutup-home and its frontend from source into the same image as the published one
# (ghcr.io/kutup-project/kutup-home-dashboard, made by deploy/release.Dockerfile):
#
#   docker build -t kutup-home .
#
# distroless, unprivileged (65532); the configuration is mounted at /etc/kutup-home/config.toml,
# the database (the check history) lives in the volume /var/lib/kutup-home.

FROM node:22-alpine AS web
WORKDIR /src/web
COPY web/ ./
RUN npm install -g pnpm@12 >/dev/null 2>&1 && pnpm install --frozen-lockfile --store-dir /tmp/pnpm-store && pnpm build

FROM rust:1-alpine AS home
RUN apk add --no-cache musl-dev
WORKDIR /src
COPY . .
RUN cargo build --release --locked && cp target/release/kutup-home /kutup-home

FROM alpine:3 AS dirs
RUN install -d -m 700 -o 65532 -g 65532 /out/var/lib/kutup-home

FROM gcr.io/distroless/static-debian13:nonroot
COPY --from=dirs --chown=65532:65532 --chmod=700 /out/var/lib/kutup-home /var/lib/kutup-home
COPY --from=home /kutup-home /usr/local/bin/kutup-home
COPY --from=web /src/web/dist /usr/local/share/kutup-home/web
COPY config.example.toml LICENSE web/public/THIRD-PARTY-LICENSES.txt /usr/share/doc/kutup-home/
USER 65532:65532
VOLUME /var/lib/kutup-home
EXPOSE 8080
ENTRYPOINT ["/usr/local/bin/kutup-home"]
CMD ["/etc/kutup-home/config.toml"]
