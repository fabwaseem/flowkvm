# FlowKVM relay. Build from the repository root:
#   docker build -f apps/relay/Dockerfile -t flowkvm-relay .
#   docker run -d -p 47900:47900 -e FLOWKVM_RELAY_TOKEN=change-me flowkvm-relay
FROM rust:1-slim AS build
WORKDIR /src
COPY . .
RUN cargo build --release -p flowkvm-relay

FROM debian:stable-slim
COPY --from=build /src/target/release/flowkvm-relay /usr/local/bin/flowkvm-relay
EXPOSE 47900
USER nobody
ENTRYPOINT ["flowkvm-relay"]
