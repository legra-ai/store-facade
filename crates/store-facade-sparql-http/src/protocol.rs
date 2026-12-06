use core::time::Duration;

use iri_rfc3987::Iri;
use reqwest::StatusCode;
use reqwest::header::{
    self,
    HeaderValue,
};
use store_facade_model::{
    CancellableStream,
    FacadeError,
    QueryRequest,
    QueryTimeout,
};
use tokio_util::sync::CancellationToken;

use crate::{
    SparqlHttpBody,
    SparqlHttpResult,
    SparqlHttpStore,
};

const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);
const DEFAULT_ACCEPT: &str = "application/sparql-results+json, application/n-triples";

/// Optional dataset and media selectors for a SPARQL Protocol request.
#[derive(Default)]
pub struct SparqlHttpOptions<'a> {
    /// Graphs to use as the default graph.
    pub default_graphs: &'a [Iri<String>],
    /// Named graphs to make available to the query.
    pub named_graphs: &'a [Iri<String>],
    /// Accepted response formats. An absent value requests SPARQL Results JSON
    /// or N-Triples.
    pub accept: Option<&'a HeaderValue>,
}

impl SparqlHttpStore {
    /// Sends a SPARQL 1.1 query and returns the negotiated media type and
    /// cancellable byte stream.
    ///
    /// Bytes are forwarded in the format selected by the backend. The stream
    /// detects HTTP transfer errors. Consumers decode the SPARQL results or
    /// RDF graph representation.
    ///
    /// # Errors
    ///
    /// Returns errors for unsupported capabilities, cancellation, timeout, or a
    /// failed or malformed HTTP response.
    pub async fn query_protocol(
        &self,
        request: &QueryRequest,
        options: SparqlHttpOptions<'_>,
        cancellation: CancellationToken,
    ) -> Result<SparqlHttpResult, FacadeError> {
        request.check_against(&self.description)?;
        let response = self
            .start_query(request, options, cancellation.clone())
            .await?;
        Ok(SparqlHttpResult::new(
            response.content_type,
            CancellableStream::new(response.body, cancellation),
        ))
    }

    pub(crate) async fn start_query(
        &self,
        request: &QueryRequest,
        options: SparqlHttpOptions<'_>,
        cancellation: CancellationToken,
    ) -> Result<RemoteResponse, FacadeError> {
        let mut endpoint = self.endpoint.url();
        if !options.default_graphs.is_empty() || !options.named_graphs.is_empty() {
            let mut pairs = endpoint.query_pairs_mut();
            pairs.extend_pairs(
                options
                    .default_graphs
                    .iter()
                    .map(|graph| ("default-graph-uri", graph.as_str())),
            );
            pairs.extend_pairs(
                options
                    .named_graphs
                    .iter()
                    .map(|graph| ("named-graph-uri", graph.as_str())),
            );
        }
        let accept = options
            .accept
            .cloned()
            .unwrap_or_else(|| HeaderValue::from_static(DEFAULT_ACCEPT));
        let send = self
            .client
            .post(endpoint)
            .header(
                header::CONTENT_TYPE,
                "application/sparql-query; charset=utf-8",
            )
            .header(header::ACCEPT, accept)
            .timeout(
                request
                    .timeout()
                    .map_or(DEFAULT_TIMEOUT, QueryTimeout::as_duration),
            )
            .body(request.text().as_str().to_owned())
            .send();
        let response = tokio::select! {
            biased;
            () = cancellation.cancelled() => return Err(FacadeError::Cancelled),
            result = send => result.map_err(|error| translate_transfer_error(&error))?,
        };

        match response.status() {
            StatusCode::OK => {}
            StatusCode::BAD_REQUEST => {
                return Err(FacadeError::invalid_query(
                    "the query endpoint rejected the request",
                ));
            }
            StatusCode::NOT_ACCEPTABLE => return Err(FacadeError::UnsupportedResultFormat),
            StatusCode::REQUEST_TIMEOUT | StatusCode::GATEWAY_TIMEOUT => {
                return Err(FacadeError::Timeout);
            }
            _ => return Err(FacadeError::backend("the query endpoint returned an error")),
        }
        let headers = response.headers();
        let content_type = headers
            .get(header::CONTENT_TYPE)
            .filter(|value| supported_result_type(value))
            .ok_or_else(|| {
                FacadeError::backend("the query endpoint returned an unsupported result type")
            })?
            .clone();
        if headers
            .get(header::CONTENT_ENCODING)
            .is_some_and(|value| value != "identity")
        {
            return Err(FacadeError::backend(
                "the query endpoint returned an unsupported content encoding",
            ));
        }
        Ok(RemoteResponse {
            content_type,
            body: SparqlHttpBody::new(response),
        })
    }
}

pub(crate) struct RemoteResponse {
    pub(crate) content_type: HeaderValue,
    pub(crate) body: SparqlHttpBody,
}

fn supported_result_type(value: &HeaderValue) -> bool {
    let Some(media_type) = value
        .to_str()
        .ok()
        .and_then(|value| value.parse::<mime::Mime>().ok())
    else {
        return false;
    };
    matches!(
        media_type.essence_str(),
        "application/sparql-results+json"
            | "application/sparql-results+xml"
            | "text/csv"
            | "text/tab-separated-values"
            | "application/n-triples"
            | "text/turtle"
            | "application/rdf+xml"
            | "application/ld+json"
    )
}

pub(crate) fn translate_transfer_error(error: &reqwest::Error) -> FacadeError {
    if error.is_timeout() {
        FacadeError::Timeout
    } else {
        FacadeError::backend("the query endpoint transfer failed")
    }
}
