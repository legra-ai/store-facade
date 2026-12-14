---
title: Logical Stores and the Catalog
parent: Store Facade Background
nav_order: 1
permalink: /background/logical-stores/
---

# Logical Stores and the Catalog

A Store IRI identifies the offered store contract. A slug or another registered reference can resolve to that IRI. An endpoint URL locates an interface for reaching the store. The operator binding supplies the implementation, lifecycle, credentials, and limits.

The Logical Store Ontology describes the public contract in RDF. The current description includes language-tagged labels and configured capability states. The broader design includes serving region, operating characteristics, and the owning facade. Routing and capability checks use the declared contract. Credentials and physical topology belong in private configuration.

The [Logical Store Ontology](https://github.com/legra-ai/store-facade/blob/main/crates/store-facade-model/src/vocabulary/store-facade.ttl) uses the existing `sf` namespace defined in the [scope decision](../decisions/0001-store-facade-scope-and-naming.md). The crate also ships [SHACL Core shapes](https://github.com/legra-ai/store-facade/blob/main/crates/store-facade-model/src/vocabulary/store-description-shapes.ttl) for its current description profile. A store description has one Store IRI, one slug, at most one label per language, and capability IRIs grouped by role. The Rust reader additionally enforces byte limits, a combined capability count, canonical assertion IRIs, and consistent states for each capability. Rust applications can access both Turtle documents through `store_facade_model::vocabulary`.

The broader design proposes reuse of [DCAT](https://www.w3.org/TR/vocab-dcat-3/) for catalog and service descriptions, [SPARQL Service Description](https://www.w3.org/TR/sparql11-service-description/) for SPARQL interfaces, and [SHACL](https://www.w3.org/TR/shacl/) for validation.

## Capabilities and readiness

A capability can be enabled, disabled, unsupported, or unknown. Enabled means the configured store supplies the declared semantics, either through its backend or through the facade. Disabled means the binding can supply the capability, but its current configuration turns it off. Unsupported means the binding cannot supply it. An explicit unknown records that the state has yet to be established. An omitted capability also evaluates to unknown. Only enabled capabilities satisfy query requirements. A temporary outage affects readiness while the configured capability remains enabled.

HTTP store descriptions use the standard `sd:supportedLanguage`, `sd:feature`, and `sd:entailmentRegime` predicates for enabled capabilities. Other explicit states use `sf:capabilityAssertion` with `sf:role`, `sf:capability`, and `sf:state` fields. Each assertion IRI contains two BLAKE3 hashes, one over the UTF-8 Store IRI and one over the UTF-8 role predicate, a newline, and the capability IRI. The two hashes scope the assertion to its store and capability and allow bounded, order-independent RDF reading.

A store can publish capacity, persistence, serving region, and data residency as independent characteristics. For example, an ephemeral store could have a configured memory budget of 2 GiB. A low-latency hint has a different meaning from a measured latency profile or a service commitment.

## Planned capability delivery

A capability declaration describes the guarantees a caller can rely on. The delivery method is a separate part of the declaration. A backend can supply a capability directly, or the facade can supply it through a configured component. Routing checks the capability's declared semantics and enabled state. The delivery method explains how those guarantees are met.

For reasoning, declare the actual entailment profile and scope. A facade using `owlrl-turbo` or `inference-engine` can publish the forward-chaining profile it supplies. It can satisfy a requirement for GraphDB reasoning behaviour only where the declared guarantees match. A future Legra binding should declare branching in terms of observable guarantees, including branch addressing, isolation and update visibility. Named graph support alone does not supply those guarantees.

## Store Catalog

Both binaries register the read-only Store Catalog as `https://ns.legra.ai/store-facade/catalog`, with the reserved slug `catalog`. Its in-memory dataset contains the configured store descriptions and the catalog’s own description. It is loaded at startup from the same RDF used by the HTTP description routes. Catalog queries continue to work when all external backends are offline.

```sh
curl --get --data-urlencode 'query=SELECT ?store ?language WHERE { ?store <http://www.w3.org/ns/sparql-service-description#supportedLanguage> ?language }' \
  http://127.0.0.1:8080/store/catalog/sparql
```

Use `Store-Iri`, `Store-Ref: catalog` or the `store` parameter to select it on `/sparql`. The catalog supports SPARQL 1.1 Query and named graphs. A query that requires RDF 1.2 terms returns 422 `feature-unsupported`. `SELECT` and `ASK` return SPARQL Results JSON. `CONSTRUCT` and `DESCRIBE` return N-Triples. Catalog execution allows four concurrent queries, with a five-second deadline and a 1 MiB serialized response limit. Catalog queries have no remote federation.

## Live readiness

Both binaries run read-only query probes against configured stores. The catalog publishes the last completed probe in the named graph `https://ns.legra.ai/store-facade/catalog/readiness`, using the Store IRI as the subject. The default graph continues to carry configured descriptions, so a query can join a store's advertised capabilities with its observed readiness.

```sparql
PREFIX sf: <https://ns.legra.ai/store-facade#>
SELECT ?store ?ready ?observed ?lastSuccess ?error WHERE {
  ?store a sf:Store .
  OPTIONAL {
    GRAPH <https://ns.legra.ai/store-facade/catalog/readiness> {
      ?store sf:queryReady ?ready ;
             sf:lastProbeAt ?observed .
      OPTIONAL { ?store sf:lastSuccessfulProbeAt ?lastSuccess }
      OPTIONAL { ?store sf:probeErrorCode ?error }
    }
  }
}
```

The timestamps are `xsd:dateTime` values. Before the first completed probe, readiness is unknown. Failed probes preserve the last successful timestamp and record a public error code. A successful probe clears the failure. Check the observation timestamp when freshness matters. The standalone monitor probes up to eight configured stores at a time with a two-second deadline per probe. Each new round starts on a two-second interval when the previous round has finished.

## Outage history

The catalog publishes observed failures and recoveries in the named graph `https://ns.legra.ai/store-facade/catalog/outages`. Each record has a Store IRI, an observation time, and the readiness state it transitioned to. A failure includes a public probe error code. The first observed failure opens an outage. Repeated probes with the same outcome create no events. The first successful probe after a failure records recovery.

```sparql
PREFIX sf: <https://ns.legra.ai/store-facade#>
SELECT ?store ?at ?ready ?error WHERE {
  GRAPH <https://ns.legra.ai/store-facade/catalog/outages> {
    ?event a sf:OutageTransition ;
           sf:observedStore ?store ;
           sf:transitionAt ?at ;
           sf:transitionReady ?ready .
    OPTIONAL { ?event sf:transitionErrorCode ?error }
  }
}
ORDER BY DESC(?at)
```

Both binaries keep the most recent 32 transitions per configured store in a snapshot next to the configuration file. For `stores.toml`, the path is `stores.toml.catalog-outages.json`. Keep that directory writable and on a persistent volume to retain history across container replacement. Each process holds an exclusive lock for its snapshot. The facade restores the history before accepting requests and persists each transition before publishing it in SPARQL. Live probe observations still start fresh after restart.

## Planned Store Catalog extensions

The planned catalog will add queryable load metrics and capability delivery details.

| Information | Contents |
| --- | --- |
| Configured store descriptions | Store identity, capability state, delivery method and the guarantees the configured store provides. |
| Live observations | Current readiness and load, the last successful probe, and the latest observed failure with timestamps. Stale observations are identifiable. A failure observation records what the facade saw, such as a timeout or authentication error. The underlying cause can remain unknown. |
| Outage history | Timestamped failure and recovery transitions. Retention is bounded and history survives facade restarts. |

Use `SELECT` to discover stores and combine capabilities with current load or outage history. The planned catalog description contract defines `DESCRIBE <store-iri>` to return the same caller-visible store description and capability assertions as the HTTP description route. Use `CONSTRUCT` to assemble a graph with the desired fields.

Every facade embeds Oxigraph for the catalog. Its in-memory query dataset is served locally from configuration and recorded observations, with bounded durable storage for outage history. Catalog queries make no live backend calls, so the catalog stays queryable when every external backend is down. Monitoring an outage of the facade process itself requires another instance or an external observer.

Both binaries embed the catalog engine. `store-facade-with-oxigraph` additionally allows Oxigraph to be configured as a user data backend. Production data backends can run independently with their own CPU and memory budgets.

Visibility applies before query evaluation, including joins and counts. Each authoritative description names one owning facade. Other facades can aggregate permitted records with their owner and observation provenance intact. Catalog results are snapshots. The owning facade checks current authorisation, capabilities, readiness and admission limits at execution. Dataset discovery remains a separate service that can use this catalog to find candidate Store IRIs.
