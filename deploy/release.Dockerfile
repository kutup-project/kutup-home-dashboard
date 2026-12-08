# The published images, made from the files scripts/build-dist.sh left in dist/<arch>/ for each
# architecture (no compiling here, so every platform builds in seconds):
#
#   docker buildx build -f deploy/release.Dockerfile --platform linux/amd64,linux/arm64 .
#
# The same layout as the Dockerfile at the top of the repository, which builds from source:
# distroless, unprivileged (65532), /etc/kutup-home/config.toml, /var/lib/kutup-home.

FROM --platform=$BUILDPLATFORM alpine:3 AS dirs
RUN install -d -m 700 -o 65532 -g 65532 /out/var/lib/kutup-home

FROM gcr.io/distroless/static-debian13:nonroot
ARG TARGETARCH
COPY --from=dirs --chown=65532:65532 --chmod=700 /out/var/lib/kutup-home /var/lib/kutup-home
COPY --chmod=755 dist/${TARGETARCH}/kutup-home /usr/local/bin/kutup-home
COPY dist/${TARGETARCH}/web /usr/local/share/kutup-home/web
COPY dist/${TARGETARCH}/config.example.toml dist/${TARGETARCH}/LICENSE /usr/share/doc/kutup-home/
COPY dist/${TARGETARCH}/THIRD-PARTY-LICENSES /usr/share/doc/kutup-home/THIRD-PARTY-LICENSES.txt
USER 65532:65532
VOLUME /var/lib/kutup-home
EXPOSE 8080
ENTRYPOINT ["/usr/local/bin/kutup-home"]
CMD ["/etc/kutup-home/config.toml"]
