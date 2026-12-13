use core::convert::Infallible;
use core::pin::Pin;
use core::task::{
    Context,
    Poll,
    ready,
};
use std::io;

use axum::body::Bytes;
use axum::http::{
    HeaderMap,
    HeaderName,
    HeaderValue,
};
use http_body::{
    Body,
    Frame,
    SizeHint,
};
use tokio::io::AsyncWrite;
use tokio::sync::mpsc::{
    self,
    Receiver,
    Sender,
};
use tokio_util::sync::PollSender;

use super::problem_code::ProblemCode;

/// The trailer that reports a failure after the response headers were sent.
pub(super) const SPARQL_ERROR: HeaderName = HeaderName::from_static("sparql-error");

/// Frames between the encoder and the client: each holds one written chunk,
/// usually one row, so at most this many chunks are buffered.
const FRAMES: usize = 16;

/// Opens the bounded channel between one response's encoder and its body.
pub(super) fn channel() -> (FrameSender, ResultBody) {
    let (sender, receiver) = mpsc::channel(FRAMES);
    (FrameSender(sender), ResultBody(receiver))
}

/// A streamed response body; it ends when the encoder finishes, fails with a
/// `Sparql-Error` trailer, or goes away.
pub(super) struct ResultBody(Receiver<Frame<Bytes>>);

impl Body for ResultBody {
    type Data = Bytes;
    type Error = Infallible;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, Infallible>>> {
        self.0.poll_recv(context).map(|frame| frame.map(Ok))
    }

    fn size_hint(&self) -> SizeHint {
        SizeHint::default()
    }
}

/// The encoder's end of the channel.
pub(super) struct FrameSender(Sender<Frame<Bytes>>);

impl FrameSender {
    /// A writer whose every write waits for room in the channel.
    pub(super) fn writer(&self) -> ChunkWriter {
        ChunkWriter(PollSender::new(self.0.clone()))
    }

    /// Resolves once the client has gone away.
    pub(super) async fn closed(&self) {
        self.0.closed().await;
    }

    /// Ends the body early with a `Sparql-Error` trailer naming `code`.
    pub(super) async fn fail(self, code: ProblemCode) {
        let mut trailers = HeaderMap::with_capacity(1);
        trailers.insert(SPARQL_ERROR, HeaderValue::from_static(code.as_str()));
        // The client may already be gone; there is nobody left to tell.
        let _ = self.0.send(Frame::trailers(trailers)).await;
    }
}

/// An [`AsyncWrite`] that turns each write into one body frame, waiting
/// while the channel is full.
pub(super) struct ChunkWriter(PollSender<Frame<Bytes>>);

impl AsyncWrite for ChunkWriter {
    fn poll_write(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        if bytes.is_empty() {
            return Poll::Ready(Ok(0));
        }
        let gone = |_| io::Error::from(io::ErrorKind::BrokenPipe);
        ready!(self.0.poll_reserve(context)).map_err(gone)?;
        self.0
            .send_item(Frame::data(Bytes::copy_from_slice(bytes)))
            .map_err(gone)?;
        Poll::Ready(Ok(bytes.len()))
    }

    fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.0.close();
        Poll::Ready(Ok(()))
    }
}
