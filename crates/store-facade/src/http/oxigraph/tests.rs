//! Back-pressure, cancellation and trailers of the result encoder.

use core::pin::Pin;
use core::task::{
    Context,
    Poll,
};
use core::time::Duration;
use std::sync::Arc;
use std::sync::atomic::{
    AtomicBool,
    AtomicU64,
    Ordering,
};

use axum::body::Bytes;
use axum::http::HeaderValue;
use futures_core::Stream;
use http_body::{
    Body,
    Frame,
};
use store_facade_model::FacadeError;
use store_facade_oxigraph::model::{
    Literal,
    Term,
    Variable,
};
use store_facade_oxigraph::{
    QuerySolution,
    ResultItem,
};
use tokio_util::sync::CancellationToken;

use super::super::body::{
    ResultBody,
    SPARQL_ERROR,
    channel,
};
use super::super::result_format::{
    ResultFormat,
    SolutionsFormat,
};
use super::encoder::ResultEncoder;

/// What the encoder did to a synthetic store stream.
#[derive(Default)]
struct Observed {
    polled: AtomicU64,
    dropped: AtomicBool,
}

/// A store stream of `rows` solutions, then `ending`, or pending forever
/// after `stall_after` rows.
struct Rows {
    variables: Arc<[Variable]>,
    count: u64,
    ending: Option<FacadeError>,
    stall_after: Option<u64>,
    observed: Arc<Observed>,
}

impl Rows {
    fn new(rows: u64, observed: &Arc<Observed>) -> Self {
        Self {
            variables: [Variable::new_unchecked("n")].into(),
            count: rows,
            ending: None,
            stall_after: None,
            observed: Arc::clone(observed),
        }
    }
}

impl Stream for Rows {
    type Item = Result<ResultItem, FacadeError>;

    fn poll_next(mut self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        let index = self.observed.polled.fetch_add(1, Ordering::SeqCst);
        if self.stall_after.is_some_and(|stall| index >= stall) {
            return Poll::Pending;
        }
        if index < self.count {
            let term = Term::from(Literal::from(i64::try_from(index).unwrap_or(i64::MAX)));
            let solution = QuerySolution::from((Arc::clone(&self.variables), vec![Some(term)]));
            return Poll::Ready(Some(Ok(ResultItem::Solution(solution))));
        }
        Poll::Ready(self.ending.take().map(Err))
    }
}

impl Drop for Rows {
    fn drop(&mut self) {
        self.observed.dropped.store(true, Ordering::SeqCst);
    }
}

fn start(rows: Rows, cancellation: &CancellationToken) -> ResultBody {
    let opening = ResultItem::Variables(Arc::clone(&rows.variables));
    let format = ResultFormat::Solutions(SolutionsFormat::Tsv);
    let encoder = ResultEncoder::new(opening, rows, format, cancellation.clone());
    let (sender, body) = channel();
    tokio::spawn(encoder.run(sender));
    body
}

async fn next_frame(body: &mut ResultBody) -> Option<Frame<Bytes>> {
    core::future::poll_fn(|context| Pin::new(&mut *body).poll_frame(context))
        .await
        .map(|frame| frame.unwrap_or_else(|never| match never {}))
}

async fn settle() {
    tokio::time::sleep(Duration::from_millis(50)).await;
}

#[tokio::test]
async fn an_unread_body_holds_the_store_at_the_channel() {
    let observed = Arc::new(Observed::default());
    let mut body = start(Rows::new(1_000_000, &observed), &CancellationToken::new());
    settle().await;
    let ahead = observed.polled.load(Ordering::SeqCst);
    // The header frame and one frame per row fill the channel; one more
    // row waits in the blocked write.
    assert!(ahead <= 20, "{ahead} rows read ahead of an idle client");
    for _ in 0..100 {
        assert!(
            next_frame(&mut body)
                .await
                .is_some_and(|frame| frame.is_data())
        );
    }
    settle().await;
    let read = observed.polled.load(Ordering::SeqCst);
    assert!(read <= 120, "{read} rows read after 100 frames");
}

#[tokio::test]
async fn dropping_the_body_cancels_and_releases_the_store() {
    let observed = Arc::new(Observed::default());
    let cancellation = CancellationToken::new();
    let mut body = start(Rows::new(1_000_000, &observed), &cancellation);
    assert!(next_frame(&mut body).await.is_some());
    drop(body);
    settle().await;
    assert!(cancellation.is_cancelled());
    assert!(observed.dropped.load(Ordering::SeqCst));
    assert!(observed.polled.load(Ordering::SeqCst) < 100);
}

#[tokio::test]
async fn a_client_leaving_a_stalled_query_cancels_it() {
    let observed = Arc::new(Observed::default());
    let cancellation = CancellationToken::new();
    let mut rows = Rows::new(1_000_000, &observed);
    rows.stall_after = Some(3);
    let mut body = start(rows, &cancellation);
    assert!(next_frame(&mut body).await.is_some());
    settle().await;
    assert!(!cancellation.is_cancelled());
    drop(body);
    settle().await;
    assert!(cancellation.is_cancelled());
    assert!(observed.dropped.load(Ordering::SeqCst));
}

#[tokio::test]
async fn a_failure_after_the_headers_ends_the_body_with_a_trailer() {
    let observed = Arc::new(Observed::default());
    let mut rows = Rows::new(3, &observed);
    rows.ending = Some(FacadeError::Timeout);
    let mut body = start(rows, &CancellationToken::new());
    // bounded: a header and three rows.
    let mut text = Vec::new();
    let trailers = loop {
        let frame = next_frame(&mut body).await.expect("a frame before the end");
        match frame.into_data() {
            Ok(data) => text.extend_from_slice(&data),
            Err(frame) => break frame.into_trailers().expect("trailers"),
        }
    };
    assert_eq!(text, b"?n\n0\n1\n2\n");
    assert_eq!(
        trailers.get(SPARQL_ERROR).map(HeaderValue::as_bytes),
        Some(FacadeError::CODE_TIMEOUT.as_str().as_bytes())
    );
    assert!(next_frame(&mut body).await.is_none());
}

#[tokio::test]
async fn a_complete_result_has_no_trailer() {
    let observed = Arc::new(Observed::default());
    let mut body = start(Rows::new(2, &observed), &CancellationToken::new());
    // bounded: a header and two rows.
    let mut frames = Vec::new();
    while let Some(frame) = next_frame(&mut body).await {
        frames.push(frame);
    }
    assert!(frames.iter().all(Frame::is_data));
    assert_eq!(frames.len(), 3);
}
