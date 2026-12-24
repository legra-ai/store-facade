//! Loading holds a bounded part of a document however large it is.

mod support;

use core::pin::Pin;
use core::task::{
    Context,
    Poll,
};
use std::io;

use peak_alloc::PeakAlloc;
use store_facade_oxigraph::{
    OxigraphConfig,
    OxigraphStorage,
    RdfFormat,
};
use tokio::io::{
    AsyncRead,
    ReadBuf,
};

#[global_allocator]
static ALLOCATOR: PeakAlloc = PeakAlloc;

const MIB: usize = 1024 * 1024;

/// One statement with a literal of 1 MiB, repeated: the store keeps a single
/// quad, so what grows with the document is what the load itself holds.
struct Repeated {
    line: Vec<u8>,
    offset: usize,
    remaining: usize,
}

impl Repeated {
    fn new(times: usize) -> Self {
        let mut line = b"<urn:s> <urn:p> \"".to_vec();
        line.resize(line.len() + MIB, b'x');
        line.extend_from_slice(b"\" .\n");
        let remaining = line.len() * times;
        Self {
            line,
            offset: 0,
            remaining,
        }
    }
}

impl AsyncRead for Repeated {
    fn poll_read(
        self: Pin<&mut Self>,
        _: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let this = self.get_mut();
        let rest = &this.line[this.offset..];
        let count = rest.len().min(buffer.remaining()).min(this.remaining);
        buffer.put_slice(&rest[..count]);
        this.offset = (this.offset + count) % this.line.len();
        this.remaining -= count;
        Poll::Ready(Ok(()))
    }
}

async fn peak_growth(mebibytes: usize) -> usize {
    let store = support::open(OxigraphConfig::new(OxigraphStorage::InMemory));
    let source = Repeated::new(mebibytes);
    ALLOCATOR.reset_peak_usage();
    let baseline = ALLOCATOR.current_usage();
    store
        .load(RdfFormat::NTriples, source)
        .await
        .expect("loads");
    ALLOCATOR.peak_usage().saturating_sub(baseline)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn memory_stays_flat_as_the_document_grows() {
    let small = peak_growth(144).await;
    let large = peak_growth(288).await;
    println!("peak growth: {small} bytes for 144 MiB, {large} bytes for 288 MiB");
    assert!(
        large <= small + 32 * MIB,
        "growth rose from {small} to {large} bytes with twice the document"
    );
}
