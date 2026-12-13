# store-facade

[![CI](https://github.com/legra-ai/store-facade/actions/workflows/ci.yml/badge.svg)](https://github.com/legra-ai/store-facade/actions/workflows/ci.yml)

An open-source Rust facade over query stores. Callers address a logical store
only by its Store IRI and hold a small RDF description of it: its slug, its
labels and its capabilities. The technology behind a store stays hidden.

| Crate | Purpose |
| ----- | ------- |
| [`store-facade`](crates/store-facade) | Embedded runtime and service for describing and querying configured logical stores |
| [`store-facade-model`](crates/store-facade-model) | Store identity, RDF store descriptions, the capability vocabulary, operator bindings and the streaming query contract |
| [`store-facade-sparql-http`](crates/store-facade-sparql-http) | A binding for remote SPARQL 1.1 query endpoints |
| [`store-facade-oxigraph`](crates/store-facade-oxigraph) | A binding over embedded Oxigraph, in memory or on disk |
| [`store-facade-contract`](crates/store-facade-contract) | The capability contract suite every binding runs from its tests, published for bindings in other repositories |

Every crate is published to crates.io at the same version, in dependency
order, by each release.

The default `store-facade` executable queries remote SPARQL endpoints and embeds an in-memory
engine for the built-in Store Catalog. Enable `embedded-oxigraph` to build
`store-facade-with-oxigraph`, the local SPARQL query and description service
over in-process Oxigraph stores.

Use the [remote SPARQL setup guide](docs/remote-sparql.md) to connect an external store.

Start with the [Store Facade background](docs/background/overview.md) for the
architecture and planned service capabilities.

See [decision 0001](docs/decisions/0001-store-facade-scope-and-naming.md) for
the scope and the naming ruling.
