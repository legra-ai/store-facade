//! Descriptions served at each Store IRI's path, in Turtle or JSON-LD.

use axum::body::Body;
use axum::http::{
    Request,
    StatusCode,
};

use super::support::{
    router,
    send,
};

fn get(path: &str, accept: Option<&str>) -> Request<Body> {
    let mut request = Request::get(path);
    if let Some(accept) = accept {
        request = request.header("accept", accept);
    }
    request.body(Body::empty()).unwrap()
}

#[tokio::test]
async fn each_store_iri_dereferences_to_its_description() {
    let router = router().await;
    for (path, iri) in [
        ("/stores/sales", "https://example.org/stores/sales"),
        ("/stores/archive", "https://example.org/stores/archive"),
        (
            "/store-facade/catalog",
            "https://ns.legra.ai/store-facade/catalog",
        ),
    ] {
        let reply = send(&router, get(path, None)).await;
        assert_eq!(reply.status, StatusCode::OK, "{path}");
        assert_eq!(reply.content_type(), "text/turtle; charset=utf-8");
        assert!(reply.body.contains(&format!("<{iri}>")), "{}", reply.body);
        assert!(
            reply
                .body
                .contains("sparql-service-description#supportedLanguage")
        );
    }
}

#[tokio::test]
async fn descriptions_negotiate_turtle_and_json_ld() {
    let router = router().await;
    for path in ["/stores/sales", "/store/sales/description"] {
        let reply = send(&router, get(path, Some("application/ld+json"))).await;
        assert_eq!(reply.status, StatusCode::OK, "{path}");
        assert_eq!(reply.content_type(), "application/ld+json");
        let document: serde_json::Value = serde_json::from_str(&reply.body).unwrap();
        let text = document.to_string();
        assert!(text.contains("https://example.org/stores/sales"), "{text}");
        assert!(
            text.contains("https://ns.legra.ai/store-facade#Store"),
            "{text}"
        );

        let turtle = send(
            &router,
            get(path, Some("application/ld+json;q=0.5, text/turtle")),
        )
        .await;
        assert_eq!(turtle.content_type(), "text/turtle; charset=utf-8");

        let refused = send(&router, get(path, Some("application/xml"))).await;
        assert_eq!(refused.status, StatusCode::NOT_ACCEPTABLE);
        assert_eq!(refused.code(), "unsupported-result-format");
    }
}

#[tokio::test]
async fn other_paths_are_unknown_stores() {
    let router = router().await;
    for path in ["/stores", "/stores/sales/extra", "/"] {
        let reply = send(&router, get(path, None)).await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND, "{path}");
        assert_eq!(reply.code(), "unknown-store");
    }
}
