//! Loading documents into a store: atomicity, separate blank nodes and errors.

mod support;

use core::time::Duration;
use std::io::Cursor;

use futures_util::StreamExt;
use store_facade_model::vocabulary::SPARQL11_QUERY;
use store_facade_model::{
    FacadeError,
    QueryLanguage,
    QueryRequest,
    QueryStore,
    QueryText,
    StoreIri,
};
use store_facade_oxigraph::{
    OxigraphConfig,
    OxigraphStorage,
    OxigraphStore,
    RdfFormat,
    ResultItem,
};
use tokio::io::AsyncReadExt;
use tokio_util::sync::CancellationToken;

async fn count(store: &OxigraphStore, pattern: &str) -> usize {
    let request = QueryRequest::new(
        StoreIri::try_new(support::STORE).expect("valid"),
        QueryLanguage::try_from(SPARQL11_QUERY).expect("a language"),
        QueryText::try_new(format!("SELECT DISTINCT * WHERE {{ {pattern} }}")).expect("non-empty"),
    );
    let mut rows = 0;
    let mut stream = store
        .execute(request, CancellationToken::new())
        .await
        .expect("starts");
    while let Some(item) = stream.next().await {
        rows += usize::from(matches!(item.expect("a row"), ResultItem::Solution(_)));
    }
    rows
}

fn store() -> OxigraphStore {
    support::open(OxigraphConfig::new(OxigraphStorage::InMemory))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn each_load_has_its_own_blank_nodes() {
    let store = store();
    for _ in 0..2 {
        store
            .load(
                RdfFormat::Turtle,
                Cursor::new("_:a <urn:p> _:b . _:b <urn:p> _:a ."),
            )
            .await
            .expect("loads");
    }
    assert_eq!(count(&store, "?s <urn:p> ?o").await, 4);
    assert_eq!(count(&store, "?s <urn:p>/<urn:p> ?s").await, 4);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn named_graphs_load_and_empty_ones_do_not() {
    let store = store();
    let trig = "<urn:g> { <urn:s> <urn:p> 1 } <urn:empty> {} <urn:s> <urn:p> 2 .";
    store
        .load(RdfFormat::TriG, Cursor::new(trig))
        .await
        .expect("loads");
    assert_eq!(count(&store, "GRAPH ?g { ?s ?p ?o }").await, 1);
    assert_eq!(count(&store, "GRAPH ?g {}").await, 1);
    assert_eq!(count(&store, "?s ?p ?o").await, 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_invalid_document_loads_nothing_and_says_where() {
    let store = store();
    let mut text = "<urn:s> <urn:p> \"value\" .\n".repeat(5_000);
    text.push_str("nonsense\n");
    let error = store
        .load(RdfFormat::NTriples, Cursor::new(text))
        .await
        .expect_err("invalid");
    assert_eq!(error.code(), FacadeError::CODE_BACKEND);
    let message = error.to_string();
    assert!(
        message.contains("invalid data at line 5001, byte 130000:"),
        "{message}"
    );
    assert_eq!(count(&store, "?s ?p ?o").await, 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_dropped_load_stores_nothing() {
    let store = store();
    // The write half stays open, so the document never ends.
    let (source, _held) = tokio::io::duplex(1024);
    let head = Cursor::new("<urn:s> <urn:p> \"value\" .\n".repeat(5_000));
    let load = store.load(RdfFormat::NTriples, head.chain(source));
    tokio::time::timeout(Duration::from_millis(300), load)
        .await
        .expect_err("the document has not ended");
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(count(&store, "?s ?p ?o").await, 0);
}
