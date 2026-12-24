use core::pin::pin;

use oxigraph::store::Store;
use store_facade_model::FacadeError;
use tokio::io::AsyncRead;

use super::RdfFormat;
use super::document::Document;
use super::error::LoadStop;
use super::feed::QuadFeed;
use crate::error::ErrorTranslation;

/// Loads one document into a store, all of it or nothing.
pub(crate) struct LoadTask {
    store: Store,
}

impl LoadTask {
    pub(crate) const fn new(store: Store) -> Self {
        Self { store }
    }

    /// Reads `source` here and stores its quads on a blocking thread. A load
    /// that is dropped before the end of its document commits nothing.
    pub(crate) async fn run(
        self,
        format: RdfFormat,
        source: impl AsyncRead + Send,
    ) -> Result<(), FacadeError> {
        // The source is dropped once it is read, before the store commits.
        let (stored, read) = {
            let source = pin!(source);
            let document = Document::open(format, source)?;
            let (sender, feed) = QuadFeed::channel();
            let stored = tokio::task::spawn_blocking(move || self.store(feed));
            (stored, sender.send_all(document).await)
        };
        let stored = stored
            .await
            .map_err(|_| FacadeError::backend("the load task failed"))?;
        read?;
        match stored {
            Ok(()) => Ok(()),
            Err(LoadStop::Storage(error)) => Err(ErrorTranslation::from_storage(error)),
            Err(LoadStop::Abandoned) => Err(FacadeError::backend("the load was abandoned")),
        }
    }

    fn store(&self, mut feed: QuadFeed) -> Result<(), LoadStop> {
        let mut loader = self.store.bulk_loader();
        while !feed.has_ended() {
            loader.load_ok_quads::<_, LoadStop>(feed.segment(QuadFeed::SEGMENT_BYTES))?;
        }
        loader.commit().map_err(LoadStop::Storage)
    }
}
