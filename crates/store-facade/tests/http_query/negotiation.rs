//! Result content negotiation, required capabilities and problem codes.

use axum::body::Body;
use axum::http::{
    Request,
    StatusCode,
};

use super::support::{
    CATALOG,
    encode,
    router,
    send,
};

const SELECT: &str = "SELECT ?name WHERE { ?person <http://xmlns.com/foaf/0.1/name> ?name }";
const ASK: &str = "ASK {}";
const CONSTRUCT: &str = "CONSTRUCT { ?s ?p ?o } WHERE { ?s ?p ?o }";

/// A query, an `Accept` header, and the expected status, `Content-Type`
/// and body.
struct Case {
    query: &'static str,
    accept: Option<&'static str>,
    status: StatusCode,
    content_type: &'static str,
    body: &'static str,
}

const CASES: &[Case] = &[
    Case {
        query: SELECT,
        accept: None,
        status: StatusCode::OK,
        content_type: "application/sparql-results+json",
        body: r#"{"head":{"vars":["name"]},"results":{"bindings":[{"name":{"type":"literal","value":"Alice"}}]}}"#,
    },
    Case {
        query: SELECT,
        accept: Some("application/sparql-results+xml"),
        status: StatusCode::OK,
        content_type: "application/sparql-results+xml",
        body: "<literal>Alice</literal>",
    },
    Case {
        query: SELECT,
        accept: Some("text/csv"),
        status: StatusCode::OK,
        content_type: "text/csv; charset=utf-8",
        body: "name\r\nAlice\r\n",
    },
    Case {
        query: SELECT,
        accept: Some("text/tab-separated-values"),
        status: StatusCode::OK,
        content_type: "text/tab-separated-values; charset=utf-8",
        body: "?name\n\"Alice\"\n",
    },
    Case {
        query: SELECT,
        accept: Some("text/csv;q=0.5, text/tab-separated-values;q=0.9, */*;q=0.1"),
        status: StatusCode::OK,
        content_type: "text/tab-separated-values; charset=utf-8",
        body: "?name",
    },
    Case {
        query: SELECT,
        accept: Some("text/*"),
        status: StatusCode::OK,
        content_type: "text/csv; charset=utf-8",
        body: "name",
    },
    Case {
        query: SELECT,
        accept: Some("application/sparql-results+json;q=0, */*"),
        status: StatusCode::OK,
        content_type: "application/sparql-results+xml",
        body: "<sparql",
    },
    Case {
        query: SELECT,
        accept: Some("text/turtle"),
        status: StatusCode::NOT_ACCEPTABLE,
        content_type: "application/problem+json",
        body: r#""code":"unsupported-result-format""#,
    },
    Case {
        query: ASK,
        accept: Some("text/csv"),
        status: StatusCode::NOT_ACCEPTABLE,
        content_type: "application/problem+json",
        body: r#""code":"unsupported-result-format""#,
    },
    Case {
        query: ASK,
        accept: Some("application/json, application/sparql-results+json"),
        status: StatusCode::OK,
        content_type: "application/sparql-results+json",
        body: r#""boolean":true"#,
    },
    Case {
        query: CONSTRUCT,
        accept: None,
        status: StatusCode::OK,
        content_type: "application/n-triples",
        body: "<https://example.org/alice> <http://xmlns.com/foaf/0.1/name> \"Alice\" .\n",
    },
    Case {
        query: CONSTRUCT,
        accept: Some("text/turtle"),
        status: StatusCode::OK,
        content_type: "text/turtle; charset=utf-8",
        body: "\"Alice\"",
    },
    Case {
        query: CONSTRUCT,
        accept: Some("application/sparql-results+json"),
        status: StatusCode::NOT_ACCEPTABLE,
        content_type: "application/problem+json",
        body: r#""code":"unsupported-result-format""#,
    },
];

