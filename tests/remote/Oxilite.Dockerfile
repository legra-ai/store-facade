FROM rust:1.99.1-bookworm@sha256:e6f2cff35d0f309acf8433b4f05878ed77092602c5065cc81801177da0bb3a9c AS build
RUN cargo install --locked --version '=0.10.0' --root /opt/oxilite oxilite-cli

FROM debian:bookworm-slim@sha256:e67eeead736ff7bbe258ef088bff683635c561b1fcfefad0806c1df4ab49ce0e
COPY --from=build /opt/oxilite/bin/oxilite /usr/local/bin/oxilite
ENTRYPOINT ["oxilite", "serve", "--location", "/tmp/example.db", "--bind", "0.0.0.0:7879"]
