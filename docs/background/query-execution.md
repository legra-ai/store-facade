---
title: Query Execution and Portability
parent: Store Facade Background
nav_order: 2
permalink: /background/query-execution/
---

# Query Execution and Portability

The HTTP facade provides a read-only [SPARQL Protocol](https://www.w3.org/TR/sparql11-protocol/) query endpoint for [remote stores](../remote-sparql.md) and for embedded Oxigraph stores. SPARQL Update is planned. A caller can supply a store-specific URL or a store selector on a shared endpoint. Every selector resolves to a canonical Store IRI before authorisation and dispatch. Graph Store Protocol support and deployment remain open. Cypher and GraphQL are planned after SPARQL.

The embedded runtime already resolves configured slugs to canonical Store IRIs. Slugs must be unique within a facade. When callers supply more than one selector, all must resolve to the same configured store.

## HTTP store descriptions

An application can mount `store_facade::http::description_router` to expose the configured store descriptions. It supplies an access policy for the routes it mounts. Every route negotiates Turtle (`text/turtle`, the default) or JSON-LD (`application/ld+json`).

| Route | Store selector |
| --- | --- |
| `GET` at a Store IRI's path | The path itself, so a Store IRI dereferences to its own description when the facade is served at its authority. When several Store IRIs share a path, the `Host` header picks one. |
| `GET /store/{slug}/description` | The path slug. Optional `Store-Ref` and `Store-Iri` headers must agree with it. |
| `GET /description` | `Store-Ref` for a slug or `Store-Iri` for the canonical IRI. Both may be supplied if they agree. |

Unknown stores return 404. Missing, malformed, repeated or conflicting selectors return 400. The response carries a problem document with a machine-readable code in either case.

## HTTP SPARQL queries

`store_facade::http::oxigraph_router` (feature `embedded-oxigraph`) serves the SPARQL 1.1 Protocol query operation over embedded Oxigraph stores and the catalog; `sparql_router` serves the same routes over remote endpoints. Both accept `GET`, form `POST` and direct `POST` (`application/sparql-query`), with `default-graph-uri` and `named-graph-uri`.

| Route | Store selector |
| --- | --- |
| `/store/{slug}/sparql` | The path slug: a plain endpoint URL for tools that take nothing else. |
| `/sparql` | The `Store-Iri` header (or `Store-Ref` for a slug), then the `store` parameter (a Store IRI). With none, the configured `default_store`. |

Selectors are read in that order, path first, and must agree: a conflict returns 400 `conflicting-store-selectors`, an unknown store 404, and no selector without a default store 400 `missing-store-selector`.

Before execution the facade reads what the query needs from its syntax and checks it against the store description: `GRAPH` patterns, `FROM NAMED` and `named-graph-uri` need `sf:NamedGraphs`, and RDF 1.2 triple terms make it a SPARQL 1.2 query that needs `sf:RDF12Terms`. A missing capability returns 422 `feature-unsupported` with a `capabilities` member naming each one. Remote stores declare only their query language, so requirements are not computed from their queries yet; a `named-graph-uri` parameter still needs `sf:NamedGraphs` and returns 422 for them.

Results negotiate SPARQL Results JSON (the default), XML, CSV or TSV for `SELECT`, JSON or XML for `ASK`, and N-Triples (the default) or Turtle for `CONSTRUCT` and `DESCRIBE`; anything else returns 406. Oxigraph results stream through the [sparql-results](https://github.com/legra-ai/sparql-results) writers and a bounded channel: the store is read no faster than the client reads, memory stays flat however many rows there are, and a client that disconnects cancels the query. A failure after the headers ends the body early with a `Sparql-Error` trailer (announced by `Trailer: sparql-error`) carrying the error code; HTTP/1.1 clients receive it when they send `TE: trailers`.

Errors are RFC 9457 `application/problem+json` documents whose `code` is a stable constant of `store_facade::http::ProblemCode` or the model's `FacadeError` codes.

### Run the local service with embedded Oxigraph

Save this configuration as `stores.toml`:

```toml
listen = "127.0.0.1:8080"

[[stores]]
store = "https://example.org/stores/sales"
slug = "sales"
implementation = "oxigraph"
labels = [{ language = "en", text = "Sales" }]
config.storage = { kind = "in-memory" }
```

Add `default_store = "https://example.org/stores/sales"` before `[[stores]]` to answer `/sparql` requests that select no store. Start the binary from the repository, then request the description and run a query:

```sh
cargo run --locked -p store-facade --features embedded-oxigraph --bin store-facade-with-oxigraph -- stores.toml
```

```sh
curl --fail http://127.0.0.1:8080/stores/sales
curl --fail --get --data-urlencode 'query=SELECT * WHERE { ?s ?p ?o } LIMIT 10' \
  -H 'Accept: text/tab-separated-values' http://127.0.0.1:8080/store/sales/sparql
```

The binary serves the description and query routes on a loopback address. It validates the TOML configuration and opens the configured stores before accepting requests. An embedding application can mount the same routes behind its own access policy.

## Planned SPARQL 1.2 support

The goal is one caller-facing contract for the full SPARQL 1.2 Query and Update surface. Each binding advertises the semantics it supplies, including any extensions. The facade translates supported vendor differences and reports unsupported requirements through its public error model.

| Operation | Caller-facing outcome |
| --- | --- |
| `SELECT` and `ASK` | Streamed bindings or a boolean. Reuse Legra's [sparql-results](https://github.com/legra-ai/sparql-results) types and streaming codecs, and evolve the crate where the supported result formats need more coverage. |
| `CONSTRUCT` and `DESCRIBE` | A streamed RDF graph through an RDF codec. Backend `DESCRIBE` content can vary. The [built-in catalog](logical-stores.md#store-catalog) defines its own description behaviour. |
| Quad-returning `CONSTRUCT` | An RDF dataset stream that preserves graph names. Advertise this as an explicit extension capability. Standard `CONSTRUCT` returns one graph. |
| SPARQL Update | A normalized acknowledgement or error for operations including `INSERT`, `DELETE` and `DROP`. If a submitted update loses its connection before an acknowledgement, report that its outcome is unknown. |

Store Facade translates codec, transport and vendor failures into stable public error codes. Codec errors should retain enough detail for that translation. Backend diagnostics can be made available under the applicable access policy. Result streams remain bounded, cancellable and driven by caller demand.

A shared `sparql-requests` codec is a candidate for extracting the [SPARQL Protocol](https://www.w3.org/TR/sparql12-protocol/) rules that Legra's gateway decodes and Store Facade's HTTP binding encodes. Its scope would cover Query and Update request methods, media types, protocol versions and dataset parameters. Backend selection, capability checks and error normalization belong to Store Facade. Legra translates the decoded request into its own execution model.

## Structured preparation

The runtime parses the source statement into a structured representation and retains its source spans. It resolves authorised logical `SERVICE` targets, checks capabilities, and lowers supported constructs for the selected binding. The return path preserves the requested projection and RDF term semantics. Source maps let public diagnostics refer to the original statement and logical store.

Initial logical federation targets are fixed IRIs registered with the facade. For example:

```sparql
SELECT ?s WHERE {
  SERVICE <https://example.org/stores/analytics> {
    ?s a <https://example.org/Observation> .
  }
}
```

The owning facade supplies the execution destination. Each target has its own authorisation and dialect context. Variable targets require execution-time checks and are a separately declared capability. The [SPARQL federation semantics](https://www.w3.org/TR/sparql11-federated-query/) apply to query evaluation, including `SERVICE SILENT`. Admission and access checks still apply to every target.

## Dialects and reasoning

Standard SPARQL is the default. A versioned source-dialect profile can admit a documented subset of vendor constructs. A backend substitution must preserve the profile's semantics. Cross-backend fixtures should cover RDF term fidelity, variable scope, ordering, and failure behaviour. The facade returns a typed error for unsupported constructs.

A logical store may later offer portable entailment through a backend reasoner or a configured facade reasoner. An initial materialisation design places derived triples in a dedicated graph and publishes the exact regime and scope. Changes to assertions, rules, or derived data affect the effective store version. The inferred view only reports ready when it is consistent with the published state.
