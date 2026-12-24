use std::io::{
    self,
    Write,
};

use axum::http::{
    HeaderValue,
    StatusCode,
};
use axum::response::Response;
use oxigraph::sparql::results::{
    QueryResultsFormat,
    QueryResultsSerializer,
};
use oxigraph::sparql::{
    QueryResults,
    SparqlEvaluator,
};
use store_facade_model::{
    FacadeError,
    QueryDataset,
    QueryText,
};

use super::graph_triple::GraphTriple;
use super::problem::Problem;
use super::problem_code::ProblemCode;
use super::query::query_response;
use super::query_request::QueryParameters;
use super::requirements::QueryFeatures;
use crate::catalog::Catalog;

const MAX_RESULT_BYTES: usize = 1024 * 1024;

pub(super) async fn query(
    catalog: &Catalog,
    text: QueryText,
    parameters: QueryParameters,
    accept: Option<HeaderValue>,
) -> Result<Response, Problem> {
    if !parameters.dataset.is_empty() {
        return Err(Problem::new(
            StatusCode::BAD_REQUEST,
            ProblemCode::CATALOG_DATASET_SELECTION,
        ));
    }
    let request = QueryFeatures::read(&text)
        .and_then(|features| {
            features.request(catalog.description.iri().clone(), text, QueryDataset::new())
        })
        .map_err(Problem::from_query)?;
    request
        .check_against(&catalog.description)
        .map_err(Problem::from_query)?;
    let text = request.text().clone();
    let slot = catalog
        .query_slots
        .clone()
        .try_acquire_owned()
        .map_err(|_| Problem::new(StatusCode::SERVICE_UNAVAILABLE, ProblemCode::CATALOG_BUSY))?;
    let dataset = catalog.dataset.clone();
    let cancellation = oxigraph::sparql::CancellationToken::new();
    let guard = CancelOnDrop(cancellation.clone());
    let work = tokio::task::spawn_blocking(move || {
        let _slot = slot;
        let query = SparqlEvaluator::new()
            .with_cancellation_token(cancellation)
            .parse_query(text.as_str())
            .map_err(|_| {
                Problem::new(
                    StatusCode::BAD_REQUEST,
                    FacadeError::CODE_INVALID_QUERY.into(),
                )
            })?;
        let results = query
            .on_store(&dataset)
            .execute()
            .map_err(|_| evaluation_error())?;
        let (content_type, body) = encode(results, accept.as_ref())?;
        Ok(query_response(
            HeaderValue::from_static(content_type),
            body.0.into(),
        ))
    });
    let result = tokio::time::timeout(core::time::Duration::from_secs(5), work)
        .await
        .map_err(|_| {
            Problem::new(
                StatusCode::GATEWAY_TIMEOUT,
                FacadeError::CODE_TIMEOUT.into(),
            )
        })?
        .map_err(|_| evaluation_error())?;
    drop(guard);
    result
}

struct CancelOnDrop(oxigraph::sparql::CancellationToken);

impl Drop for CancelOnDrop {
    fn drop(&mut self) {
        self.0.cancel();
    }
}

fn encode(
    results: QueryResults<'_>,
    accept: Option<&HeaderValue>,
) -> Result<(&'static str, ResultBytes), Problem> {
    let json = "application/sparql-results+json";
    let ntriples = "application/n-triples";
    let serializer = QueryResultsSerializer::from_format(QueryResultsFormat::Json);
    let mut out = ResultBytes::default();

    if matches!(results, QueryResults::Graph(_)) {
        check_accept(accept, ntriples)?;
    } else {
        check_accept(accept, json)?;
    }

    let write_error = |error: io::Error| {
        if error.kind() == io::ErrorKind::FileTooLarge {
            Problem::new(
                StatusCode::PAYLOAD_TOO_LARGE,
                ProblemCode::CATALOG_RESULT_TOO_LARGE,
            )
        } else {
            evaluation_error()
        }
    };
    let content_type = match results {
        QueryResults::Boolean(value) => {
            serializer
                .serialize_boolean_to_writer(&mut out, value)
                .map_err(write_error)?;
            json
        }
        QueryResults::Solutions(rows) => {
            // bounded: projected variables are limited by the capped query
            // input.
            let mut writer = serializer
                .serialize_solutions_to_writer(&mut out, rows.variables().to_vec())
                .map_err(write_error)?;
            for row in rows {
                writer
                    .serialize(&row.map_err(|_| evaluation_error())?)
                    .map_err(write_error)?;
            }
            writer.finish().map_err(write_error)?;
            json
        }
        QueryResults::Graph(triples) => {
            let encoder = GraphTriple::line_encoder();
            // bounded: the line of one triple, which the store holds already.
            let mut line = Vec::new();
            for triple in triples {
                let triple = triple.map_err(|_| evaluation_error())?;
                let triple = GraphTriple::try_new(&triple).map_err(|_| evaluation_error())?;
                let triple = triple.line_view().map_err(|_| evaluation_error())?;
                line.clear();
                encoder
                    .encode_ntriple(triple, &mut line)
                    .map_err(|_| evaluation_error())?;
                out.write_all(&line).map_err(write_error)?;
            }
            ntriples
        }
    };
    Ok((content_type, out))
}

fn check_accept(accept: Option<&HeaderValue>, content_type: &str) -> Result<(), Problem> {
    let (kind, _) = content_type.split_once('/').expect("known media type");
    if let Some(accept) = accept {
        let accepted = accept.to_str().is_ok_and(|value| {
            value
                .split(',')
                .filter_map(|item| item.trim().parse::<mime::Mime>().ok())
                .filter(|item| {
                    (item.type_() == kind || item.type_() == "*")
                        && (item.subtype() == "*"
                            || item.essence_str().eq_ignore_ascii_case(content_type))
                })
                .max_by_key(|item| {
                    (
                        u8::from(item.type_() != "*"),
                        u8::from(item.subtype() != "*"),
                    )
                })
                .is_some_and(|item| {
                    item.get_param("q").is_none_or(|q| {
                        q.as_str()
                            .parse::<f32>()
                            .is_ok_and(|value| value > 0.0 && value <= 1.0)
                    })
                })
        });
        if !accepted {
            return Err(Problem::not_acceptable());
        }
    }
    Ok(())
}

fn evaluation_error() -> Problem {
    Problem::new(StatusCode::BAD_REQUEST, ProblemCode::CATALOG_QUERY_FAILED)
}

#[derive(Default)]
struct ResultBytes(Vec<u8>);

impl Write for ResultBytes {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        // bounded: a catalog response is capped at MAX_RESULT_BYTES.
        if bytes.len() > MAX_RESULT_BYTES - self.0.len() {
            return Err(io::ErrorKind::FileTooLarge.into());
        }
        self.0.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
