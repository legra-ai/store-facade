---
title: Store Facade Background
nav_order: 1
permalink: /background/
---

# Store Facade Background

Store Facade gives applications a common way to query stores across vendors and deployments. An application chooses a logical store by its Store IRI and relies on the store's declared query semantics, capabilities, and operating characteristics. An operator binds that identity to an embedded engine, a remote endpoint, or an explicitly configured group of equivalent targets.

A technical catalog helps callers choose a store by characteristics such as available query languages, region, persistence, and readiness. Dataset discovery belongs to a separate service. Once the caller has chosen a Store IRI, the facade handles the technical work of reaching it and the logical stores named in the query.

## Deployment modes

The `StoreFacade` Rust library runs in an application. The default library build omits the database engine. The optional `embedded-oxigraph` feature enables the `store-facade-with-oxigraph` binary for local testing. The default `store-facade` binary [connects to external SPARQL services](../remote-sparql.md), so deployments can provision database CPU and memory separately from the facade. The proposed `StoreFacadeClient` connects to a hosted facade. Standard SPARQL clients can use the store-specific HTTP endpoints directly. Python packages are planned for the model, runtime and service, and remote client.

## Implementation status

The repository contains the shared Rust model, an embedded Oxigraph binding for in-memory and on-disk stores, and a capability contract suite. The embedded runtime opens configured bindings for one backend implementation and provides description lookup and streaming queries by Store IRI. The model is published on [crates.io](https://crates.io/crates/store-facade-model). The library also provides mountable HTTP routes for Turtle store descriptions. Both standalone binaries serve those routes on loopback. The default binary also serves read-only SPARQL 1.1 queries against remote stores. The [built-in Store Catalog](logical-stores.md#planned-store-catalog) and [full SPARQL 1.2 support](query-execution.md#planned-sparql-12-support) are planned. Both binaries would embed the catalog engine. The separate embedded binary would also let users configure Oxigraph as a data backend.

## Background topics

- [Logical stores and the catalog](logical-stores.md)
- [Query execution and portability](query-execution.md)
- [Result streaming and reuse](result-streaming.md)
- [Enterprise operation](enterprise-operation.md)

The [initial scope and naming decision](../decisions/0001-store-facade-scope-and-naming.md) records the baseline for the first implementation slice.
