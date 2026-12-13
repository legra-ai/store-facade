//! Store selection by path, header and parameter, and its problem codes.

use axum::body::Body;
use axum::http::{
    Request,
    StatusCode,
};
use store_facade::http::oxigraph_router;
use store_facade_model::StoreIri;

use super::support::{
    ARCHIVE,
    CATALOG,
    SALES,
    encode,
    facade,
    router,
    send,
};

/// Answers whether the selected store holds Alice: only the sales store
/// does.
const HAS_ALICE: &str = "ASK { <https://example.org/alice> ?p ?o }";

enum Outcome {
    /// 200 with this `ASK` answer.
    Answer(bool),
    /// A problem with this status and code.
    Problem(StatusCode, &'static str),
}

struct Case {
    name: &'static str,
    path: &'static str,
    headers: &'static [(&'static str, &'static str)],
    parameter: Option<&'static str>,
    outcome: Outcome,
}

const CASES: &[Case] = &[
    Case {
        name: "path",
        path: "/store/sales/sparql",
        headers: &[],
        parameter: None,
        outcome: Outcome::Answer(true),
    },
    Case {
        name: "another store by path",
        path: "/store/archive/sparql",
        headers: &[],
        parameter: None,
        outcome: Outcome::Answer(false),
    },
    Case {
        name: "Store-Iri header",
        path: "/sparql",
        headers: &[("store-iri", SALES)],
        parameter: None,
        outcome: Outcome::Answer(true),
    },
    Case {
        name: "Store-Ref header",
        path: "/sparql",
        headers: &[("store-ref", "sales")],
        parameter: None,
        outcome: Outcome::Answer(true),
    },
    Case {
        name: "store parameter",
        path: "/sparql",
        headers: &[],
        parameter: Some(SALES),
        outcome: Outcome::Answer(true),
    },
    Case {
        name: "agreeing path, header and parameter",
        path: "/store/sales/sparql",
        headers: &[("store-iri", SALES)],
        parameter: Some(SALES),
        outcome: Outcome::Answer(true),
    },
    Case {
        name: "path against header",
        path: "/store/sales/sparql",
        headers: &[("store-iri", ARCHIVE)],
        parameter: None,
        outcome: Outcome::Problem(StatusCode::BAD_REQUEST, "conflicting-store-selectors"),
    },
    Case {
        name: "header against parameter",
        path: "/sparql",
        headers: &[("store-iri", SALES)],
        parameter: Some(ARCHIVE),
        outcome: Outcome::Problem(StatusCode::BAD_REQUEST, "conflicting-store-selectors"),
    },
    Case {
        name: "unknown slug",
        path: "/store/missing/sparql",
        headers: &[],
        parameter: None,
        outcome: Outcome::Problem(StatusCode::NOT_FOUND, "unknown-store-slug"),
    },
    Case {
        name: "unknown Store IRI",
        path: "/sparql",
        headers: &[],
        parameter: Some("https://example.org/stores/missing"),
        outcome: Outcome::Problem(StatusCode::NOT_FOUND, "unknown-store"),
    },
    Case {
        name: "no selector and no default",
        path: "/sparql",
        headers: &[],
        parameter: None,
        outcome: Outcome::Problem(StatusCode::BAD_REQUEST, "missing-store-selector"),
    },
    Case {
        name: "repeated header",
        path: "/sparql",
        headers: &[("store-iri", SALES), ("store-iri", SALES)],
        parameter: None,
        outcome: Outcome::Problem(StatusCode::BAD_REQUEST, "invalid-store-selector"),
    },
    Case {
        name: "malformed parameter",
        path: "/sparql",
        headers: &[],
        parameter: Some("not an iri"),
        outcome: Outcome::Problem(StatusCode::BAD_REQUEST, "invalid-store-selector"),
    },
    Case {
        name: "the catalog",
        path: "/sparql",
        headers: &[("store-iri", CATALOG)],
        parameter: None,
        outcome: Outcome::Answer(false),
    },
];

fn request(case: &Case) -> Request<Body> {
    let store = case
        .parameter
        .map(|store| format!("&store={}", encode(store)))
        .unwrap_or_default();
    let mut builder = Request::get(format!("{}?query={}{store}", case.path, encode(HAS_ALICE)));
    for (name, value) in case.headers {
        builder = builder.header(*name, *value);
    }
    builder.body(Body::empty()).unwrap()
}

#[tokio::test]
async fn selects_by_path_header_and_parameter() {
    let router = router().await;
    for case in CASES {
        let reply = send(&router, request(case)).await;
        match case.outcome {
            Outcome::Answer(answer) => {
                assert_eq!(
                    reply.status,
                    StatusCode::OK,
                    "{}: {}",
                    case.name,
                    reply.body
                );
                assert!(
                    reply.body.contains(&format!("\"boolean\":{answer}")),
                    "{}: {}",
                    case.name,
                    reply.body
                );
            }
            Outcome::Problem(status, code) => {
                assert_eq!(reply.status, status, "{}: {}", case.name, reply.body);
                assert_eq!(reply.code(), code, "{}", case.name);
            }
        }
    }
}

#[tokio::test]
async fn a_default_store_answers_unselected_queries_and_a_form_selects_too() {
    let facade = facade()
        .await
        .with_default_store(StoreIri::try_new(ARCHIVE).unwrap())
        .unwrap();
    let router = oxigraph_router(facade);
    let unselected = Request::get(format!("/sparql?query={}", encode(HAS_ALICE)))
        .body(Body::empty())
        .unwrap();
    let reply = send(&router, unselected).await;
    assert!(reply.body.contains("\"boolean\":false"), "{}", reply.body);
    let form = Request::post("/sparql")
        .header("content-type", "application/x-www-form-urlencoded")
        .body(Body::from(format!(
            "query={}&store={}",
            encode(HAS_ALICE),
            encode(SALES)
        )))
        .unwrap();
    let reply = send(&router, form).await;
    assert!(reply.body.contains("\"boolean\":true"), "{}", reply.body);
    assert!(
        facade_rejects_an_unknown_default().await,
        "an unknown default store is refused"
    );
}

async fn facade_rejects_an_unknown_default() -> bool {
    facade()
        .await
        .with_default_store(StoreIri::try_new("https://example.org/stores/missing").unwrap())
        .is_err()
}
