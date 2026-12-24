# store-facade-oxigraph

A [store-facade](https://github.com/legra-ai/store-facade) binding that
answers queries from an embedded [Oxigraph](https://oxigraph.org/) store, in
memory or on disk.

An operator binds a Store IRI to the `oxigraph` implementation with a
[`StoreBinding`](store_facade_model::StoreBinding) carrying an
[`OxigraphConfig`]; [`OxigraphBinder`] opens it. Callers see only the
derived description, which declares:

| Capability | Declared |
| ---------- | -------- |
| `sd:SPARQL11Query`, `sd:SPARQL11Update` | always |
| `sf:SPARQL12Query`, `sf:SPARQL12Update`, `sf:RDF12Terms` | always |
| `sf:NamedGraphs` | always |
| `sf:Transactions` | always: each update applies atomically |
| `sf:PerQueryTimeout` | always |
| `sd:UnionDefaultGraph` | when configured |
| `sf:ExactLiteralPreservation` | never: typed literals return in canonical form |

- **Streaming.** A query evaluates on a blocking thread that feeds a bounded
  channel of [`ResultBuffer`] items and blocks while it is full, so memory
  stays bounded however large the result is.
- **Result framing.** A `SELECT` result opens with
  [`ResultItem::Variables`], the projection, and a `CONSTRUCT` or `DESCRIBE`
  result with [`ResultItem::Graph`], so a consumer can choose a result
  format before the first value, even for an empty result.
- **Loading.** [`OxigraphStore::load`] reads N-Triples, N-Quads, Turtle, `TriG`,
  RDF/XML or JSON-LD from a Tokio `AsyncRead` with the
  [rdf-line-codec](https://docs.rs/rdf-line-codec),
  [rdf-turtle-codec](https://docs.rs/rdf-turtle-codec),
  [rdf-xml-codec](https://docs.rs/rdf-xml-codec) and
  [rdf-jsonld-codec](https://docs.rs/rdf-jsonld-codec) crates. The source is
  read no faster than the store takes the quads. A document loads completely
  or not at all, its blank nodes are its own, and an error names the line and
  byte. A token or literal may have 16 MiB, a single JSON-LD node object
  64 MiB; remote JSON-LD contexts and external XML entities are refused.
- **Datasets.** A request's [`QueryDataset`](store_facade_model::QueryDataset)
  replaces the query's `FROM` and `FROM NAMED` clauses and the union default
  graph, as the SPARQL 1.1 Protocol's `default-graph-uri` and
  `named-graph-uri` parameters do.
- **Cancellation and timeouts.** Cancelling the caller's token, the
  request's [`QueryTimeout`](store_facade_model::QueryTimeout) elapsing, or
  dropping the stream stops the evaluation, which is checked between rows
  and inside the evaluator. An update that is interrupted before it commits
  leaves the store unchanged.
- **Errors** map to the model's stable codes: `invalid-query` for syntax
  errors, `cancelled`, `timeout`, and `backend` with a technology-neutral
  message.

The crate passes the `store-facade-contract` suite with in-memory and on-disk
storage, with and without a union default graph.
