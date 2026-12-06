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

## Planned Store Catalog

Every facade registers a built-in Store Catalog at startup under a reserved Store IRI. It is discoverable and addressable through the usual store selectors, advertises its own capabilities and accepts read-only SPARQL through the same interface as other stores. The facade owns writes to its catalog.

The catalog exposes three kinds of information in a single RDF dataset. All three are available through SPARQL and can be joined in one query.

| Information | Contents |
| --- | --- |
| Configured store descriptions | Store identity, capability state, delivery method and the guarantees the configured store provides. |
| Live observations | Current readiness and load, the last successful probe, and the latest observed failure with timestamps. Stale observations are identifiable. A failure observation records what the facade saw, such as a timeout or authentication error. The underlying cause can remain unknown. |
| Outage history | Timestamped failure and recovery transitions. Retention is bounded and history survives facade restarts. |

Use `SELECT` to discover stores and combine capabilities with current load or outage history. The catalog defines `DESCRIBE <store-iri>` to return the same caller-visible store description and capability assertions as the HTTP description route. Use `CONSTRUCT` to assemble a graph with the desired fields.

Every facade embeds Oxigraph for the catalog. Its in-memory query dataset is served locally from configuration and recorded observations, with bounded durable storage for outage history. Catalog queries make no live backend calls, so the catalog stays queryable when every external backend is down. Monitoring an outage of the facade process itself requires another instance or an external observer.

Both binaries embed the catalog engine under this plan. `store-facade-with-oxigraph` additionally allows Oxigraph to be configured as a user data backend. Production data backends can run independently with their own CPU and memory budgets.

Visibility applies before query evaluation, including joins and counts. Each authoritative description names one owning facade. Other facades can aggregate permitted records with their owner and observation provenance intact. Catalog results are snapshots. The owning facade checks current authorisation, capabilities, readiness and admission limits at execution. Dataset discovery remains a separate service that can use this catalog to find candidate Store IRIs.
