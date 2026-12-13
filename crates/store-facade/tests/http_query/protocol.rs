//! The query tests of the W3C SPARQL 1.1 Protocol test suite
//! (<https://www.w3.org/2009/sparql/docs/tests/data-sparql11/protocol/>),
//! run against the sales store. The kasei.us graphs the suite dereferences
//! are named graphs of the store.

use axum::body::Body;
use axum::http::{
    Request,
    StatusCode,
};

use super::support::{
    DATA,
    Reply,
    encode,
    router,
    send,
};

const ENDPOINT: &str = "/store/sales/sparql";
const SRJ: &str = "application/sparql-results+json";

fn graph(name: &str) -> String {
    format!("{DATA}{name}")
}

fn query_get(query: &str, extra: &str) -> Request<Body> {
    Request::get(format!("{ENDPOINT}?query={}{extra}", encode(query)))
        .body(Body::empty())
        .unwrap()
}

fn dataset(parameter: &str, graphs: &[&str]) -> String {
    graphs.iter().fold(String::new(), |mut text, name| {
        text.push('&');
        text.push_str(parameter);
        text.push('=');
        text.push_str(&encode(&graph(name)));
        text
    })
}

fn boolean(reply: &Reply) -> bool {
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.content_type(), SRJ);
    let document: serde_json::Map<String, serde_json::Value> =
        serde_json::from_str(&reply.body).unwrap();
    document["boolean"].as_bool().unwrap()
}

