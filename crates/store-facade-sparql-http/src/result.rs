use core::pin::Pin;
use core::task::{
    Context,
    Poll,
};

use bytes::Bytes;
use futures_core::Stream;
use futures_util::StreamExt;
use reqwest::header::HeaderValue;
use store_facade_model::{
    CancellableStream,
    FacadeError,
};

use crate::protocol::translate_transfer_error;

/// The remote response stream, driven by consumer demand.
pub struct SparqlHttpBody {
    chunks: Pin<Box<dyn Stream<Item = Result<Bytes, reqwest::Error>> + Send>>,
}

impl SparqlHttpBody {
    pub(crate) fn new(response: reqwest::Response) -> Self {
        Self {
            chunks: response.bytes_stream().boxed(),
        }
    }
}

impl Stream for SparqlHttpBody {
    type Item = Result<Bytes, FacadeError>;

    fn poll_next(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        self.chunks
            .as_mut()
            .poll_next(context)
            .map(|item| item.map(|item| item.map_err(|error| translate_transfer_error(&error))))
    }
}

/// A remote result with its negotiated media type.
pub struct SparqlHttpResult {
    content_type: HeaderValue,
    body: CancellableStream<SparqlHttpBody>,
}

impl SparqlHttpResult {
    pub(crate) const fn new(
        content_type: HeaderValue,
        body: CancellableStream<SparqlHttpBody>,
    ) -> Self {
        Self { content_type, body }
    }

    /// Returns the response media type and its cancellable byte stream.
    pub fn into_parts(self) -> (HeaderValue, CancellableStream<SparqlHttpBody>) {
        (self.content_type, self.body)
    }
}
