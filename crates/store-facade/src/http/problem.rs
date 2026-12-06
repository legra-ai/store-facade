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
use store_facade_model::FacadeError;

pub(super) struct Problem {
    status: StatusCode,
    code: &'static str,
}

#[derive(Serialize)]
struct Document {
    title: &'static str,
    status: u16,
    code: &'static str,
}

impl Problem {
    pub(super) const fn new(status: StatusCode, code: &'static str) -> Self {
        Self { status, code }
    }

    pub(super) const fn invalid_selector() -> Self {
        Self {
            status: StatusCode::BAD_REQUEST,
            code: "invalid-store-selector",
        }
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
            | FacadeError::MissingStoreSelector
            | FacadeError::ConflictingStoreSelectors => StatusCode::BAD_REQUEST,
            _ => StatusCode::INTERNAL_SERVER_ERROR,
        };
        Self {
            status,
            code: error.code().as_str(),
        }
    }
}

impl IntoResponse for Problem {
    fn into_response(self) -> Response {
        let document = Document {
            title: self.status.canonical_reason().unwrap_or("HTTP error"),
            status: self.status.as_u16(),
            code: self.code,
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
