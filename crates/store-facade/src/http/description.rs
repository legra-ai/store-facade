use std::sync::Arc;

use axum::Router;
use axum::extract::rejection::PathRejection;
use axum::extract::{
    Path,
    State,
};
use axum::http::{
    HeaderMap,
    Method,
    StatusCode,
    Uri,
    header,
};
use axum::response::{
    IntoResponse,
    Response,
};
use axum::routing::get;
use store_facade_model::{
    FacadeError,
    QueryStore,
    StoreDescription,
};

use super::description_format::DescriptionFormat;
use super::negotiation::Accept;
use super::problem::Problem;
use super::selector::select_store;
use super::store_location::StoreLocation;
use crate::StoreFacade;

/// Builds the store-description routes for the supplied facade.
///
/// Each description is served at its Store IRI's path, so a Store IRI the
/// facade is deployed under dereferences to its own description.
/// `GET /store/{slug}/description` selects a store by slug, and the shared
/// `GET /description` accepts `Store-Ref` (a slug) or `Store-Iri`; when
/// supplied together, all selectors must agree. Each route negotiates
/// Turtle or JSON-LD. An embedding application applies its access policy
/// before serving these routes.
pub fn description_router<S: QueryStore + 'static>(facade: StoreFacade<S>) -> Router {
    description_routes().with_state(Arc::new(facade))
}

pub(super) fn description_routes<S: QueryStore + 'static>() -> Router<Arc<StoreFacade<S>>> {
    Router::new()
        .route("/store/{slug}/description", get(describe::<S>))
        .route("/description", get(describe::<S>))
        .fallback(describe_at_store_iri::<S>)
}

async fn describe<S: QueryStore>(
    State(facade): State<Arc<StoreFacade<S>>>,
    path: Result<Option<Path<String>>, PathRejection>,
    headers: HeaderMap,
) -> Result<Response, Problem> {
    let selected = select_store(&facade, path, &headers, None)?;
    respond(facade.description(selected)?, &headers).await
}

/// Serves the description whose Store IRI has the request's path. When
/// several Store IRIs share the path, the `Host` header picks one.
async fn describe_at_store_iri<S: QueryStore>(
    State(facade): State<Arc<StoreFacade<S>>>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
) -> Result<Response, Problem> {
    let not_found = || {
        Problem::new(
            StatusCode::NOT_FOUND,
            FacadeError::CODE_UNKNOWN_STORE.into(),
        )
    };
    if method != Method::GET && method != Method::HEAD {
        return Err(not_found());
    }
    let host = headers
        .get(header::HOST)
        .and_then(|value| value.to_str().ok());
    let selected =
        StoreLocation::select(facade.store_iris(), uri.path(), host).ok_or_else(not_found)?;
    respond(facade.description(selected)?, &headers).await
}

async fn respond(description: &StoreDescription, headers: &HeaderMap) -> Result<Response, Problem> {
    let format = DescriptionFormat::negotiate(&Accept::from_headers(headers)?)
        .ok_or_else(Problem::not_acceptable)?;
    let body = format.render(description).await?;
    Ok((
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, format.content_type()),
            (header::CACHE_CONTROL, "no-store"),
            (header::VARY, "accept"),
        ],
        body,
    )
        .into_response())
}
