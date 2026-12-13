use axum::Json;
use axum::http::{
    StatusCode,
    header,
};
use axum::response::{
    IntoResponse,
    Response,
};
use serde::Serialize;
use store_facade_model::{
    CapabilitySet,
    FacadeError,
};

use super::problem_code::ProblemCode;

/// An RFC 9457 problem: a status, a stable code and, for
/// [`ProblemCode::FEATURE_UNSUPPORTED`], the missing capabilities.
pub(super) struct Problem {
    status: StatusCode,
    code: ProblemCode,
    capabilities: Option<CapabilitySet>,
}

#[derive(Serialize)]
struct Document<'a> {
    #[serde(rename = "type")]
    kind: &'static str,
    title: &'static str,
    status: u16,
    code: &'static str,
    // bounded: a CapabilitySet holds at most 256 capabilities.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    capabilities: Vec<&'a str>,
}

impl Problem {
    pub(super) const fn new(status: StatusCode, code: ProblemCode) -> Self {
        Self {
            status,
            code,
            capabilities: None,
        }
    }

    pub(super) const fn invalid_selector() -> Self {
        Self::new(StatusCode::BAD_REQUEST, ProblemCode::INVALID_STORE_SELECTOR)
    }

    pub(super) const fn not_acceptable() -> Self {
        Self::new(
            StatusCode::NOT_ACCEPTABLE,
            ProblemCode::UNSUPPORTED_RESULT_FORMAT,
        )
    }

    pub(super) const fn invalid_query_parameters() -> Self {
        Self::new(
            StatusCode::BAD_REQUEST,
            ProblemCode::INVALID_QUERY_PARAMETERS,
        )
    }

    /// The problem for a failure to start or answer a query.
    pub(super) fn from_query(error: FacadeError) -> Self {
        let status = match &error {
            FacadeError::MissingCapabilities(missing) => {
                return Self {
                    status: StatusCode::UNPROCESSABLE_ENTITY,
                    code: ProblemCode::FEATURE_UNSUPPORTED,
                    capabilities: Some(missing.capabilities().clone()),
                };
            }
            FacadeError::InvalidQuery { .. } | FacadeError::EmptyQuery => StatusCode::BAD_REQUEST,
            FacadeError::UnsupportedResultFormat => StatusCode::NOT_ACCEPTABLE,
            FacadeError::Timeout => StatusCode::GATEWAY_TIMEOUT,
            FacadeError::Cancelled => StatusCode::SERVICE_UNAVAILABLE,
            FacadeError::Backend { .. } => StatusCode::BAD_GATEWAY,
            _ => return Self::from(error),
        };
        Self::new(status, error.code().into())
    }
}

impl From<FacadeError> for Problem {
    fn from(error: FacadeError) -> Self {
        let status = match error {
            FacadeError::UnknownStore { .. } | FacadeError::UnknownStoreSlug { .. } => {
                StatusCode::NOT_FOUND
            }
            FacadeError::InvalidStoreIri { .. }
            | FacadeError::InvalidStoreSlug { .. }
            | FacadeError::EmptyQuery
            | FacadeError::LimitExceeded { .. }
            | FacadeError::MissingStoreSelector
            | FacadeError::ConflictingStoreSelectors => StatusCode::BAD_REQUEST,
            _ => StatusCode::INTERNAL_SERVER_ERROR,
        };
        Self::new(status, error.code().into())
    }
}

impl IntoResponse for Problem {
    fn into_response(self) -> Response {
        let document = Document {
            kind: "about:blank",
            title: self.status.canonical_reason().unwrap_or("HTTP error"),
            status: self.status.as_u16(),
            code: self.code.as_str(),
            capabilities: self
                .capabilities
                .iter()
                .flat_map(CapabilitySet::iter)
                .map(store_facade_model::Capability::as_str)
                .collect(),
        };
        (
            self.status,
            [
                (header::CONTENT_TYPE, "application/problem+json"),
                (header::CACHE_CONTROL, "no-store"),
            ],
            Json(document),
        )
            .into_response()
    }
}
