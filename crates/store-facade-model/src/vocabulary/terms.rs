//! Description terms, each spelled out in full so constants stay `const`.

/// `rdf:type`.
pub const RDF_TYPE: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#type";
/// `rdfs:label`: a store's human-readable, language-tagged name, at most one
/// per language tag.
pub const RDFS_LABEL: &str = "http://www.w3.org/2000/01/rdf-schema#label";
/// `sf:Store`: the class of logical stores.
pub const SF_STORE: &str = "https://ns.legra.ai/store-facade#Store";
/// `sf:slug`: a store's [`crate::StoreSlug`], a sub-property of
/// `dcterms:identifier` with a constrained syntax.
pub const SF_SLUG: &str = "https://ns.legra.ai/store-facade#slug";
/// `sd:supportedLanguage`: relates a store to a query or update language.
pub const SD_SUPPORTED_LANGUAGE: &str =
    "http://www.w3.org/ns/sparql-service-description#supportedLanguage";
/// `sd:feature`: relates a store to a feature it supports.
pub const SD_FEATURE: &str = "http://www.w3.org/ns/sparql-service-description#feature";
/// `sd:entailmentRegime`: relates a store to an entailment regime it applies.
pub const SD_ENTAILMENT_REGIME: &str =
    "http://www.w3.org/ns/sparql-service-description#entailmentRegime";
/// `sd:Language`: the class of language capabilities.
pub const SD_LANGUAGE_CLASS: &str = "http://www.w3.org/ns/sparql-service-description#Language";
/// `sd:Feature`: the class of feature capabilities.
pub const SD_FEATURE_CLASS: &str = "http://www.w3.org/ns/sparql-service-description#Feature";
/// `sd:EntailmentRegime`: the class of entailment-regime capabilities.
pub const SD_ENTAILMENT_REGIME_CLASS: &str =
    "http://www.w3.org/ns/sparql-service-description#EntailmentRegime";

/// The property linking a store to a capability assertion.
pub const SF_CAPABILITY_ASSERTION: &str = "https://ns.legra.ai/store-facade#capabilityAssertion";
/// The state of a capability assertion.
pub const SF_STATE: &str = "https://ns.legra.ai/store-facade#state";
/// The class of configured capability states.
pub const SF_CAPABILITY_STATE: &str = "https://ns.legra.ai/store-facade#CapabilityState";
/// The enabled state.
pub const SF_ENABLED: &str = "https://ns.legra.ai/store-facade#Enabled";
/// The disabled state.
pub const SF_DISABLED: &str = "https://ns.legra.ai/store-facade#Disabled";
/// The unsupported state.
pub const SF_UNSUPPORTED: &str = "https://ns.legra.ai/store-facade#Unsupported";
/// The unknown state.
pub const SF_UNKNOWN: &str = "https://ns.legra.ai/store-facade#Unknown";
/// The class of capability assertions.
pub const SF_CAPABILITY_ASSERTION_CLASS: &str =
    "https://ns.legra.ai/store-facade#CapabilityAssertion";
/// The capability IRI in an assertion.
pub const SF_CAPABILITY: &str = "https://ns.legra.ai/store-facade#capability";
/// The Service Description property identifying an assertion's role.
pub const SF_ROLE: &str = "https://ns.legra.ai/store-facade#role";

/// Whether the latest completed read-only query probe succeeded.
pub const SF_QUERY_READY: &str = "https://ns.legra.ai/store-facade#queryReady";

/// The completion time of the latest query probe.
pub const SF_LAST_PROBE_AT: &str = "https://ns.legra.ai/store-facade#lastProbeAt";

/// The completion time of the latest successful query probe.
pub const SF_LAST_SUCCESSFUL_PROBE_AT: &str =
    "https://ns.legra.ai/store-facade#lastSuccessfulProbeAt";

/// The public Store Facade error code from the latest failed query probe.
pub const SF_PROBE_ERROR_CODE: &str = "https://ns.legra.ai/store-facade#probeErrorCode";

/// A recorded failure or recovery of a configured store query path.
pub const SF_OUTAGE_TRANSITION: &str = "https://ns.legra.ai/store-facade#OutageTransition";

/// The logical store whose query path changed readiness.
pub const SF_OBSERVED_STORE: &str = "https://ns.legra.ai/store-facade#observedStore";

/// The time at which the facade observed the transition.
pub const SF_TRANSITION_AT: &str = "https://ns.legra.ai/store-facade#transitionAt";

/// Whether this transition marked the store as ready again.
pub const SF_TRANSITION_READY: &str = "https://ns.legra.ai/store-facade#transitionReady";

/// The public error code observed when the store became unavailable.
pub const SF_TRANSITION_ERROR_CODE: &str = "https://ns.legra.ai/store-facade#transitionErrorCode";
