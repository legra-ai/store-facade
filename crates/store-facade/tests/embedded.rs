//! Execute through the embedded API with a real backend.

use futures_util::StreamExt;
use rdf_structural_model::LanguageTag;
use store_facade::StoreFacade;
use store_facade_model::vocabulary::{
    EXACT_LITERAL_PRESERVATION,
    SPARQL11_QUERY,
};
use store_facade_model::{
    FacadeError,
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
    ResultItem,
};
use tokio_util::sync::CancellationToken;

const SALES: &str = "https://example.org/stores/sales";

fn open() -> StoreFacade<OxigraphStore> {
    let mut labels = StoreLabels::new();
    labels
        .insert(StoreLabel::new(
            LanguageTag::try_new("en".to_owned()).unwrap(),
            LabelText::try_new("Sales").unwrap(),
        ))
        .unwrap();
    let binding = StoreBinding::try_new(
        StoreIri::try_new(SALES).unwrap(),
        StoreSlug::try_new("sales").unwrap(),
        labels,
        ImplementationName::try_new(OxigraphBinder::IMPLEMENTATION).unwrap(),
        OxigraphConfig::new(OxigraphStorage::InMemory),
    )
    .unwrap();
    StoreFacade::bind(&OxigraphBinder, binding).unwrap()
}

fn request(target: &str) -> QueryRequest {
    QueryRequest::new(
        StoreIri::try_new(target).unwrap(),
        QueryLanguage::try_from(SPARQL11_QUERY).unwrap(),
        QueryText::try_new("ASK {}").unwrap(),
    )
}

#[tokio::test]
async fn describes_and_queries_the_bound_store_in_process() {
    let facade = open();
    let query = request(SALES);
    assert_eq!(
        facade.description(query.store()).unwrap().iri(),
        query.store()
    );
    let mut results = facade.query(query, CancellationToken::new()).await.unwrap();
    assert!(matches!(
        results.next().await,
        Some(Ok(ResultItem::Boolean(true)))
    ));
    assert!(results.next().await.is_none());
}

#[tokio::test]
async fn rejects_the_wrong_store_and_an_unsupported_capability() {
    let facade = open();
    let wrong_store = request("https://example.org/stores/other");
    assert!(matches!(
        facade.description(wrong_store.store()),
        Err(FacadeError::StoreMismatch { .. })
    ));
    assert!(matches!(
        facade.query(wrong_store, CancellationToken::new()).await,
        Err(FacadeError::StoreMismatch { .. })
    ));
    let unsupported = request(SALES)
        .requiring(EXACT_LITERAL_PRESERVATION)
        .unwrap();
    assert!(matches!(
        facade.query(unsupported, CancellationToken::new()).await,
        Err(FacadeError::MissingCapabilities(_))
    ));
}

#[tokio::test]
async fn reports_cancellation_in_the_result_stream() {
    let facade = open();
    let cancellation = CancellationToken::new();
    let mut results = facade
        .query(request(SALES), cancellation.clone())
        .await
        .unwrap();
    cancellation.cancel();
    assert!(matches!(
        results.next().await,
        Some(Err(FacadeError::Cancelled))
    ));
    assert!(results.next().await.is_none());
}
