use std::vec;

use oxigraph::model::Quad;
use tokio::io::AsyncRead;
use tokio::sync::mpsc::{
    self,
    Receiver,
    Sender,
};

use super::batch::Batch;
use super::document::Document;
use super::error::{
    DocumentError,
    LoadStop,
};

/// Batches between the document and the loader.
const BATCHES: usize = 2;

/// What crosses the channel. A channel that closes without [`Self::End`]
/// carried an incomplete document, which must not be committed.
enum Message {
    Quads(Batch),
    End,
}

/// The document's end of a load.
pub(super) struct QuadSender(Sender<Message>);

/// The loader's end of a load.
pub(super) struct QuadFeed {
    receiver: Receiver<Message>,
    current: vec::IntoIter<Quad>,
    ended: bool,
}

impl QuadFeed {
    /// The text a loader may collect before it hands the quads to the store.
    /// Oxigraph's loader counts quads only, up to a million at a time.
    pub(super) const SEGMENT_BYTES: usize = 128 * 1024 * 1024;

    pub(super) fn channel() -> (QuadSender, Self) {
        let (sender, receiver) = mpsc::channel(BATCHES);
        let feed = Self {
            receiver,
            // bounded: the quads of one batch.
            current: Vec::new().into_iter(),
            ended: false,
        };
        (QuadSender(sender), feed)
    }

    /// Whether the whole document was delivered.
    pub(super) const fn has_ended(&self) -> bool {
        self.ended
    }

    /// The next quads, up to about `text_bytes` of text, for one bulk-load
    /// step. Blocks its thread while the document has none ready.
    pub(super) const fn segment(&mut self, text_bytes: usize) -> Segment<'_> {
        Segment {
            feed: self,
            remaining: text_bytes,
        }
    }
}

/// See [`QuadFeed::segment`].
pub(super) struct Segment<'a> {
    feed: &'a mut QuadFeed,
    remaining: usize,
}

impl Iterator for Segment<'_> {
    type Item = Result<Quad, LoadStop>;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            if let Some(quad) = self.feed.current.next() {
                return Some(Ok(quad));
            }
            if self.feed.ended || self.remaining == 0 {
                return None;
            }
            match self.feed.receiver.blocking_recv() {
                Some(Message::Quads(batch)) => {
                    self.remaining = self.remaining.saturating_sub(batch.text_bytes());
                    self.feed.current = batch.into_quads();
                }
                Some(Message::End) => self.feed.ended = true,
                None => return Some(Err(LoadStop::Abandoned)),
            }
        }
    }
}

impl QuadSender {
    /// Reads `document` to its end, waiting while the loader is behind.
    ///
    /// Returns early, without an error, once the loader has stopped: it
    /// reports why.
    pub(super) async fn send_all<R: AsyncRead + Unpin>(
        self,
        mut document: Document<R>,
    ) -> Result<(), DocumentError> {
        let mut batch = Batch::default();
        while let Some(quad) = document.next().await? {
            batch.push(quad);
            if batch.is_full() && !self.send(Message::Quads(batch.take())).await {
                return Ok(());
            }
        }
        if batch.is_empty() || self.send(Message::Quads(batch)).await {
            self.send(Message::End).await;
        }
        Ok(())
    }

    /// Whether the loader is still there.
    async fn send(&self, message: Message) -> bool {
        self.0.send(message).await.is_ok()
    }
}
