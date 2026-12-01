---
title: Result Streaming and Reuse
parent: Store Facade Background
nav_order: 3
permalink: /background/result-streaming/
---

# Result Streaming and Reuse

The shared contract delivers rows or RDF terms incrementally through bounded buffers. Reader demand controls live delivery and limits upstream production where the binding supports it. A cancellation or deadline applies to the individual request, including its backend work where supported. Applications can choose to materialise a result explicitly.

A result is complete only after the adapter verifies the backend's terminal outcome. A transfer can fail after rows have arrived. A library iterator yields a typed error in that case. The HTTP service can return an [RFC 9457 problem document](https://www.rfc-editor.org/rfc/rfc9457.html) before response commitment. After commitment it fails the transfer while preserving standard SPARQL result syntax. The client surfaces the failure instead of treating the partial result as complete.

## Optional result spooler

An eligible read can share one producer with multiple readers. The producer writes to a bounded local spool on the host running the facade. Each reader has its own read position. Successful production makes the spool eligible for replay. Failed or interrupted production remains a failed result.

Reuse depends on the canonical query target, binding generation, exact request and result representation, effective authorisation, and version of the data actually queried. It also depends on the dialect profile and translation rules. For a federated query, validate every store dependency. With reasoning enabled, the version also covers the rule set and inferred state.

A store version may come from an immutable snapshot, reliable change tracking, or a generation shared across facade-controlled writes. A write with an unknown or partial outcome fences affected reuse until the version is reconciled. Recheck access before replay. The spooler bounds disk usage, cleans up abandoned partial files, and keeps files available while readers still hold them.
