use std::sync::Arc;

use axum::Router;
use axum::extract::rejection::PathRejection;
use axum::extract::{
    Path,
    State,
};
use axum::http::{
    HeaderMap,
    StatusCode,
    header,
};
use axum::response::{
    IntoResponse,
    Response,
};
use axum::routing::get;
use store_facade_model::QueryStore;

use super::problem::Problem;
use super::query::catalog_query;
use super::selector::select_store;
use super::turtle;
use crate::StoreFacade;

/// Builds the store-description and local catalog query routes for the facade.
///
/// `GET /store/{slug}/description` selects a store by slug. The shared
/// `GET /description` accepts `Store-Ref` (a slug) or `Store-Iri`. When
/// supplied together, all selectors must agree. The response is Turtle.
/// An embedding application applies its access policy before serving
/// these routes.
pub fn description_router<S: QueryStore + 'static>(facade: StoreFacade<S>) -> Router {
    description_routes()
        .route("/query", get(catalog_query::<S>).post(catalog_query::<S>))
        .route(
            "/store/{slug}/query",
            get(catalog_query::<S>).post(catalog_query::<S>),
        )
        .route(
            "/store/{slug}/sparql/query",
            get(catalog_query::<S>).post(catalog_query::<S>),
        )
        .with_state(Arc::new(facade))
}

pub(super) fn description_routes<S: QueryStore + 'static>() -> Router<Arc<StoreFacade<S>>> {
    Router::new()
        .route("/store/{slug}/description", get(describe::<S>))
        .route("/description", get(describe::<S>))
}

async fn describe<S: QueryStore>(
    State(facade): State<Arc<StoreFacade<S>>>,
    path: Result<Option<Path<String>>, PathRejection>,
    headers: HeaderMap,
) -> Result<Response, Problem> {
    let selected = select_store(&facade, path, &headers)?;
    let body = turtle::render(facade.description(selected)?)?;
    Ok((
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "text/turtle; charset=utf-8"),
            (header::CACHE_CONTROL, "no-store"),
        ],
        body,
    )
        .into_response())
}
