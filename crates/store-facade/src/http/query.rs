use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::extract::rejection::PathRejection;
use axum::extract::{
    Path,
    Request,
    State,
};
use axum::http::{
    HeaderMap,
    HeaderValue,
    StatusCode,
    header,
};
use axum::response::{
    IntoResponse,
    Response,
};
use axum::routing::{
    MethodRouter,
    get,
};
use store_facade_model::vocabulary::SPARQL11_QUERY;
use store_facade_model::{
    QueryLanguage,
    QueryRequest,
    QueryStore,
};
use store_facade_sparql_http::{
    SparqlHttpOptions,
    SparqlHttpStore,
};
use tokio_util::sync::CancellationToken;

use super::catalog;
use super::description::description_routes;
use super::problem::Problem;
use super::problem_code::ProblemCode;
use super::query_request::QueryParameters;
use super::selector::select_store;
use crate::StoreFacade;

/// The SPARQL query endpoints: `/store/{slug}/sparql` for one store, and
/// the shared `/sparql`, which selects by `Store-Iri` or `Store-Ref` header or
/// `store` parameter.
pub(super) fn query_routes<S: Clone + Send + Sync + 'static>(
    router: Router<S>,
    endpoint: MethodRouter<S>,
) -> Router<S> {
    router
        .route("/sparql", endpoint.clone())
        .route("/store/{slug}/sparql", endpoint)
}

/// Mounts store descriptions and the read-only SPARQL Protocol over remote
/// stores.
///
/// `/store/{slug}/sparql` and the shared `/sparql` support GET, form POST,
/// and direct POST. Mount these routes behind the host's access policy.
pub fn sparql_router(facade: impl Into<Arc<StoreFacade<SparqlHttpStore>>>) -> Router {
    query_routes(description_routes(), get(query).post(query)).with_state(facade.into())
}

async fn query(
    State(facade): State<Arc<StoreFacade<SparqlHttpStore>>>,
    path: Result<Option<Path<String>>, PathRejection>,
    request: Request,
) -> Result<Response, Problem> {
    let (parts, body) = request.into_parts();
    let (text, parameters) =
        QueryParameters::read(&parts.method, &parts.uri, &parts.headers, body).await?;
    let selected = select_store(&facade, path, &parts.headers, parameters.store.as_ref())?;
    let accepted_type = accept_header(&parts.headers)?;
    if selected == facade.catalog.description.iri() {
        return catalog::query(&facade.catalog, text, parameters, accepted_type).await;
    }
    let request = QueryRequest::new(
        selected.clone(),
        QueryLanguage::try_from(SPARQL11_QUERY)?,
        text,
    )
    .with_dataset(parameters.dataset);
    let result = facade
        .store(selected)?
        .query_protocol(
            &request,
            SparqlHttpOptions {
                accept: accepted_type.as_ref(),
            },
            CancellationToken::new(),
        )
        .await
        .map_err(Problem::from_query)?;
    let (content_type, stream) = result.into_parts();
    Ok(query_response(content_type, Body::from_stream(stream)))
}

/// Mounts public store descriptions and the built-in catalog's read-only
/// queries.
///
/// The configured user-data stores remain available through their descriptions.
/// Mount the routes behind the host's access policy.
pub fn catalog_router<S: QueryStore + 'static>(facade: StoreFacade<S>) -> Router {
    query_routes(
        description_routes(),
        get(catalog_query::<S>).post(catalog_query::<S>),
    )
    .with_state(Arc::new(facade))
}

async fn catalog_query<S: QueryStore>(
    State(facade): State<Arc<StoreFacade<S>>>,
    path: Result<Option<Path<String>>, PathRejection>,
    request: Request,
) -> Result<Response, Problem> {
    let (parts, body) = request.into_parts();
    let (text, parameters) =
        QueryParameters::read(&parts.method, &parts.uri, &parts.headers, body).await?;
    let selected = select_store(&facade, path, &parts.headers, parameters.store.as_ref())?;
    if selected != facade.catalog.description.iri() {
        return Err(Problem::new(
            StatusCode::NOT_FOUND,
            ProblemCode::QUERY_ROUTE_UNAVAILABLE,
        ));
    }
    let accept = accept_header(&parts.headers)?;
    catalog::query(&facade.catalog, text, parameters, accept).await
}

pub(super) fn query_response(content_type: HeaderValue, body: Body) -> Response {
    let mut response = (StatusCode::OK, body).into_response();
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, content_type);
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    response
}

pub(super) fn accept_header(headers: &HeaderMap) -> Result<Option<HeaderValue>, Problem> {
    let values = headers.get_all(header::ACCEPT);
    let mut values = values.iter();
    let Some(first) = values.next() else {
        return Ok(None);
    };
    let bad = || Problem::new(StatusCode::BAD_REQUEST, ProblemCode::INVALID_ACCEPT);
    // bounded: do not join more than 8 KiB of Accept values.
    let first = first.to_str().map_err(|_| bad())?;
    if first.len() > 8192 {
        return Err(bad());
    }
    let mut joined = first.to_owned();
    for value in values {
        let value = value.to_str().map_err(|_| bad())?;
        if joined.len() + value.len() + 2 > 8192 {
            return Err(bad());
        }
        joined.push_str(", ");
        joined.push_str(value);
    }
    HeaderValue::from_str(&joined).map(Some).map_err(|_| bad())
}
