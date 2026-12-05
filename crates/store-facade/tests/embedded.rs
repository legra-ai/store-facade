//! Execute through the embedded API with a real backend.

use futures_util::StreamExt;
use rdf_structural_model::LanguageTag;
use store_facade::{
    StoreFacade,
    StoreSelector,
};
use store_facade_model::vocabulary::{
    EXACT_LITERAL_PRESERVATION,
    SPARQL11_QUERY,
    UNION_DEFAULT_GRAPH,
};
use store_facade_model::{
    FacadeError,
    ImplementationName,
    LabelText,
    QueryLanguage,
    QueryRequest,
    QueryText,
    QueryTimeout,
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
const ANALYTICS: &str = "https://example.org/stores/analytics";

fn binding(iri: &str, slug: &str, config: OxigraphConfig) -> StoreBinding<OxigraphConfig> {
    let mut labels = StoreLabels::new();
    labels
        .insert(StoreLabel::new(
            LanguageTag::try_new("en".to_owned()).unwrap(),
            LabelText::try_new("Sales").unwrap(),
        ))
        .unwrap();
    StoreBinding::try_new(
        StoreIri::try_new(iri).unwrap(),
        StoreSlug::try_new(slug).unwrap(),
        labels,
        ImplementationName::try_new(OxigraphBinder::IMPLEMENTATION).unwrap(),
        config,
    )
    .unwrap()
}

fn memory() -> OxigraphConfig {
    OxigraphConfig::new(OxigraphStorage::InMemory)
}

fn open() -> StoreFacade<OxigraphStore> {
    StoreFacade::bind(&OxigraphBinder, [binding(SALES, "sales", memory())]).unwrap()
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
        Err(FacadeError::UnknownStore { .. })
    ));
    assert!(matches!(
        facade.query(wrong_store, CancellationToken::new()).await,
        Err(FacadeError::UnknownStore { .. })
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

#[tokio::test]
async fn routes_by_iri_to_each_stores_effective_capabilities() {
    let facade = StoreFacade::bind(
        &OxigraphBinder,
        [
            binding(SALES, "sales", memory()),
            binding(ANALYTICS, "analytics", memory().with_union_default_graph()),
        ],
    )
    .unwrap();
    let analytics = request(ANALYTICS).requiring(UNION_DEFAULT_GRAPH).unwrap();
    assert_eq!(
        facade
            .description(analytics.store())
            .unwrap()
            .slug()
            .as_str(),
        "analytics"
    );
    let mut results = facade
        .query(analytics, CancellationToken::new())
        .await
        .unwrap();
    assert!(matches!(
        results.next().await,
        Some(Ok(ResultItem::Boolean(true)))
    ));
    let sales = request(SALES).requiring(UNION_DEFAULT_GRAPH).unwrap();
    assert!(matches!(
        facade.query(sales, CancellationToken::new()).await,
        Err(FacadeError::MissingCapabilities(_))
    ));
}

#[test]
fn rejects_duplicate_iris_at_startup() {
    let result = StoreFacade::bind(
        &OxigraphBinder,
        [
            binding(SALES, "sales", memory()),
            binding(SALES, "other", memory()),
        ],
    );
    assert!(matches!(result, Err(FacadeError::DuplicateStore { .. })));
}

#[test]
fn rejects_configuration_past_the_store_limit() {
    let bindings = (0..=StoreFacade::<OxigraphStore>::MAX_STORES).map(|index| {
        binding(
            &format!("https://example.org/stores/{index}"),
            "sales",
            memory(),
        )
    });
    assert!(matches!(
        StoreFacade::bind(&OxigraphBinder, bindings),
        Err(FacadeError::StoreLimitExceeded { .. })
    ));
}

#[tokio::test]
async fn probes_an_empty_stores_query_path() {
    let facade = open();
    let store = StoreIri::try_new(SALES).unwrap();
    let timeout = QueryTimeout::try_from_millis(2_000).unwrap();
    facade
        .probe_query(&store, timeout, CancellationToken::new())
        .await
        .unwrap();
}

#[tokio::test]
async fn rejects_unknown_and_cancelled_probes() {
    let facade = open();
    let timeout = QueryTimeout::try_from_millis(2_000).unwrap();
    let unknown = StoreIri::try_new(ANALYTICS).unwrap();
    assert!(matches!(
        facade
            .probe_query(&unknown, timeout, CancellationToken::new())
            .await,
        Err(FacadeError::UnknownStore { .. })
    ));
    let store = StoreIri::try_new(SALES).unwrap();
    let cancellation = CancellationToken::new();
    cancellation.cancel();
    assert!(matches!(
        facade.probe_query(&store, timeout, cancellation).await,
        Err(FacadeError::Cancelled)
    ));
}

#[test]
fn resolves_slugs_to_canonical_store_iris() {
    let facade = StoreFacade::bind(
        &OxigraphBinder,
        [
            binding(SALES, "sales", memory()),
            binding(ANALYTICS, "analytics", memory()),
        ],
    )
    .unwrap();
    let analytics = StoreSlug::try_new("analytics").unwrap();
    assert_eq!(facade.resolve_slug(&analytics).unwrap().as_str(), ANALYTICS);
    let unknown = StoreSlug::try_new("unknown").unwrap();
    assert_eq!(
        facade.resolve_slug(&unknown),
        Err(FacadeError::UnknownStoreSlug { slug: unknown })
    );
}

#[test]
fn rejects_ambiguous_slugs_at_startup() {
    let result = StoreFacade::bind(
        &OxigraphBinder,
        [
            binding(SALES, "sales", memory()),
            binding(ANALYTICS, "sales", memory()),
        ],
    );
    assert!(matches!(
        result,
        Err(FacadeError::DuplicateStoreSlug { .. })
    ));
}

#[test]
fn multiple_selectors_must_resolve_to_the_same_store() {
    let facade = StoreFacade::bind(
        &OxigraphBinder,
        [
            binding(SALES, "sales", memory()),
            binding(ANALYTICS, "analytics", memory()),
        ],
    )
    .unwrap();
    let sales = StoreIri::try_new(SALES).unwrap();
    let sales_slug = StoreSlug::try_new("sales").unwrap();
    let analytics_slug = StoreSlug::try_new("analytics").unwrap();
    let unknown = StoreSlug::try_new("unknown").unwrap();
    let selector = StoreSelector::Iri(&sales);
    assert_eq!(
        facade.resolve_store(&[selector, StoreSelector::Slug(&sales_slug)]),
        Ok(&sales)
    );
    assert_eq!(
        facade.resolve_store(&[StoreSelector::Slug(&analytics_slug), selector]),
        Err(FacadeError::ConflictingStoreSelectors)
    );
    assert_eq!(
        facade.resolve_store(&[selector, StoreSelector::Slug(&unknown)]),
        Err(FacadeError::UnknownStoreSlug { slug: unknown })
    );
    assert_eq!(
        facade.resolve_store(&[]),
        Err(FacadeError::MissingStoreSelector)
    );
    let unknown_iri = StoreIri::try_new("https://example.org/stores/unknown").unwrap();
    assert_eq!(
        facade.resolve_store(&[StoreSelector::Iri(&unknown_iri)]),
        Err(FacadeError::UnknownStore {
            store: Box::new(unknown_iri)
        })
    );
}
