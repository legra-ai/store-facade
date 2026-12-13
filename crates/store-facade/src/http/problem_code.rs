use core::fmt;

use store_facade_model::ErrorCode;

/// The stable `code` member of a problem document (RFC 9457).
///
/// Codes for failures the model reports reuse its [`ErrorCode`]s; the
/// constants here name the failures only the HTTP interface can see.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ProblemCode(&'static str);

impl ProblemCode {
    /// A required capability is not declared by the selected store; the
    /// document's `capabilities` member names each one.
    pub const FEATURE_UNSUPPORTED: Self = Self("feature-unsupported");
    /// The `Accept` header is malformed or oversized.
    pub const INVALID_ACCEPT: Self = Self("invalid-accept");
    /// No offered representation matches the `Accept` header.
    pub const UNSUPPORTED_RESULT_FORMAT: Self = Self("unsupported-result-format");
    /// A store selector is malformed or repeated.
    pub const INVALID_STORE_SELECTOR: Self = Self("invalid-store-selector");
    /// A query parameter is unknown, repeated, malformed or not UTF-8.
    pub const INVALID_QUERY_PARAMETERS: Self = Self("invalid-query-parameters");
    /// The request carries no `query`.
    pub const MISSING_QUERY: Self = Self("missing-query");
    /// The query request exceeds 1 MiB.
    pub const QUERY_TOO_LARGE: Self = Self("query-too-large");
    /// Queries use `GET` or `POST`.
    pub const UNSUPPORTED_QUERY_METHOD: Self = Self("unsupported-query-method");
    /// A query sent by `POST` is neither `application/sparql-query` nor a UTF-8
    /// form.
    pub const UNSUPPORTED_QUERY_CONTENT_TYPE: Self = Self("unsupported-query-content-type");
    /// The selected store cannot be queried on this route.
    pub const QUERY_ROUTE_UNAVAILABLE: Self = Self("query-route-unavailable");
    /// The store ended a result without announcing its form.
    pub const MALFORMED_RESULT: Self = Self("malformed-result");
    /// The catalog takes no protocol dataset.
    pub const CATALOG_DATASET_SELECTION: Self = Self("catalog-dataset-selection");
    /// Every catalog query slot is in use.
    pub const CATALOG_BUSY: Self = Self("catalog-busy");
    /// A catalog query could not be evaluated.
    pub const CATALOG_QUERY_FAILED: Self = Self("catalog-query-failed");
    /// A catalog result exceeds 1 MiB.
    pub const CATALOG_RESULT_TOO_LARGE: Self = Self("catalog-result-too-large");

    /// The code's text.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        self.0
    }
}

impl From<ErrorCode> for ProblemCode {
    fn from(code: ErrorCode) -> Self {
        Self(code.as_str())
    }
}

impl fmt::Display for ProblemCode {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.0)
    }
}
