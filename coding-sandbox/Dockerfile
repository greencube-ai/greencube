FROM rust:1.97.1-bookworm@sha256:77fac8b98f9f46062bb680b6d25d5bcaabfc400143952ebc572e924bcbedc3fa AS rust-toolchain

FROM node:22-bookworm-slim@sha256:6c74791e557ce11fc957704f6d4fe134a7bc8d6f5ca4403205b2966bd488f6b3

ARG GREENCUBE_SANDBOX_CONTENT
LABEL com.greencube.coding-sandbox.schema="2" \
      com.greencube.coding-sandbox.content="${GREENCUBE_SANDBOX_CONTENT}"

RUN apt-get update \
    && apt-get install -y --no-install-recommends \
        build-essential \
        ca-certificates \
        python3 \
        python3-pytest \
    && npm install --global pnpm@10.13.1 yarn@1.22.22 bun@1.2.18 \
    && rm -rf /var/lib/apt/lists/* /root/.cache /root/.npm

COPY --from=rust-toolchain /usr/local/cargo /usr/local/cargo
COPY --from=rust-toolchain /usr/local/rustup /usr/local/rustup
ENV PATH="/usr/local/cargo/bin:${PATH}" \
    RUSTUP_HOME="/usr/local/rustup"

COPY runner.rs /tmp/runner.rs
RUN rustc --edition=2021 -C opt-level=2 -C strip=symbols \
        /tmp/runner.rs -o /usr/local/bin/greencube-coding-sandbox \
    && chmod 0755 /usr/local/bin/greencube-coding-sandbox \
    && rm /tmp/runner.rs

USER 65532:65532
WORKDIR /work
ENTRYPOINT ["/usr/local/bin/greencube-coding-sandbox"]
