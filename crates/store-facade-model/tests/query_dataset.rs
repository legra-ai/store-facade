//! A caller-specified SPARQL dataset on a query request.

mod support;

use iri_rfc3987::Iri;
use store_facade_model::vocabulary::{
    NAMED_GRAPHS,
    SPARQL11_QUERY,
};
use store_facade_model::{
    DescriptionLimit,
    FacadeError,
    QueryDataset,
    QueryLanguage,
    QueryRequest,
    QueryText,
};

fn request() -> QueryRequest {
    QueryRequest::new(
        support::store_iri(),
        QueryLanguage::try_from(SPARQL11_QUERY).expect("a language"),
        QueryText::try_new("SELECT * {}").expect("non-empty"),
    )
}

fn graph(index: usize) -> Iri<String> {
    Iri::parse_owned(format!("https://example.org/graph/{index}")).expect("valid IRI")
}

#[test]
fn a_dataset_keeps_both_graph_lists_in_order() {
    let dataset = QueryDataset::new()
        .with_default_graph(graph(2))
        .and_then(|dataset| dataset.with_named_graph(graph(3)))
        .and_then(|dataset| dataset.with_default_graph(graph(1)))
        .expect("within limit");
    assert_eq!(dataset.default_graphs(), [graph(2), graph(1)]);
    assert_eq!(dataset.named_graphs(), [graph(3)]);
    assert!(!dataset.is_empty());
    assert!(QueryDataset::new().is_empty());
}

#[test]
fn named_graphs_require_the_named_graphs_feature() {
    let defaults_only = request().with_dataset(
        QueryDataset::new()
            .with_default_graph(graph(0))
            .expect("within limit"),
    );
    assert!(
        !defaults_only
            .required_capabilities()
            .as_set()
            .contains(&NAMED_GRAPHS.capability())
    );
    let named = request().with_dataset(
        QueryDataset::new()
            .with_named_graph(graph(0))
            .expect("within limit"),
    );
    assert!(
        named
            .required_capabilities()
            .as_set()
            .contains(&NAMED_GRAPHS.capability())
    );
}

#[test]
fn datasets_are_bounded() {
    let limit = DescriptionLimit::DatasetGraphs.max();
    let full = (0..limit).try_fold(QueryDataset::new(), |dataset, index| {
        if index % 2 == 0 {
            dataset.with_default_graph(graph(index))
        } else {
            dataset.with_named_graph(graph(index))
        }
    });
    let full = full.expect("within limit");
    for extra in [
        full.clone().with_default_graph(graph(limit)),
        full.with_named_graph(graph(limit)),
    ] {
        assert_eq!(
            extra.expect_err("over the limit"),
            FacadeError::LimitExceeded {
                limit: DescriptionLimit::DatasetGraphs
            }
        );
    }
}

#[test]
fn a_dataset_survives_serialization_and_checks_its_limit_when_read() {
    let request = request().with_dataset(
        QueryDataset::new()
            .with_default_graph(graph(0))
            .and_then(|dataset| dataset.with_named_graph(graph(1)))
            .expect("within limit"),
    );
    let json = serde_json::to_string(&request).expect("serializes");
    assert_eq!(
        serde_json::from_str::<QueryRequest>(&json).expect("parses"),
        request
    );
    let bytes = postcard::to_allocvec(&request).expect("serializes");
    assert_eq!(
        postcard::from_bytes::<QueryRequest>(&bytes).expect("parses"),
        request
    );
    let graphs: Vec<String> = (0..=DescriptionLimit::DatasetGraphs.max())
        .map(|index| format!("\"https://example.org/graph/{index}\""))
        .collect();
    let oversized = format!(r#"{{"default_graphs":[{}]}}"#, graphs.join(","));
    assert!(serde_json::from_str::<QueryDataset>(&oversized).is_err());
}

#[test]
fn the_dataset_changes_the_cache_key_but_an_empty_one_does_not() {
    let plain = request();
    assert_eq!(
        plain.cache_key(),
        plain.clone().with_dataset(QueryDataset::new()).cache_key()
    );
    let default = plain.clone().with_dataset(
        QueryDataset::new()
            .with_default_graph(graph(0))
            .expect("within limit"),
    );
    let named = plain.clone().with_dataset(
        QueryDataset::new()
            .with_named_graph(graph(0))
            .expect("within limit"),
    );
    assert_ne!(plain.cache_key(), default.cache_key());
    assert_ne!(default.cache_key(), named.cache_key());
}
