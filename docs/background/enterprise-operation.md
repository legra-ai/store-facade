---
title: Enterprise Operation
parent: Store Facade Background
nav_order: 4
permalink: /background/enterprise-operation/
---

# Enterprise Operation

The planned runtime takes a verified access context containing the caller's identity and relevant claims. A hosted facade establishes it through an enterprise identity integration or a configured trusted gateway. An embedded facade receives it from its host. Backend service credentials and any explicitly authorised delegation are managed at the binding.

Apply authorisation consistently to store selection, catalog queries, live execution, failover, and result replay. A client connecting to several owning facades obtains credentials appropriate to each one. ODRL enforcement is a future capability. A configured policy evaluator would have to enforce decisions before execution and replay.

## Health observations

One logical facade owns each authoritative store description, even when the facade runs multiple replicas. The owner uses authorised probes for its own bindings. Other facades can consume permitted reports from that owner. A connectivity failure or stale peer report leaves an observation incomplete and does not establish that the backend is down.

The embedded Oxigraph facade can run an on-demand, read-only query readiness probe. It requires one successful boolean result, including a false answer for an empty graph, and validates the end of the result stream.

The planned scanner uses bounded concurrency, timeouts, jitter, and backoff. Observations carry timestamps, expiry, and provenance. Query, update, and reasoning readiness can differ, and a successful probe must reach a validated terminal outcome.

## Controlled failover

An operator can configure eligible alternate targets within one binding. Selection respects the requested capability profile, residency constraints, write authority, and consistency guarantees. A partially delivered stream fails as a unit. A write with an unknown outcome requires reconciliation before retry or result reuse. A change of target preserves spool validity only when the binding can establish equivalent snapshot and version semantics.
