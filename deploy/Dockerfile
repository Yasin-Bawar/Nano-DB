# NANO central server. Build from the repository root:
#   docker build -f deploy/Dockerfile -t nano-server .
FROM rust:1-bookworm AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
# The desktop crate is not needed on the server; drop it from the workspace.
RUN sed -i '/apps\/desktop\/src-tauri/d' Cargo.toml \
 && cargo build --release -p nano-server

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/* \
 && useradd --system --uid 10001 nano
COPY --from=build /src/target/release/nano-server /usr/local/bin/nano-server
USER nano
ENV NANO_BIND=0.0.0.0:8080
EXPOSE 8080
ENTRYPOINT ["/usr/local/bin/nano-server"]
CMD ["serve"]
