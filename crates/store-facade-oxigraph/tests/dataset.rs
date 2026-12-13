//! Result framing and the caller's protocol dataset.

mod support;

use std::io::Cursor;

use futures_util::StreamExt;
use iri_rfc3987::Iri;
use store_facade_model::vocabulary::SPARQL11_QUERY;
use store_facade_model::{
    QueryDataset,
    QueryLanguage,
    QueryRequest,
    QueryStore,
    QueryText,
    StoreIri,
};
use store_facade_oxigraph::model::Variable;
use store_facade_oxigraph::{
    OxigraphConfig,
    OxigraphStorage,
    OxigraphStore,
    RdfFormat,
    ResultItem,
};
use tokio_util::sync::CancellationToken;

const QUADS: &str = "\
<urn:s> <urn:p> \"default\" .
<urn:s> <urn:p> \"one\" <urn:g1> .
<urn:s> <urn:p> \"two\" <urn:g2> .
";

async fn seeded(config: OxigraphConfig) -> OxigraphStore {
    let store = support::open(config);
    store
        .load(RdfFormat::NQuads, Cursor::new(QUADS.as_bytes().to_vec()))
        .await
        .expect("seeds");
    store
}

fn request(text: &str, dataset: QueryDataset) -> QueryRequest {
    QueryRequest::new(
        StoreIri::try_new(support::STORE).expect("valid"),
        QueryLanguage::try_from(SPARQL11_QUERY).expect("a language"),
        QueryText::try_new(text).expect("non-empty"),
    )
    .with_dataset(dataset)
}

fn graph(iri: &str) -> Iri<String> {
    Iri::parse_owned(iri.to_owned()).expect("valid IRI")
}

/// Every value of `?o`, sorted, after checking the projection comes first.
async fn objects(store: &OxigraphStore, text: &str, dataset: QueryDataset) -> Vec<String> {
    let mut stream = store
        .query(request(text, dataset), CancellationToken::new())
        .await
        .expect("starts");
    let Some(Ok(ResultItem::Variables(variables))) = stream.next().await else {
        panic!("expected the projection first");
    };
    assert_eq!(variables.len(), 1);
    // bounded: a three-quad fixture.
    let mut values = Vec::new();
    while let Some(item) = stream.next().await {
        let Ok(ResultItem::Solution(solution)) = item else {
            panic!("expected a solution");
        };
        values.push(solution.get("o").expect("bound").to_string());
    }
    values.sort();
    values
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_empty_result_still_announces_its_form() {
    let store = seeded(OxigraphConfig::new(OxigraphStorage::InMemory)).await;
    let mut select = store
        .query(
            request("SELECT ?x ?y WHERE { FILTER(false) }", QueryDataset::new()),
            CancellationToken::new(),
        )
        .await
        .expect("starts");
    let Some(Ok(ResultItem::Variables(variables))) = select.next().await else {
        panic!("expected the projection");
    };
    let names: Vec<&str> = variables.iter().map(Variable::as_str).collect();
    assert_eq!(names, ["x", "y"]);
    assert!(select.next().await.is_none());

    let mut construct = store
        .query(
            request(
                "CONSTRUCT { ?s ?p ?o } WHERE { ?s ?p ?o FILTER(false) }",
                QueryDataset::new(),
            ),
            CancellationToken::new(),
        )
        .await
        .expect("starts");
    assert!(matches!(
        construct.next().await,
        Some(Ok(ResultItem::Graph))
    ));
    assert!(construct.next().await.is_none());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn default_graph_uris_replace_the_default_graph() {
    let store = seeded(OxigraphConfig::new(OxigraphStorage::InMemory)).await;
    let all = "SELECT ?o WHERE { ?s ?p ?o }";
    assert_eq!(
        objects(&store, all, QueryDataset::new()).await,
        ["\"default\""]
    );
    let merged = QueryDataset::new()
        .with_default_graph(graph("urn:g1"))
        .and_then(|dataset| dataset.with_default_graph(graph("urn:g2")))
        .expect("within limit");
    assert_eq!(objects(&store, all, merged).await, ["\"one\"", "\"two\""]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn named_graph_uris_limit_the_named_graphs_and_empty_the_default_graph() {
    let store = seeded(OxigraphConfig::new(OxigraphStorage::InMemory)).await;
    let named = QueryDataset::new()
        .with_named_graph(graph("urn:g2"))
        .expect("within limit");
    assert_eq!(
        objects(
            &store,
            "SELECT ?o WHERE { GRAPH ?g { ?s ?p ?o } }",
            named.clone()
        )
        .await,
        ["\"two\""]
    );
    assert_eq!(
        objects(&store, "SELECT ?o WHERE { ?s ?p ?o }", named).await,
        [] as [&str; 0]
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_protocol_dataset_overrides_the_query_and_the_union_default_graph() {
    let store =
        seeded(OxigraphConfig::new(OxigraphStorage::InMemory).with_union_default_graph()).await;
    let dataset = QueryDataset::new()
        .with_default_graph(graph("urn:g1"))
        .expect("within limit");
    assert_eq!(
        objects(
            &store,
            "SELECT ?o FROM <urn:g2> WHERE { ?s ?p ?o }",
            dataset
        )
        .await,
        ["\"one\""]
    );
}
