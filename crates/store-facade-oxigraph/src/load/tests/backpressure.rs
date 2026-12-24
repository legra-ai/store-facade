use core::pin::Pin;
use core::task::{
    Context,
    Poll,
};
use core::time::Duration;
use std::io;
use std::sync::Arc;
use std::sync::atomic::{
    AtomicUsize,
    Ordering,
};

use tokio::io::{
    AsyncRead,
    ReadBuf,
};

use super::super::RdfFormat;
use super::super::batch::Batch;
use super::super::document::Document;
use super::super::error::LoadStop;
use super::super::feed::QuadFeed;
use super::super::limits::DocumentLimits;

const LINE: &[u8] = b"<urn:subject> <urn:predicate> \"a literal of some length\" .\n";

/// `lines` copies of [`LINE`], counting the bytes handed out.
struct Lines {
    remaining: usize,
    offset: usize,
    delivered: Arc<AtomicUsize>,
}

impl Lines {
    fn new(lines: usize, delivered: &Arc<AtomicUsize>) -> Self {
        Self {
            remaining: lines * LINE.len(),
            offset: 0,
            delivered: Arc::clone(delivered),
        }
    }
}

impl AsyncRead for Lines {
    fn poll_read(
        mut self: Pin<&mut Self>,
        _: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        while buffer.remaining() > 0 && self.remaining > 0 {
            let rest = &LINE[self.offset..];
            let count = rest.len().min(buffer.remaining());
            buffer.put_slice(&rest[..count]);
            self.offset = (self.offset + count) % LINE.len();
            self.remaining -= count;
            self.delivered.fetch_add(count, Ordering::SeqCst);
        }
        Poll::Ready(Ok(()))
    }
}

/// A loader that stops taking quads stops the source, after the channel's
/// batches and the read-ahead.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_slow_loader_holds_the_source() {
    let delivered = Arc::new(AtomicUsize::new(0));
    let lines = 200_000;
    let document =
        Document::open(RdfFormat::NTriples, Lines::new(lines, &delivered)).expect("opens");
    let (sender, mut feed) = QuadFeed::channel();
    let sending = tokio::spawn(sender.send_all(document));
    tokio::time::sleep(Duration::from_millis(300)).await;

    // Two batches in the channel and one waiting to enter it.
    let ahead = 3 * Batch::QUADS * LINE.len() + 2 * DocumentLimits::READ_AHEAD.bytes();
    let read = delivered.load(Ordering::SeqCst);
    assert!(read <= ahead, "{read} bytes read ahead of a stopped loader");

    let taken = tokio::task::spawn_blocking(move || {
        let mut taken = 0;
        while !feed.has_ended() {
            // Small segments divide the document without losing a quad.
            for quad in feed.segment(100_000) {
                quad.expect("delivered");
                taken += 1;
            }
        }
        taken
    })
    .await
    .expect("taken");
    sending.await.expect("runs").expect("valid");
    assert_eq!(taken, lines);
}

/// A document whose reading was abandoned must not look complete.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_abandoned_document_is_not_an_ended_one() {
    let delivered = Arc::new(AtomicUsize::new(0));
    let document =
        Document::open(RdfFormat::NTriples, Lines::new(200_000, &delivered)).expect("opens");
    let (sender, mut feed) = QuadFeed::channel();
    let sending = tokio::spawn(sender.send_all(document));
    tokio::time::sleep(Duration::from_millis(50)).await;
    sending.abort();
    let stop = tokio::task::spawn_blocking(move || feed.segment(usize::MAX).find_map(Result::err))
        .await
        .expect("runs");
    assert!(matches!(stop, Some(LoadStop::Abandoned)), "{stop:?}");
}