#[tokio::test]
async fn negotiates_every_result_format() {
    let router = router().await;
    for case in CASES {
        let mut request = Request::get(format!("/store/sales/sparql?query={}", encode(case.query)));
        if let Some(accept) = case.accept {
            request = request.header("accept", accept);
        }
        let reply = send(&router, request.body(Body::empty()).unwrap()).await;
        let label = format!("{} / {:?}", case.query, case.accept);
        assert_eq!(reply.status, case.status, "{label}: {}", reply.body);
        assert_eq!(reply.content_type(), case.content_type, "{label}");
        assert!(reply.body.contains(case.body), "{label}: {}", reply.body);
        assert!(reply.trailers.is_none(), "{label}");
        if reply.status == StatusCode::OK {
            assert_eq!(reply.headers["trailer"], "sparql-error");
            assert_eq!(reply.headers["cache-control"], "no-store");
        }
    }
}

#[tokio::test]
async fn a_missing_capability_is_a_typed_422_naming_it() {
    let router = router().await;
    for (query, missing) in [
        (
            "SELECT * WHERE { GRAPH ?g { ?s ?p ?o } }",
            &["https://ns.legra.ai/store-facade#NamedGraphs"][..],
        ),
        (
            "SELECT * WHERE { ?s ?p <<( <urn:a> <urn:b> <urn:c> )>> }",
            &[
                "https://ns.legra.ai/store-facade#SPARQL12Query",
                "https://ns.legra.ai/store-facade#RDF12Terms",
            ][..],
        ),
    ] {
        let request = Request::get(format!("/sparql?query={}", encode(query)))
            .header("store-iri", CATALOG)
            .body(Body::empty())
            .unwrap();
        let reply = send(&router, request).await;
        assert_eq!(
            reply.status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{}",
            reply.body
        );
        assert_eq!(reply.code(), "feature-unsupported");
        let document: serde_json::Value = serde_json::from_str(&reply.body).unwrap();
        assert_eq!(document["type"], "about:blank");
        assert_eq!(document["status"], 422);
        let mut named: Vec<&str> = document["capabilities"]
            .as_array()
            .unwrap()
            .iter()
            .map(|capability| capability.as_str().unwrap())
            .collect();
        named.sort_unstable();
        let mut expected = missing.to_vec();
        expected.sort_unstable();
        assert_eq!(named, expected, "{query}");
    }
    let named_graph_query = Request::get(format!(
        "/store/sales/sparql?query={}",
        encode("SELECT * WHERE { GRAPH ?g { ?s ?p ?o } }")
    ))
    .body(Body::empty())
    .unwrap();
    assert_eq!(
        send(&router, named_graph_query).await.status,
        StatusCode::OK
    );
}

#[tokio::test]
async fn request_errors_carry_stable_codes() {
    let router = router().await;
    let endpoint = "/store/sales/sparql";
    for (request, status, code) in [
        (
            Request::get(endpoint).body(Body::empty()).unwrap(),
            StatusCode::BAD_REQUEST,
            "missing-query",
        ),
        (
            Request::get(format!("{endpoint}?query=ASK%20%7B%7D&unknown=1"))
                .body(Body::empty())
                .unwrap(),
            StatusCode::BAD_REQUEST,
            "invalid-query-parameters",
        ),
        (
            Request::get(format!(
                "{endpoint}?query=ASK%20%7B%7D&default-graph-uri=relative"
            ))
            .body(Body::empty())
            .unwrap(),
            StatusCode::BAD_REQUEST,
            "invalid-query-parameters",
        ),
        (
            Request::delete(endpoint).body(Body::empty()).unwrap(),
            StatusCode::METHOD_NOT_ALLOWED,
            "",
        ),
        (
            Request::post(endpoint)
                .header("content-type", "text/plain")
                .body(Body::from("ASK {}"))
                .unwrap(),
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "unsupported-query-content-type",
        ),
        (
            Request::post(endpoint)
                .header("content-type", "application/sparql-query")
                .body(Body::from(vec![b' '; 1024 * 1024 + 1]))
                .unwrap(),
            StatusCode::PAYLOAD_TOO_LARGE,
            "query-too-large",
        ),
        (
            Request::get(format!("{endpoint}?query=SELECT"))
                .body(Body::empty())
                .unwrap(),
            StatusCode::BAD_REQUEST,
            "invalid-query",
        ),
    ] {
        let reply = send(&router, request).await;
        assert_eq!(reply.status, status, "{code}: {}", reply.body);
        if !code.is_empty() {
            assert_eq!(reply.code(), code);
        }
    }
}
