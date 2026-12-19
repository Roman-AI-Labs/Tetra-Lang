# Tetra PhaseServer 4D — multi-stage build
#
# Stage 1 builds tetra_c, transpiles examples/phaseserver_4d.tetra to Rust,
# and rustc-optimizes the native server binary.
# Stage 2 copies only the binary into a minimal runtime image.
#
# Security:
#   - Server binds 127.0.0.1 inside the process (see generated mv_http_listen).
#   - Prefer: docker run --network host --rm tetra-phaseserver-4d
#     so loopback is shared with the host for localhost tests.
#   - Do NOT publish this image to a public interface.
#   - Experimental demo only — not production, not cryptography.
#
# Build:  docker build -t tetra-phaseserver-4d .
# Run:    docker run --rm --network host tetra-phaseserver-4d

# ── stage 1: compile Tetra → native ─────────────────────────────────────────
FROM rust:1.83-bookworm AS builder
WORKDIR /src

# Compiler crate first (better layer caching when only the .tetra changes).
COPY Cargo.toml Cargo.lock ./
COPY src ./src
RUN cargo build --release --bin tetra_c

# Transpile + rustc the PhaseServer programme.
COPY examples/phaseserver_4d.tetra ./examples/phaseserver_4d.tetra
RUN ./target/release/tetra_c examples/phaseserver_4d.tetra /src/phaseserver_4d.rs \
    && rustc -O --edition 2021 -A unused -o /src/phaseserver_4d /src/phaseserver_4d.rs \
    && test -x /src/phaseserver_4d

# ── stage 2: runtime ────────────────────────────────────────────────────────
FROM debian:bookworm-slim
LABEL org.opencontainers.image.title="Tetra PhaseServer 4D"
LABEL org.opencontainers.image.description="Experimental localhost phase-aware HTTP demo compiled from native Tetra source"
LABEL org.opencontainers.image.source="https://github.com/Roman-AI-Labs/Tetra-Lang"

# No shell extras required; binary is self-contained.
COPY --from=builder /src/phaseserver_4d /usr/local/bin/phaseserver_4d
RUN useradd --system --no-create-home --shell /usr/sbin/nologin tetra \
    && chown tetra:tetra /usr/local/bin/phaseserver_4d

USER tetra
# Documentary expose only — process still binds 127.0.0.1:8741.
EXPOSE 8741
ENTRYPOINT ["/usr/local/bin/phaseserver_4d"]
