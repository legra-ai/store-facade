use core::time::Duration;
use std::io;
use std::path::Path;

use futures_util::{
    StreamExt,
    stream,
};
use oxigraph::model::vocab::xsd;
use oxigraph::model::{
    Literal,
    NamedNodeRef,
    QuadRef,
};
use oxsdatatypes::DateTime;
use store_facade_model::vocabulary::{
    SF_LAST_PROBE_AT,
    SF_LAST_SUCCESSFUL_PROBE_AT,
    SF_PROBE_ERROR_CODE,
    SF_QUERY_READY,
};
use store_facade_model::{
    FacadeError,
    QueryReadiness,
    QueryTimeout,
    StoreIri,
};
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;

use crate::StoreFacade;
use crate::catalog::Catalog;
use crate::outage_history::{
    OutageHistory,
    Transition,
};

const PROBE_INTERVAL: Duration = Duration::from_secs(2);
const PROBE_TIMEOUT: Duration = Duration::from_secs(2);
const PROBE_CONCURRENCY: usize = 8;
const GRAPH: NamedNodeRef<'static> =
    NamedNodeRef::new_unchecked("https://ns.legra.ai/store-facade/catalog/readiness");
const QUERY_READY: NamedNodeRef<'static> = NamedNodeRef::new_unchecked(SF_QUERY_READY);
const LAST_PROBE_AT: NamedNodeRef<'static> = NamedNodeRef::new_unchecked(SF_LAST_PROBE_AT);
const LAST_SUCCESSFUL_PROBE_AT: NamedNodeRef<'static> =
    NamedNodeRef::new_unchecked(SF_LAST_SUCCESSFUL_PROBE_AT);
const PROBE_ERROR_CODE: NamedNodeRef<'static> = NamedNodeRef::new_unchecked(SF_PROBE_ERROR_CODE);

impl<S: QueryReadiness> StoreFacade<S> {
    /// Loads and enables durable outage history before the facade starts
    /// serving.
    ///
    /// The history file is exclusively leased until the facade is dropped.
    ///
    /// # Errors
    ///
    /// Returns an error if the history cannot be locked, read, or loaded.
    pub async fn with_outage_history(mut self, path: impl AsRef<Path>) -> io::Result<Self> {
        let history =
            OutageHistory::open(path.as_ref(), self.stores.keys(), Self::MAX_STORES).await?;
        history
            .load_into(&self.catalog.dataset)
            .map_err(io::Error::other)?;
        self.catalog.outages = Some(Mutex::new(history));
        Ok(self)
    }

    /// Continuously refreshes the catalog's local readiness graph for
    /// configured stores.
    ///
    /// Run alongside the listener. Each probe has a deadline. Dropping this
    /// future cancels the current round through the supplied probe tokens.
    ///
    /// # Errors
    ///
    /// Returns an error if the local catalog cannot record an observation.
    pub async fn monitor_readiness(&self) -> Result<(), FacadeError> {
        let mut interval = tokio::time::interval(PROBE_INTERVAL);
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let deadline = QueryTimeout::try_from_duration(PROBE_TIMEOUT)?;
        loop {
            interval.tick().await;
            let mut observations = stream::iter(&self.stores)
                .map(|(iri, store)| async move { (iri, observe(store, deadline).await) })
                .buffer_unordered(PROBE_CONCURRENCY);
            while let Some((iri, outcome)) = observations.next().await {
                let now = DateTime::now();
                let transition = if let Some(history) = &self.catalog.outages {
                    history
                        .lock()
                        .await
                        .record(iri, now, &outcome)
                        .await
                        .map_err(|error| {
                            FacadeError::backend(format!(
                                "could not persist catalog outage history: {error}"
                            ))
                        })?
                } else {
                    None
                };
                self.catalog.record_probe(iri, &outcome, now, transition)?;
            }
        }
    }
}

async fn observe(store: &impl QueryReadiness, deadline: QueryTimeout) -> Result<(), FacadeError> {
    let cancellation = CancellationToken::new();
    let _cancel_on_drop = cancellation.clone().drop_guard();
    tokio::time::timeout(
        deadline.as_duration(),
        store.probe_query(deadline, cancellation),
    )
    .await
    .map_err(|_| FacadeError::Timeout)?
}

impl Catalog {
    fn record_probe(
        &self,
        iri: &StoreIri,
        outcome: &Result<(), FacadeError>,
        now: DateTime,
        transition: Option<Transition>,
    ) -> Result<(), FacadeError> {
        let storage_error =
            |_| FacadeError::backend("the catalog could not record a readiness observation");
        let mut transaction = self.dataset.start_transaction().map_err(storage_error)?;
        let subject = NamedNodeRef::new_unchecked(iri.as_str());
        let now = Literal::new_typed_literal(now.to_string(), xsd::DATE_TIME);

        for predicate in [
            QUERY_READY,
            LAST_PROBE_AT,
            LAST_SUCCESSFUL_PROBE_AT,
            PROBE_ERROR_CODE,
        ] {
            if predicate == LAST_SUCCESSFUL_PROBE_AT && outcome.is_err() {
                continue;
            }
            // The monitor owns this graph and writes at most one value per
            // predicate and store.
            let previous = transaction
                .quads_for_pattern(
                    Some(subject.into()),
                    Some(predicate),
                    None,
                    Some(GRAPH.into()),
                )
                .next()
                .transpose()
                .map_err(storage_error)?;
            if let Some(previous) = previous {
                transaction.remove(previous.as_ref());
            }
        }

        let ready = Literal::from(outcome.is_ok());
        transaction.insert(QuadRef::new(subject, QUERY_READY, ready.as_ref(), GRAPH));
        transaction.insert(QuadRef::new(subject, LAST_PROBE_AT, now.as_ref(), GRAPH));
        match outcome {
            Ok(()) => transaction.insert(QuadRef::new(
                subject,
                LAST_SUCCESSFUL_PROBE_AT,
                now.as_ref(),
                GRAPH,
            )),
            Err(error) => {
                let code = Literal::new_simple_literal(error.code().as_str());
                transaction.insert(QuadRef::new(
                    subject,
                    PROBE_ERROR_CODE,
                    code.as_ref(),
                    GRAPH,
                ));
            }
        }
        if let Some(transition) = transition {
            transition.apply(&mut transaction, iri)?;
        }
        transaction.commit().map_err(storage_error)
    }
}
