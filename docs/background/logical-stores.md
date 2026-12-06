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

## Catalog and ownership

The proposed Store Catalog exposes technical descriptions and timestamped health observations as an RDF dataset. Discovery APIs and the read-only catalog query endpoint use the same semantics. Visibility applies before query evaluation, including joins and counts. Each authoritative store description names one owning facade. Other facades can aggregate permitted records with their owner and observation provenance intact.

Catalog results are snapshots. At execution time the owning facade checks current authorisation, capabilities, readiness, and admission limits. A separate dataset-discovery service can use catalog metadata when returning candidate Store IRIs.
