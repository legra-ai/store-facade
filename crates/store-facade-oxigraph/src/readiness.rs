use core::future::poll_fn;
use core::pin::Pin;

use futures_core::Stream;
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
    OxigraphStore,
    ResultItem,
};

impl QueryReadiness for OxigraphStore {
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
        let mut results = self.query(request, cancellation).await?;
        validate_probe(&mut results).await
    }
}

async fn validate_probe(
    results: &mut (impl Stream<Item = Result<ResultItem, FacadeError>> + Unpin),
) -> Result<(), FacadeError> {
    match poll_fn(|context| Pin::new(&mut *results).poll_next(context)).await {
        Some(Ok(ResultItem::Boolean(_))) => {}
        Some(Err(error)) => return Err(error),
        _ => return Err(FacadeError::backend("query probe did not return a boolean")),
    }
    match poll_fn(|context| Pin::new(&mut *results).poll_next(context)).await {
        None => Ok(()),
        Some(Err(error)) => Err(error),
        Some(Ok(_)) => Err(FacadeError::backend("query probe returned extra results")),
    }
}

#[cfg(test)]
mod tests {
    use futures_util::stream;

    use super::*;

    #[tokio::test]
    async fn rejects_a_late_error_after_a_boolean() {
        let mut results = stream::iter([Ok(ResultItem::Boolean(false)), Err(FacadeError::Timeout)]);
        assert_eq!(
            validate_probe(&mut results).await,
            Err(FacadeError::Timeout)
        );
    }

    #[tokio::test]
    async fn rejects_a_stream_without_a_boolean() {
        let mut results = stream::empty();
        assert!(matches!(
            validate_probe(&mut results).await,
            Err(FacadeError::Backend { .. })
        ));
    }
}