/// Every value bound to `variable` in an SRJ document.
fn bindings(reply: &Reply, variable: &str) -> Vec<String> {
    let document: serde_json::Value = serde_json::from_str(&reply.body).unwrap();
    document["results"]["bindings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row[variable]["value"].as_str().unwrap().to_owned())
        .collect()
}

/// One test: a request and what its response must satisfy.
struct Case {
    name: &'static str,
    request: Request<Body>,
    check: fn(&Reply),
}

fn query_cases() -> Vec<Case> {
    vec![
        Case {
            name: "query_get",
            request: query_get("ASK {}", ""),
            check: |reply| assert!(boolean(reply)),
        },
        Case {
            name: "query_post_form",
            request: Request::post(ENDPOINT)
                .header("content-type", "application/x-www-form-urlencoded")
                .body(Body::from(format!("query={}", encode("ASK {}"))))
                .unwrap(),
            check: |reply| assert!(boolean(reply)),
        },
        Case {
            name: "query_post_direct",
            request: Request::post(ENDPOINT)
                .header("content-type", "application/sparql-query")
                .body(Body::from("ASK {}"))
                .unwrap(),
            check: |reply| assert!(boolean(reply)),
        },
    ]
}

fn dataset_cases() -> Vec<Case> {
    let both = format!(
        "ASK {{ <{}> ?p ?o . <{}> ?p ?o }}",
        graph("data1.rdf"),
        graph("data2.rdf")
    );
    vec![
        Case {
            name: "query_dataset_default_graph",
            request: query_get(
                &format!("ASK {{ <{}> ?p ?o }}", graph("data1.rdf")),
                &dataset("default-graph-uri", &["data1.rdf"]),
            ),
            check: |reply| assert!(boolean(reply)),
        },
        Case {
            name: "query_dataset_default_graphs_get",
            request: query_get(
                &both,
                &dataset("default-graph-uri", &["data1.rdf", "data2.rdf"]),
            ),
            check: |reply| assert!(boolean(reply)),
        },
        Case {
            name: "query_dataset_default_graphs_post",
            request: Request::post(format!(
                "{ENDPOINT}?{}",
                &dataset("default-graph-uri", &["data1.rdf", "data2.rdf"])[1..]
            ))
            .header("content-type", "application/sparql-query")
            .body(Body::from(both.clone()))
            .unwrap(),
            check: |reply| assert!(boolean(reply)),
        },
        Case {
            name: "query_dataset_named_graphs_post",
            request: Request::post(ENDPOINT)
                .header("content-type", "application/x-www-form-urlencoded")
                .body(Body::from(format!(
                    "query={}{}",
                    encode("ASK { GRAPH ?g { ?s ?p ?o } }"),
                    dataset("named-graph-uri", &["data1.rdf", "data2.rdf"])
                )))
                .unwrap(),
            check: |reply| assert!(boolean(reply)),
        },
        Case {
            name: "query_dataset_named_graphs_get",
            request: query_get(
                "ASK { GRAPH ?g { ?s ?p ?o } }",
                &dataset("named-graph-uri", &["data1.rdf", "data2.rdf"]),
            ),
            check: |reply| assert!(boolean(reply)),
        },
        Case {
            name: "query_dataset_full",
            request: query_get(
                "SELECT ?g ?x ?s { ?x ?y ?o GRAPH ?g { ?s ?p ?o } }",
                &format!(
                    "{}{}",
                    dataset("default-graph-uri", &["data3.rdf"]),
                    dataset("named-graph-uri", &["data1.rdf", "data2.rdf"])
                ),
            ),
            check: |reply| {
                assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
                let mut graphs = bindings(reply, "g");
                graphs.sort();
                graphs.dedup();
                // ?g ranges over the named graphs only, never data3.
                assert_eq!(graphs, [graph("data1.rdf"), graph("data2.rdf")]);
                assert!(
                    bindings(reply, "x")
                        .iter()
                        .all(|x| *x == graph("data3.rdf"))
                );
            },
        },
        Case {
            name: "query_multiple_dataset",
            request: query_get(
                &format!(
                    "ASK FROM <{}> {{ <{}> ?p ?o }}",
                    graph("data3.rdf"),
                    graph("data1.rdf")
                ),
                &dataset("default-graph-uri", &["data1.rdf"]),
            ),
            check: |reply| assert!(boolean(reply), "the protocol dataset wins"),
        },
    ]
}

fn content_type_cases() -> Vec<Case> {
    vec![
        Case {
            name: "query_content_type_select",
            request: Request::get(format!("{ENDPOINT}?query={}", encode("SELECT (1 AS ?value) {}")))
                .header(
                    "accept",
                    "application/sparql-results+xml, application/sparql-results+json, text/tab-separated-values, text/csv",
                )
                .body(Body::empty())
                .unwrap(),
            check: |reply| {
                assert_eq!(reply.status, StatusCode::OK);
                assert_eq!(reply.content_type(), "application/sparql-results+json");
            },
        },
        Case {
            name: "query_content_type_ask",
            request: Request::get(format!("{ENDPOINT}?query={}", encode("ASK {}")))
                .header("accept", "application/sparql-results+xml")
                .body(Body::empty())
                .unwrap(),
            check: |reply| {
                assert_eq!(reply.status, StatusCode::OK);
                assert_eq!(reply.content_type(), "application/sparql-results+xml");
                assert!(reply.body.contains("<boolean>true</boolean>"), "{}", reply.body);
            },
        },
        Case {
            name: "query_content_type_describe",
            request: Request::get(format!(
                "{ENDPOINT}?query={}",
                encode("DESCRIBE <https://example.org/alice>")
            ))
            .header("accept", "application/rdf+xml, text/turtle;q=0.9, application/n-triples;q=0.5")
            .body(Body::empty())
            .unwrap(),
            check: |reply| {
                assert_eq!(reply.status, StatusCode::OK);
                assert_eq!(reply.content_type(), "text/turtle; charset=utf-8");
                assert!(reply.body.contains("Alice"), "{}", reply.body);
            },
        },
        Case {
            name: "query_content_type_construct",
            request: Request::get(format!(
                "{ENDPOINT}?query={}",
                encode("CONSTRUCT { ?s ?p ?o } WHERE { ?s ?p ?o }")
            ))
            .header("accept", "application/rdf+xml, application/n-triples")
            .body(Body::empty())
            .unwrap(),
            check: |reply| {
                assert_eq!(reply.status, StatusCode::OK);
                assert_eq!(reply.content_type(), "application/n-triples");
                assert_eq!(
                    reply.body,
                    "<https://example.org/alice> <http://xmlns.com/foaf/0.1/name> \"Alice\" .\n"
                );
            },
        },
    ]
}

fn bad_request_cases() -> Vec<Case> {
    vec![
        Case {
            name: "bad_query_method",
            request: Request::put(format!("{ENDPOINT}?query={}", encode("ASK {}")))
                .body(Body::empty())
                .unwrap(),
            check: |reply| assert!(reply.status.is_client_error()),
        },
        Case {
            name: "bad_multiple_queries",
            request: query_get("ASK {}", &format!("&query={}", encode("SELECT * {}"))),
            check: |reply| assert_eq!(reply.status, StatusCode::BAD_REQUEST),
        },
        Case {
            name: "bad_query_wrong_media_type",
            request: Request::post(ENDPOINT)
                .header("content-type", "text/plain")
                .body(Body::from("ASK {}"))
                .unwrap(),
            check: |reply| assert!(reply.status.is_client_error()),
        },
        Case {
            name: "bad_query_missing_form_type",
            request: Request::post(ENDPOINT)
                .body(Body::from(format!("query={}", encode("ASK {}"))))
                .unwrap(),
            check: |reply| assert!(reply.status.is_client_error()),
        },
        Case {
            name: "bad_query_missing_direct_type",
            request: Request::post(ENDPOINT).body(Body::from("ASK {}")).unwrap(),
            check: |reply| assert!(reply.status.is_client_error()),
        },
        Case {
            name: "bad_query_non_utf8",
            request: Request::post(ENDPOINT)
                .header(
                    "content-type",
                    "application/sparql-query; charset=ISO-8859-1",
                )
                .body(Body::from(b"ASK { FILTER(\"caf\xe9\" = \"\") }".to_vec()))
                .unwrap(),
            check: |reply| assert!(reply.status.is_client_error()),
        },
        Case {
            name: "bad_query_syntax",
            request: query_get("ASK {[", ""),
            check: |reply| {
                assert_eq!(reply.status, StatusCode::BAD_REQUEST);
                assert_eq!(reply.code(), "invalid-query");
            },
        },
    ]
}

#[tokio::test]
async fn passes_the_w3c_protocol_query_tests() {
    let router = router().await;
    let cases = query_cases()
        .into_iter()
        .chain(dataset_cases())
        .chain(content_type_cases())
        .chain(bad_request_cases());
    for case in cases {
        let reply = send(&router, case.request).await;
        println!("{}: {}", case.name, reply.status);
        (case.check)(&reply);
    }
}
