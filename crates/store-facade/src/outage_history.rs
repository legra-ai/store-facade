use std::collections::{
    BTreeMap,
    BTreeSet,
    VecDeque,
};
use std::io;
use std::path::{
    Path,
    PathBuf,
};

use async_fs_io::{
    ExclusiveLock,
    acquire_exclusive_lock,
};
use oxigraph::model::vocab::{
    rdf,
    xsd,
};
use oxigraph::model::{
    Literal,
    NamedNode,
    NamedNodeRef,
    QuadRef,
    TermRef,
};
use oxigraph::store::{
    Store,
    Transaction,
};
use oxsdatatypes::DateTime;
use serde::{
    Deserialize,
    Serialize,
};
use store_facade_model::vocabulary::{
    SF_OBSERVED_STORE,
    SF_OUTAGE_TRANSITION,
    SF_TRANSITION_AT,
    SF_TRANSITION_ERROR_CODE,
    SF_TRANSITION_READY,
};
use store_facade_model::{
    FacadeError,
    StoreIri,
};
use tokio::fs::{
    self,
    File,
    OpenOptions,
};
use tokio::io::{
    AsyncReadExt,
    AsyncWriteExt,
};

const MAX_EVENTS: usize = 32;
const MAX_HISTORY_BYTES: usize = 4 * 1024 * 1024;
const VERSION: u8 = 1;
const GRAPH: NamedNodeRef<'static> =
    NamedNodeRef::new_unchecked("https://ns.legra.ai/store-facade/catalog/outages");

