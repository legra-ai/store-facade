use futures_util::StreamExt;
use reqwest::header::HeaderValue;
use serde::Deserialize;
use store_facade_model::vocabulary::SPARQL11_QUERY;
use store_facade_model::{
    FacadeError,
    QueryLanguage,
    QueryReadiness,
    QueryRequest,
    QueryStore,
    QueryText,
    QueryTimeout,
};
use tokio_util::sync::CancellationToken;

use crate::{
    SparqlHttpOptions,
    SparqlHttpStore,
};

const MAX_PROBE_BYTES: usize = 16 * 1024;
const RESULTS_JSON: &str = "application/sparql-results+json";

#[derive(Deserialize)]
struct AskResult {
    boolean: bool,
}

impl QueryReadiness for SparqlHttpStore {
    async fn probe_query(
        &self,
        timeout: QueryTimeout,
        cancellation: CancellationToken,
    ) -> Result<(), FacadeError> {
        let request = QueryRequest::new(
            self.description().iri().clone(),
            QueryLanguage::try_from(SPARQL11_QUERY)?,
            QueryText::try_new("ASK { ?subject ?predicate ?object }")?,
        )
        .with_timeout(timeout);
        let accept = HeaderValue::from_static(RESULTS_JSON);
        let (media, mut body) = self
            .query_protocol(
                &request,
                SparqlHttpOptions {
                    accept: Some(&accept),
                },
                cancellation,
            )
            .await?
            .into_parts();
        let is_json = media
            .to_str()
            .ok()
            .and_then(|value| value.parse::<mime::Mime>().ok())
            .is_some_and(|value| value.essence_str() == RESULTS_JSON);
        if !is_json {
            return Err(FacadeError::UnsupportedResultFormat);
        }
        // bounded: the probe accepts at most MAX_PROBE_BYTES for one ASK
        // document.
        let mut bytes = Vec::new();
        while let Some(chunk) = body.next().await {
            let chunk = chunk?;
            if chunk.len() > MAX_PROBE_BYTES - bytes.len() {
                return Err(FacadeError::backend(
                    "query probe response exceeded its size limit",
                ));
            }
            bytes.extend_from_slice(&chunk);
        }
        // Both values prove the backend executed the read-only query.
        let AskResult { boolean: _answer } = serde_json::from_slice(&bytes)
            .map_err(|_| FacadeError::backend("query probe did not return an ASK result"))?;
        Ok(())
    }
}
