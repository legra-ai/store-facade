//! Graph results and descriptions, read back by an independent parser.

use axum::Router;
use axum::body::Body;
use axum::http::{
    Request,
    StatusCode,
};
use futures_util::StreamExt;
use oxrdfio::{
    JsonLdProfileSet,
    RdfFormat,
    RdfParser,
};
use store_facade::http::oxigraph_router;
use store_facade_model::vocabulary::SPARQL11_UPDATE;
use store_facade_model::{
    QueryLanguage,
    QueryRequest,
    QueryText,
    StoreIri,
};
use tokio_util::sync::CancellationToken;

use super::support::{
    CATALOG,
    Reply,
    SALES,
    encode,
    facade,
    send,
};

const TERMS: &str = r#"
PREFIX xsd: <http://www.w3.org/2001/XMLSchema#>
INSERT DATA {
  <urn:s> a <urn:T> ; <urn:p> <urn:o>, "plain", "tab\t \"quoted\" \\ line\n é 😀 \u0001\u007F",
    "hello"@en-GB, "x"@ar--rtl, 1, 2.5, 3e0, true, "2020-01-01"^^xsd:date, "z"^^<urn:d> .
  <urn:s> <urn:says> <<( <urn:a> <urn:b> <<( <urn:c> <urn:d> "n"@en )>> )>> .
  _:x <urn:link> _:y . _:y <urn:link> _:x .
}
"#;

/// Everything in the default graph, a subject at a time.
const ALL: &str = "CONSTRUCT { ?s ?p ?o } WHERE { ?s ?p ?o }";

async fn router() -> Router {
    let facade = facade().await;
    let seed = QueryRequest::new(
        StoreIri::try_new(SALES).unwrap(),
        QueryLanguage::try_from(SPARQL11_UPDATE).unwrap(),
        QueryText::try_new(TERMS).unwrap(),
    );
    let mut applied = facade.query(seed, CancellationToken::new()).await.unwrap();
    while let Some(item) = applied.next().await {
        item.unwrap();
    }
    oxigraph_router(facade)
}

async fn construct(router: &Router, store: &str, query: &str, accept: &str) -> Reply {
    let request = Request::get(format!("/sparql?query={}", encode(query)))
        .header("store-iri", store)
        .header("accept", accept)
        .body(Body::empty())
        .unwrap();
    let reply = send(router, request).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert!(reply.trailers.is_none(), "{:?}", reply.trailers);
    reply
}

/// The statements of `text`, sorted; the independent parser keeps labels.
fn statements(format: RdfFormat, text: &str) -> Vec<String> {
    let mut statements: Vec<String> = RdfParser::from_format(format)
        .for_slice(text)
        .map(|quad| {
            quad.unwrap_or_else(|error| panic!("{error}\n{text}"))
                .to_string()
        })
        .collect();
    statements.sort();
    statements
}

#[tokio::test]
async fn both_graph_formats_carry_every_term() {
    let router = router().await;
    let lines = construct(&router, SALES, ALL, "application/n-triples").await;
    let turtle = construct(&router, SALES, ALL, "text/turtle").await;
    let expected = statements(RdfFormat::NTriples, &lines.body);
    assert_eq!(expected.len(), 16, "{}", lines.body);
    assert_eq!(statements(RdfFormat::Turtle, &turtle.body), expected);
    for term in [
        r#""tab\t \"quoted\" \\ line\n é 😀 \u0001\u007F""#,
        r#""hello"@en-gb"#,
        r#""x"@ar--rtl"#,
        r#"<<( <urn:a> <urn:b> <<( <urn:c> <urn:d> "n"@en )>> )>>"#,
        r#""z"^^<urn:d>"#,
    ] {
        assert!(lines.body.contains(term), "{term} in {}", lines.body);
        assert!(turtle.body.contains(term), "{term} in {}", turtle.body);
    }
    // No version line, which an RDF 1.1 reader would refuse.
    assert!(!turtle.body.contains("VERSION"), "{}", turtle.body);
}

#[tokio::test]
async fn an_empty_graph_is_an_empty_body() {
    let router = router().await;
    let empty = "CONSTRUCT { ?s ?p ?o } WHERE { ?s <urn:none> ?o . ?s ?p ?o }";
    for accept in ["text/turtle", "application/n-triples"] {
        assert_eq!(construct(&router, SALES, empty, accept).await.body, "");
    }
}

/// A blank node keeps the store's label from one response to the next, in
/// both formats, as an earlier response's label did.
#[tokio::test]
async fn blank_nodes_keep_the_stores_labels() {
    let router = router().await;
    let query = "CONSTRUCT { ?s <urn:link> ?o } WHERE { ?s <urn:link> ?o }";
    let first = construct(&router, SALES, query, "application/n-triples").await;
    let second = construct(&router, SALES, query, "text/turtle").await;
    let lines = statements(RdfFormat::NTriples, &first.body);
    assert_eq!(lines.len(), 2);
    assert_eq!(statements(RdfFormat::Turtle, &second.body), lines);
}

#[tokio::test]
async fn a_description_is_one_graph_in_each_format_and_in_the_catalog() {
    let router = router().await;
    let description = async |accept: &str| {
        let request = Request::get("/stores/sales")
            .header("accept", accept)
            .body(Body::empty())
            .unwrap();
        send(&router, request).await.body
    };
    let lines = description("text/turtle").await;
    let expected = statements(RdfFormat::Turtle, &lines);
    assert!(expected.len() > 5, "{lines}");
    let json = description("application/ld+json").await;
    let format = RdfFormat::JsonLd {
        profile: JsonLdProfileSet::empty(),
    };
    assert_eq!(statements(format, &json), expected);

    let query = format!("CONSTRUCT {{ <{SALES}> ?p ?o }} WHERE {{ <{SALES}> ?p ?o }}");
    let catalog = construct(&router, CATALOG, &query, "application/n-triples").await;
    let about_store: Vec<String> = expected
        .iter()
        .filter(|statement| statement.starts_with(&format!("<{SALES}> ")))
        .cloned()
        .collect();
    assert_eq!(statements(RdfFormat::NTriples, &catalog.body), about_store);
}
