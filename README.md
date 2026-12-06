# store-facade

[![CI](https://github.com/legra-ai/store-facade/actions/workflows/ci.yml/badge.svg)](https://github.com/legra-ai/store-facade/actions/workflows/ci.yml)

An open-source Rust facade over query stores. Callers address a logical store
only by its Store IRI and hold a small RDF description of it: its slug, its
labels and its capabilities. The technology behind a store stays hidden.

| Crate | Purpose |
| ----- | ------- |
| [`store-facade`](crates/store-facade/src/lib.rs) | Embedded runtime for describing and querying configured logical stores (not yet published) |
| [`store-facade-model`](crates/store-facade-model) | Store identity, RDF store descriptions, the capability vocabulary, operator bindings and the streaming query contract |
| [`store-facade-oxigraph`](crates/store-facade-oxigraph) | A binding over embedded Oxigraph, in memory or on disk (not yet published) |
| [`store-facade-contract`](crates/store-facade-contract) | The capability contract suite every binding runs (development crate) |

Only `store-facade-model` is published for now: the shared release pipeline
publishes one crate per repository, so the runtime and Oxigraph binding stay
`publish = false` until it publishes several crates in dependency order.

The default `store-facade` library omits the embedded database engine. Enable
`embedded-oxigraph` to build `store-facade-with-oxigraph`, the local
description service with an in-process Oxigraph store. The `store-facade`
executable is planned for deployments backed by remote SPARQL endpoints.

Start with the [Store Facade background](docs/background/overview.md) for the
architecture and planned service capabilities.

See [decision 0001](docs/decisions/0001-store-facade-scope-and-naming.md) for
the scope and the naming ruling.
