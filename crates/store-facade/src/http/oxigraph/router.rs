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
    HeaderValue,
    StatusCode,
    header,
};
use axum::response::Response;
use axum::routing::get;
use futures_util::StreamExt;
use store_facade_model::FacadeError;
use store_facade_oxigraph::{
    OxigraphStore,
    ResultItem,
};
use tokio_util::sync::CancellationToken;

use super::super::body::{
    self,
    SPARQL_ERROR,
};
use super::super::catalog;
use super::super::description::description_routes;
use super::super::negotiation::Accept;
use super::super::problem::Problem;
use super::super::problem_code::ProblemCode;
use super::super::query::{
    accept_header,
    query_response,
    query_routes,
};
use super::super::query_request::QueryParameters;
use super::super::requirements::QueryFeatures;
use super::super::result_format::{
    GraphFormat,
    ResultFormat,
    SolutionsFormat,
};
use super::super::selector::select_store;
use super::encoder::ResultEncoder;
use crate::StoreFacade;

/// Mounts store descriptions and the SPARQL 1.1 Protocol query operation
/// over embedded Oxigraph stores and the built-in catalog.
///
/// `/store/{slug}/sparql` and the shared `/sparql` accept GET, form POST and
/// direct POST. The store is selected by path, then the `Store-Iri` or
/// `Store-Ref` header, then the `store` parameter, falling back to the
/// facade's default store. Results stream with back-pressure in SPARQL
/// Results JSON, XML, CSV or TSV, or N-Triples or Turtle for graphs; a
/// failure after the headers ends the body with a `Sparql-Error` trailer.
/// Mount the routes behind the host's access policy.
pub fn oxigraph_router(facade: impl Into<Arc<StoreFacade<OxigraphStore>>>) -> Router {
    query_routes(description_routes(), get(query).post(query)).with_state(facade.into())
}

async fn query(
    State(facade): State<Arc<StoreFacade<OxigraphStore>>>,
    path: Result<Option<Path<String>>, PathRejection>,
    request: Request,
) -> Result<Response, Problem> {
    let (parts, body) = request.into_parts();
    let (text, parameters) =
        QueryParameters::read(&parts.method, &parts.uri, &parts.headers, body).await?;
    let selected = select_store(&facade, path, &parts.headers, parameters.store.as_ref())?;
    if selected == facade.catalog.description.iri() {
        let accept = accept_header(&parts.headers)?;
        return catalog::query(&facade.catalog, text, parameters, accept).await;
    }
    let accept = Accept::from_headers(&parts.headers)?;
    let request = QueryFeatures::read(&text)
        .and_then(|features| features.request(selected.clone(), text, parameters.dataset))
        .map_err(Problem::from_query)?;
    let cancellation = CancellationToken::new();
    let mut stream = facade
        .query(request, cancellation.clone())
        .await
        .map_err(Problem::from_query)?;
    let opening = match stream.next().await {
        Some(Ok(item)) => item,
        Some(Err(error)) => return Err(Problem::from_query(error)),
        None => {
            return Err(Problem::from_query(FacadeError::backend(
                "the store ended the result without a form",
            )));
        }
    };
    let format = negotiate(&opening, &accept)?;
    let (sender, body) = body::channel();
    let encoder = ResultEncoder::new(opening, stream, format, cancellation);
    tokio::spawn(encoder.run(sender));
    let mut response = query_response(
        HeaderValue::from_static(format.content_type()),
        Body::new(body),
    );
    let headers = response.headers_mut();
    headers.insert(header::TRAILER, HeaderValue::from(SPARQL_ERROR));
    headers.insert(header::VARY, HeaderValue::from_static("accept"));
    Ok(response)
}

/// The client's preferred representation of the result `opening` begins.
fn negotiate(opening: &ResultItem, accept: &Accept) -> Result<ResultFormat, Problem> {
    let format = match opening {
        ResultItem::Variables(_) => {
            SolutionsFormat::for_select(accept).map(ResultFormat::Solutions)
        }
        ResultItem::Boolean(_) => SolutionsFormat::for_ask(accept).map(ResultFormat::Solutions),
        ResultItem::Graph => GraphFormat::negotiate(accept).map(ResultFormat::Graph),
        ResultItem::Solution(_) | ResultItem::Triple(_) => {
            return Err(Problem::new(
                StatusCode::BAD_GATEWAY,
                ProblemCode::MALFORMED_RESULT,
            ));
        }
    };
    format.ok_or_else(Problem::not_acceptable)
}
