# Multi-arch Redcode reverse-tunnel worker image (linux/arm64 for Raspberry Pi + linux/amd64 for x86 build nodes).
# Build from the repository root after building Linux binaries, or pass REDCODE_VERSION to install from npm.
FROM oven/bun:1-debian AS runtime

ARG REDCODE_VERSION=latest
ENV DEBIAN_FRONTEND=noninteractive

RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates \
    curl \
    git \
    openssh-client \
    ripgrep \
    && rm -rf /var/lib/apt/lists/*

RUN bun install --global "@reddb-io/redcode@${REDCODE_VERSION}" \
    && ln -sf /root/.bun/bin/redcode /usr/local/bin/redcode \
    && chmod a+rx /root /root/.bun /root/.bun/bin || true

RUN useradd --uid 1000 --create-home --shell /bin/bash worker \
    && mkdir -p /workspace /var/lib/redcode /home/worker/.red \
    && chown -R 1000:1000 /workspace /var/lib/redcode /home/worker

USER 1000:1000
WORKDIR /workspace

ENV HOME=/home/worker \
    XDG_DATA_HOME=/var/lib/redcode/data \
    XDG_STATE_HOME=/var/lib/redcode/state \
    XDG_CONFIG_HOME=/var/lib/redcode/config \
    XDG_CACHE_HOME=/var/lib/redcode/cache \
    GIT_TERMINAL_PROMPT=0 \
    REDCODE_AUTO_WORKTREE=0

EXPOSE 8081

ENTRYPOINT ["redcode"]
CMD ["workers", "connect", "--standalone", "--directory", "/workspace", "--token-file", "/var/lib/redcode/worker-token.json", "--health-port", "8081"]
