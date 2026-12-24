//! A streamed result holds a constant amount of memory however many rows it
//! has: the peak heap above the pre-query baseline stays flat from 20,000 to
//! 200,000 rows.

use core::fmt::Write;

use axum::Router;
use axum::body::Body;
use axum::http::{
    Request,
    StatusCode,
};
use futures_util::StreamExt;
use http_body_util::BodyExt;
use peak_alloc::PeakAlloc;
use rdf_structural_model::LanguageTag;
use store_facade::StoreFacade;
use store_facade::http::oxigraph_router;
use store_facade_model::vocabulary::SPARQL11_UPDATE;
use store_facade_model::{
    ImplementationName,
    LabelText,
    QueryLanguage,
    QueryRequest,
    QueryText,
    StoreBinding,
    StoreIri,
    StoreLabel,
    StoreLabels,
    StoreSlug,
};
use store_facade_oxigraph::{
    OxigraphBinder,
    OxigraphConfig,
    OxigraphStorage,
    OxigraphStore,
};
use tokio_util::sync::CancellationToken;
use tower::ServiceExt;

#[global_allocator]
static ALLOCATOR: PeakAlloc = PeakAlloc;

const STORE: &str = "https://example.org/stores/rows";
const CHUNK: usize = 10_000;

fn binding() -> StoreBinding<OxigraphConfig> {
    let mut labels = StoreLabels::new();
    labels
        .insert(StoreLabel::new(
            LanguageTag::try_new("en".to_owned()).unwrap(),
            LabelText::try_new("Rows").unwrap(),
        ))
        .unwrap();
    StoreBinding::try_new(
        StoreIri::try_new(STORE).unwrap(),
        StoreSlug::try_new("rows").unwrap(),
        labels,
        ImplementationName::try_new(OxigraphBinder::IMPLEMENTATION).unwrap(),
        OxigraphConfig::new(OxigraphStorage::InMemory),
    )
    .unwrap()
}

/// A store of `rows` triples, inserted `CHUNK` at a time.
async fn seeded(rows: usize) -> StoreFacade<OxigraphStore> {
    let facade = StoreFacade::bind(&OxigraphBinder, [binding()]).unwrap();
    for start in (0..rows).step_by(CHUNK) {
        let mut update = String::from("INSERT DATA {\n");
        for index in start..(start + CHUNK).min(rows) {
            writeln!(
                update,
                "<urn:row:{index}> <urn:p> \"value number {index}\" ."
            )
            .unwrap();
        }
        update.push('}');
        let request = QueryRequest::new(
            StoreIri::try_new(STORE).unwrap(),
            QueryLanguage::try_from(SPARQL11_UPDATE).unwrap(),
            QueryText::try_new(update).unwrap(),
        );
        let mut applied = facade
            .query(request, CancellationToken::new())
            .await
            .unwrap();
        while let Some(item) = applied.next().await {
            item.unwrap();
        }
    }
    facade
}

const SELECT: &str = "SELECT%20%3Fs%20%3Fo%20%7B%20%3Fs%20%3Curn%3Ap%3E%20%3Fo%20%7D";
/// The engine remembers up to 1,048,576 emitted triples to leave out
/// duplicates, except those with a blank node subject. A fresh blank node per
/// row therefore measures the encoder alone.
const CONSTRUCT: &str = "CONSTRUCT%20%7B%20%5B%5D%20%3Curn%3Ap%3E%20%3Fo%20%7D%20WHERE%20%7B%20%3Fs%20%3Curn%3Ap%3E%20%3Fo%20%7D";

/// A query over every row, a format for its result, and the lines that the
/// result has besides one per row.
const RESULTS: [(&str, &str, usize); 3] = [
    (SELECT, "text/tab-separated-values", 1),
    (CONSTRUCT, "application/n-triples", 0),
    (CONSTRUCT, "text/turtle", 0),
];

/// Streams every row and returns the peak heap growth above the baseline
/// taken just before the request.
async fn peak_growth(router: &Router, rows: usize, result: (&str, &str, usize)) -> usize {
    let (query, accept, extra_lines) = result;
    let request = Request::get(format!("/store/rows/sparql?query={query}"))
        .header("accept", accept)
        .body(Body::empty())
        .unwrap();
    ALLOCATOR.reset_peak_usage();
    let baseline = ALLOCATOR.current_usage();
    let response = router.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let mut body = response.into_body();
    let mut lines = 0;
    while let Some(frame) = body.frame().await {
        if let Ok(data) = frame.unwrap().into_data() {
            lines += data.split(|byte| *byte == b'\n').count() - 1;
        }
    }
    assert_eq!(lines, rows + extra_lines, "{accept}: every row");
    ALLOCATOR.peak_usage().saturating_sub(baseline)
}

#[tokio::test]
async fn memory_stays_flat_as_rows_grow_tenfold() {
    let few = oxigraph_router(seeded(20_000).await);
    let many = oxigraph_router(seeded(200_000).await);
    for result in RESULTS {
        let small = peak_growth(&few, 20_000, result).await;
        let large = peak_growth(&many, 200_000, result).await;
        println!(
            "{}: {small} bytes for 20,000 rows, {large} bytes for 200,000 rows",
            result.1
        );
        assert!(large < 1024 * 1024, "{large} bytes for 200,000 rows");
        assert!(
            large <= small + 256 * 1024,
            "growth rose from {small} to {large} bytes with ten times the rows"
        );
    }
}