pub(crate) struct OutageHistory {
    path: PathBuf,
    snapshot: Snapshot,
    _lease: ExclusiveLock,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Snapshot {
    version: u8,
    sequence: u64,
    // bounded: one queue per configured store, each holding at most MAX_EVENTS entries.
    stores: BTreeMap<StoreIri, VecDeque<Event>>,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Event {
    sequence: u64,
    at: String,
    outcome: Outcome,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
enum Outcome {
    Failure { error_code: String },
    Recovery,
}

pub(crate) struct Transition {
    event: Event,
    expired: Option<u64>,
}

impl OutageHistory {
    pub(crate) async fn open<'a>(
        path: &Path,
        configured: impl IntoIterator<Item = &'a StoreIri>,
        max_stores: usize,
    ) -> io::Result<Self> {
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let filename = path
            .file_name()
            .ok_or_else(|| invalid("history requires a filename"))?;
        let path = fs::canonicalize(parent).await?.join(filename);
        let lease = acquire_exclusive_lock(path.with_added_extension("lock"))
            .await
            .map_err(io::Error::other)?;
        let mut snapshot = match File::open(&path).await {
            Ok(file) => {
                // bounded: read at most one byte past the file size limit.
                let mut bytes = Vec::new();
                file.take((MAX_HISTORY_BYTES + 1) as u64)
                    .read_to_end(&mut bytes)
                    .await?;
                if bytes.len() > MAX_HISTORY_BYTES {
                    return Err(invalid("outage history exceeds its size limit"));
                }
                serde_json::from_slice::<Snapshot>(&bytes).map_err(io::Error::other)?
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => Snapshot {
                version: VERSION,
                sequence: 0,
                stores: BTreeMap::new(),
            },
            Err(error) => return Err(error),
        };
        snapshot.validate(max_stores)?;
        // bounded: the facade supplies at most its configured store limit.
        let configured: BTreeSet<_> = configured.into_iter().collect();
        let before = snapshot.stores.len();
        snapshot.stores.retain(|iri, _| configured.contains(iri));
        let history = Self {
            path,
            snapshot,
            _lease: lease,
        };
        if history.snapshot.stores.len() != before {
            history.persist().await?;
        }
        Ok(history)
    }

    pub(crate) fn load_into(&self, dataset: &Store) -> Result<(), FacadeError> {
        let mut transaction = dataset.start_transaction().map_err(storage_error)?;
        transaction.clear_graph(GRAPH).map_err(storage_error)?;
        for (iri, events) in &self.snapshot.stores {
            for event in events {
                event.insert(&mut transaction, iri);
            }
        }
        transaction.commit().map_err(storage_error)
    }

    pub(crate) async fn record(
        &mut self,
        iri: &StoreIri,
        now: DateTime,
        outcome: &Result<(), FacadeError>,
    ) -> io::Result<Option<Transition>> {
        let Some(transition) = self.snapshot.record(iri, now, outcome)? else {
            return Ok(None);
        };
        self.persist().await?;
        Ok(Some(transition))
    }

    async fn persist(&self) -> io::Result<()> {
        // bounded: one snapshot of the capped store and transition counts.
        let bytes = serde_json::to_vec(&self.snapshot).map_err(io::Error::other)?;
        if bytes.len() > MAX_HISTORY_BYTES {
            return Err(invalid("outage history exceeds its size limit"));
        }
        self.replace_snapshot(&bytes).await
    }

    async fn replace_snapshot(&self, bytes: &[u8]) -> io::Result<()> {
        let staging = self.path.with_added_extension("pending");
        match fs::remove_file(&staging).await {
            Ok(()) => {}
            // A previous process may have stopped before renaming its staging file.
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&staging)
            .await?;
        file.write_all(bytes).await?;
        file.sync_all().await?;
        drop(file);
        fs::rename(staging, &self.path).await?;

        #[cfg(unix)]
        File::open(self.path.parent().expect("canonical history has a parent"))
            .await?
            .sync_all()
            .await?;
        Ok(())
    }
}

impl Snapshot {
    fn validate(&self, max_stores: usize) -> io::Result<()> {
        if self.version != VERSION || self.stores.len() > max_stores {
            return Err(invalid("unsupported outage history version or store count"));
        }
        // bounded: validated store count times the retained event limit.
        let mut seen = BTreeSet::new();
        for events in self.stores.values() {
            if events.is_empty() || events.len() > MAX_EVENTS {
                return Err(invalid("invalid outage history retention"));
            }
            let mut previous: Option<&Event> = None;
            for event in events {
                if event.sequence == 0
                    || event.sequence > self.sequence
                    || !seen.insert(event.sequence)
                    || event.at.parse::<DateTime>().is_err()
                    || previous.is_some_and(|old| {
                        old.sequence >= event.sequence
                            || old.outcome.ready() == event.outcome.ready()
                    })
                {
                    return Err(invalid("invalid outage history transition"));
                }
                previous = Some(event);
            }
        }
        Ok(())
    }

    fn record(
        &mut self,
        iri: &StoreIri,
        now: DateTime,
        outcome: &Result<(), FacadeError>,
    ) -> io::Result<Option<Transition>> {
        let was_ready = self
            .stores
            .get(iri)
            .and_then(VecDeque::back)
            .is_none_or(|event| event.outcome.ready());
        if was_ready == outcome.is_ok() {
            return Ok(None);
        }
        self.sequence = self
            .sequence
            .checked_add(1)
            .ok_or_else(|| invalid("outage history sequence exhausted"))?;
        let outcome = match outcome {
            Ok(()) => Outcome::Recovery,
            Err(error) => Outcome::Failure {
                error_code: error.code().as_str().to_owned(),
            },
        };
        let event = Event {
            sequence: self.sequence,
            at: now.to_string(),
            outcome,
        };
        let events = self.stores.entry(iri.clone()).or_default();
        let expired = if events.len() == MAX_EVENTS {
            events.pop_front().map(|event| event.sequence)
        } else {
            None
        };
        events.push_back(event.clone());
        Ok(Some(Transition { event, expired }))
    }
}

impl Outcome {
    const fn ready(&self) -> bool {
        matches!(self, Self::Recovery)
    }
}

impl Event {
    fn node(sequence: u64) -> NamedNode {
        NamedNode::new_unchecked(format!(
            "https://ns.legra.ai/store-facade/catalog/outages/{sequence}"
        ))
    }

    fn insert(&self, transaction: &mut Transaction<'_>, iri: &StoreIri) {
        let id = Self::node(self.sequence);
        let store = NamedNodeRef::new_unchecked(iri.as_str());
        let time = Literal::new_typed_literal(self.at.as_str(), xsd::DATE_TIME);
        let ready = Literal::from(self.outcome.ready());
        let mut put = |predicate, object: TermRef<'_>| {
            transaction.insert(QuadRef::new(&id, predicate, object, GRAPH));
        };
        put(
            rdf::TYPE,
            NamedNodeRef::new_unchecked(SF_OUTAGE_TRANSITION).into(),
        );
        put(NamedNodeRef::new_unchecked(SF_OBSERVED_STORE), store.into());
        put(
            NamedNodeRef::new_unchecked(SF_TRANSITION_AT),
            time.as_ref().into(),
        );
        put(
            NamedNodeRef::new_unchecked(SF_TRANSITION_READY),
            ready.as_ref().into(),
        );
        if let Outcome::Failure { error_code } = &self.outcome {
            let code = Literal::new_simple_literal(error_code.as_str());
            transaction.insert(QuadRef::new(
                &id,
                NamedNodeRef::new_unchecked(SF_TRANSITION_ERROR_CODE),
                code.as_ref(),
                GRAPH,
            ));
        }
    }
}

impl Transition {
    pub(crate) fn apply(
        self,
        transaction: &mut Transaction<'_>,
        iri: &StoreIri,
    ) -> Result<(), FacadeError> {
        if let Some(expired) = self.expired {
            let expired = Event::node(expired);
            // bounded: one expired transition has at most five quads.
            let quads = transaction
                .quads_for_pattern(
                    Some(expired.as_ref().into()),
                    None,
                    None,
                    Some(GRAPH.into()),
                )
                .collect::<Result<Vec<_>, _>>()
                .map_err(storage_error)?;
            for quad in quads {
                transaction.remove(quad.as_ref());
            }
        }
        self.event.insert(transaction, iri);
        Ok(())
    }
}

fn invalid(reason: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, reason)
}

fn storage_error(_: oxigraph::store::StorageError) -> FacadeError {
    FacadeError::backend("the catalog could not publish outage history")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deduplicates_probes_and_retains_only_recent_transitions() {
        let mut snapshot = Snapshot {
            version: VERSION,
            sequence: 0,
            stores: BTreeMap::new(),
        };
        let store = StoreIri::try_new("urn:store:example").unwrap();
        let now = DateTime::now();
        assert!(snapshot.record(&store, now, &Ok(())).unwrap().is_none());
        let failure = Err(FacadeError::Timeout);
        for _ in 0..MAX_EVENTS {
            assert!(snapshot.record(&store, now, &failure).unwrap().is_some());
            assert!(snapshot.record(&store, now, &failure).unwrap().is_none());
            assert!(snapshot.record(&store, now, &Ok(())).unwrap().is_some());
        }
        let retained = &snapshot.stores[&store];
        assert_eq!(retained.len(), MAX_EVENTS);
        assert_eq!(retained.front().unwrap().sequence, (MAX_EVENTS + 1) as u64);
        assert!(retained.back().unwrap().outcome.ready());
        snapshot.validate(1).unwrap();
    }
}
