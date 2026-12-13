---
title: Connect a Remote SPARQL Store
nav_order: 2
permalink: /remote-sparql/
---

# Connect a Remote SPARQL Store

Run `store-facade` in front of a SPARQL server to give clients a stable Store IRI and a single query interface. The backend runs in a separate process or container, so its CPU, memory and storage can be sized independently.

Build the facade with the repository’s pinned Rust toolchain. The local examples use Docker Compose and curl.

## Start a backend

For a backend you already operate, use its full SPARQL query URL, including the dataset or repository path. For a local trial, run one service from the repository's Compose setup. Each service publishes its own port on loopback.

| Backend | Compose service | Container port | Query path |
| --- | --- | --- | --- |
| [Oxigraph](https://github.com/oxigraph/oxigraph/tree/main/cli) | `oxigraph` | `7878` | `/query` |
| [Oxilite](https://github.com/Volland/oxilite) | `oxilite` | `7879` | `/query` |
| [Apache Jena Fuseki](https://jena.apache.org/documentation/fuseki2/fuseki-quick-start.html) | `fuseki` | `3030` | `/test/query` |
| [Eclipse RDF4J Server](https://rdf4j.org/documentation/tools/server-workbench/) | `rdf4j` | `8080` | `/rdf4j-server/repositories/test` |
| [RDFLib](https://rdflib.readthedocs.io/en/latest/intro_to_sparql/) | `rdflib` | `8000` | `/query` |

Start Oxigraph and print the assigned address with these commands.

```sh
docker compose -p store-facade-guide -f tests/remote/compose.yaml up -d --build oxigraph
docker compose -p store-facade-guide -f tests/remote/compose.yaml port oxigraph 7878
```

Choose the service name and container port from the table for the other backends. Select `oxilite` explicitly to build the pinned SQLite-backed engine from crates.io. Append the query path to the displayed address. The RDFLib service is the repository's test HTTP wrapper around RDFLib's query engine. RDFLib's [SPARQLStore](https://rdflib.readthedocs.io/en/latest/apidocs/rdflib.plugins.stores.sparqlstore/) can query Store Facade from Python.

For RDF4J, create the `test` repository after the server starts. Run the following from the checkout root.

```sh
rdf4j_address=$(docker compose -p store-facade-guide -f tests/remote/compose.yaml port rdf4j 8080)
curl --fail-with-body --request PUT \
  --header 'Content-Type: text/turtle' \
  --data-binary @tests/remote/rdf4j-repository.ttl \
  "http://${rdf4j_address}/rdf4j-server/repositories/test"
```

The examples work with empty stores. To try a populated dataset, load the supplied N-Quads fixture into Oxigraph, Oxilite, Fuseki or RDF4J. The RDFLib test service loads the same fixture at startup.

| Backend | RDF upload path |
| --- | --- |
| Oxigraph | `/store` |
| Oxilite | `/store` |
| Fuseki | `/test/data` |
| RDF4J | `/rdf4j-server/repositories/test/statements` |

```sh
backend_upload_url=http://127.0.0.1:7878/store
curl --fail-with-body \
  --header 'Content-Type: application/n-quads' \
  --data-binary @tests/remote/seed.nq \
  "$backend_upload_url"
```

Replace `backend_upload_url` with the mapped address and upload path for your chosen service.

## Configure Store Facade

First, check the backend from the host where Store Facade will run. Set `endpoint` to the URL for your backend.

```sh
endpoint=http://127.0.0.1:7878/query
curl --fail-with-body \
  --header 'Accept: application/sparql-results+json' \
  --header 'Content-Type: application/sparql-query; charset=utf-8' \
  --data-binary 'ASK { ?s ?p ?o }' \
  "$endpoint"
```

A boolean response confirms that the query path works. An empty dataset returns `false`.

Save the following as `stores.toml` and set `config.endpoint` to that same URL.

```toml
listen = "127.0.0.1:8090"

[[stores]]
store = "https://example.org/stores/example"
slug = "example"
implementation = "sparql-http"
labels = [{ language = "en", text = "Example" }]
config.endpoint = "http://127.0.0.1:7878/query"
```

The Store IRI identifies the logical store. Keep it when moving the data or changing the backend endpoint, provided the new backend delivers the same application contract. The slug is a short reference for requests to this facade. If the facade runs in a different container, use the backend hostname and port reachable from that container.

Start the remote-backed binary from the repository.

```sh
cargo run --locked -p store-facade --bin store-facade -- stores.toml
```

The standalone service listens on loopback. The separate `store-facade-with-oxigraph` binary is available through the `embedded-oxigraph` feature for [local embedded testing](background/query-execution.md#run-the-local-service-with-embedded-oxigraph).

The upstream URL must be an absolute HTTP or HTTPS query endpoint. This binding supports read-only SPARQL 1.1. Endpoint authentication and SPARQL Update through the facade are separate work.

## Query through Store Facade

```sh
curl --fail-with-body \
  --header 'Accept: application/sparql-results+json' \
  --header 'Content-Type: application/sparql-query' \
  --data-binary 'ASK { ?s ?p ?o }' \
  http://127.0.0.1:8090/store/example/sparql
```

The response should have the same boolean value as the direct backend probe. The backend controls its default dataset. Use an explicit `GRAPH` pattern when your query depends on a particular named graph. For clients that share one query URL, use `/sparql` with a `Store-Ref: example` or `Store-Iri: https://example.org/stores/example` header, or a `store=https://example.org/stores/example` parameter. A `default_store` in the configuration answers requests that select none. Retrieve the public store description at `http://127.0.0.1:8090/store/example/description`. It identifies the logical store and its capabilities while keeping the configured backend endpoint private.

## Check Oxilite compatibility

After building the default binary, run the integration contract against a fresh Oxilite container.

```sh
python3 scripts/test-remote-backends.py --facade target/debug/store-facade --backend oxilite
```

The runner provisions the dataset, compares direct and facade-mediated queries, and removes the test container. Oxilite is opt-in because its image builds the CLI from source.

## Stop a local backend

When you finish the walkthrough, stop the services started by the Compose project.

```sh
docker compose -p store-facade-guide -f tests/remote/compose.yaml down
```
