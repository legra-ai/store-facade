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
use store_facade_model::{
    QueryStore,
    StoreIri,
    StoreSlug,
};

use super::problem::Problem;
use super::turtle;
use crate::{
    StoreFacade,
    StoreSelector,
};

/// Builds the store-description routes for the supplied facade.
///
/// `GET /store/{slug}/description` selects a store by slug. The shared
/// `GET /description` accepts `Store-Ref` (a slug) or `Store-Iri`. When
/// supplied together, all selectors must agree. The response is Turtle.
/// An embedding application applies its access policy before serving
/// these routes.
pub fn description_router<S: QueryStore + 'static>(facade: StoreFacade<S>) -> Router {
    Router::new()
        .route("/store/{slug}/description", get(describe::<S>))
        .route("/description", get(describe::<S>))
        .with_state(Arc::new(facade))
}

async fn describe<S: QueryStore>(
    State(facade): State<Arc<StoreFacade<S>>>,
    path: Result<Option<Path<String>>, PathRejection>,
    headers: HeaderMap,
) -> Result<Response, Problem> {
    let path_slug = path
        .map_err(|_| Problem::invalid_selector())?
        .map(|Path(slug)| StoreSlug::try_new(slug))
        .transpose()
        .map_err(Problem::from)?;
    let iri = selector_header(&headers, "store-iri")?
        .map(StoreIri::try_new)
        .transpose()
        .map_err(Problem::from)?;
    let header_slug = selector_header(&headers, "store-ref")?
        .map(StoreSlug::try_new)
        .transpose()
        .map_err(Problem::from)?;

    // bounded: the route supports exactly these three selector positions.
    let selectors: Vec<_> = [
        path_slug.as_ref().map(StoreSelector::Slug),
        iri.as_ref().map(StoreSelector::Iri),
        header_slug.as_ref().map(StoreSelector::Slug),
    ]
    .into_iter()
    .flatten()
    .collect();
    let selected = facade.resolve_store(&selectors)?;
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

fn selector_header<'a>(
    headers: &'a HeaderMap,
    name: &'static str,
) -> Result<Option<&'a str>, Problem> {
    let all = headers.get_all(name);
    let mut values = all.iter();
    let first = values.next();
    if values.next().is_some() {
        return Err(Problem::invalid_selector());
    }
    first
        .map(|value| std::str::from_utf8(value.as_bytes()).map_err(|_| Problem::invalid_selector()))
        .transpose()
}
