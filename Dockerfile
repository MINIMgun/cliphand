# syntax=docker/dockerfile:1
# check=error=true
FROM dhi.io/static:20250419-debian13@sha256:a8b4393a4c9022a9cd165ccb713bb5bb9cd6c847e5e93015c9b37c82cd6ef83c

ARG TARGETARCH
COPY --chmod=0755 dist/linux/${TARGETARCH}/cliphand /usr/local/bin/cliphand
COPY dist/linux/${TARGETARCH}/LICENSE dist/linux/${TARGETARCH}/THIRD-PARTY-LICENSES.md /usr/share/doc/cliphand/

ENTRYPOINT ["/usr/local/bin/cliphand"]
