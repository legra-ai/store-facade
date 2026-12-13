# store-facade

The embedded runtime and standalone service of
[store-facade](https://github.com/legra-ai/store-facade). Callers address a
logical store only by its Store IRI and hold a small RDF description of it:
its slug, its labels and its capabilities. The technology behind a store
stays hidden.

The library opens the configured operator bindings of one backend
implementation and provides description lookup and streaming queries by
Store IRI, plus mountable HTTP routes for Turtle store descriptions and
SPARQL queries.

- The default `store-facade` executable serves read-only SPARQL 1.1 queries
  against remote endpoints through
  [`store-facade-sparql-http`](https://crates.io/crates/store-facade-sparql-http),
  with an in-memory engine for the built-in Store Catalog.
- The `embedded-oxigraph` feature builds `store-facade-with-oxigraph`, a
  query and description service over in-process Oxigraph stores through
  [`store-facade-oxigraph`](https://crates.io/crates/store-facade-oxigraph).

```sh
cargo install store-facade
store-facade stores.toml
```

See the [remote SPARQL setup guide](https://github.com/legra-ai/store-facade/blob/main/docs/remote-sparql.md)
for the configuration file.
