# store-facade-sparql-http

A [store-facade](https://github.com/legra-ai/store-facade) binding for remote
SPARQL 1.1 query endpoints over HTTP(S).

An operator binds a Store IRI to the `sparql-http` implementation with a
[`StoreBinding`](store_facade_model::StoreBinding) carrying a
`SparqlHttpConfig`, the endpoint's full query URL without credentials, a
query, or a fragment. `SparqlHttpBinder` opens it. Callers see only the
store's description; the backend technology behind the endpoint stays hidden.

A query is sent with the SPARQL 1.1 Protocol. The response body streams back
to the caller as it arrives, with the backend's result media type. Cancelling
the caller's token or the request's
[`QueryTimeout`](store_facade_model::QueryTimeout) elapsing stops the
transfer. Backend errors map to the model's stable codes without exposing
the backend's own messages.

```toml
store = "https://example.org/stores/sales"
slug = "sales"
implementation = "sparql-http"
labels = [{ language = "en", text = "Sales" }]
config.endpoint = "http://localhost:7878/query"
```
