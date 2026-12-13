//! Exercise the actual facade binary against a separate HTTP endpoint.

use core::time::Duration;
use std::process::Stdio;

use axum::Router;
use axum::body::{
    Body,
    Bytes,
};
use axum::http::{
    HeaderMap,
    StatusCode,
    Uri,
    header,
};
use axum::response::IntoResponse;
use axum::routing::post;
use futures_util::{
    StreamExt,
    stream,
};
use store_facade_model::vocabulary::SPARQL11_QUERY;
use store_facade_model::{
    Binder,
    FacadeError,
    QueryLanguage,
    QueryRequest,
    QueryText,
    QueryTimeout,
    StoreBinding,
};
use store_facade_sparql_http::{
    SparqlHttpBinder,
    SparqlHttpConfig,
    SparqlHttpOptions,
};
use tokio::io::{
    AsyncBufReadExt,
    AsyncReadExt,
    AsyncWriteExt,
    BufReader,
};
use tokio::net::{
    TcpListener,
    TcpStream,
};
use tokio::process::Command;
use tokio::time::timeout;
use tokio_util::sync::CancellationToken;

#[tokio::test]
async fn remote_queries_cross_the_listener_and_preserve_results_and_errors() {
    timeout(Duration::from_secs(15), verify_remote_queries())
        .await
        .unwrap();
}

async fn verify_remote_queries() {
    let backend_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let backend_address = backend_listener.local_addr().unwrap();
    let backend = tokio::spawn(async {
        axum::serve(
            backend_listener,
            Router::new().route("/sparql", post(endpoint)),
        )
        .await
        .unwrap();
    });
    let directory = tempfile::tempdir().unwrap();
    let config = directory.path().join("stores.toml");
    tokio::fs::write(
        &config,
        format!(
            r#"
listen = "127.0.0.1:0"

[[stores]]
store = "https://example.org/stores/sales"
slug = "sales"
implementation = "sparql-http"
labels = [{{ language = "en", text = "Sales" }}]
config.endpoint = "http://{backend_address}/sparql"
"#
        ),
    )
    .await
    .unwrap();

    let mut facade = Command::new(env!("CARGO_BIN_EXE_store-facade"))
        .arg(config)
        .stdout(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let mut line = String::new();
    BufReader::new(facade.stdout.take().unwrap())
        .read_line(&mut line)
        .await
        .unwrap();
    let address = line.trim().strip_prefix("Listening on ").unwrap();

    let get = "GET /store/sales/sparql/query?query=ASK%20%7B%7D&default-graph-uri=https%3A%2F%2Fexample.org%2Fgraph HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n";
    let response = send(address, get).await;
    assert!(response.starts_with("HTTP/1.1 200 OK"), "{response}");
    assert!(
        response.contains("application/sparql-results+json"),
        "{response}"
    );
    assert!(response.contains(r#""boolean":true"#), "{response}");

    let form = "query=ASK%20%7B%7D&default-graph-uri=https%3A%2F%2Fexample.org%2Fgraph";
    let request = format!(
        "POST /query HTTP/1.1\r\nHost: localhost\r\nStore-Ref: sales\r\nContent-Type: application/x-www-form-urlencoded\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{form}",
        form.len()
    );
    assert!(send(address, &request).await.contains(r#""boolean":true"#));

    let request = "GET /store/sales/sparql/query?query=ASK%20%7B%7D%FF HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n";
    let response = send(address, request).await;
    assert!(
        response.starts_with("HTTP/1.1 400 Bad Request"),
        "{response}"
    );
    assert!(response.contains("invalid-query-parameters"), "{response}");

    let request = "GET /store/sales/sparql/query?query=ASK%20%7B%7D%20%23%EF%BF%BD HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n";
    let response = send(address, request).await;
    assert!(response.starts_with("HTTP/1.1 200 OK"), "{response}");

    let request = "GET /store/sales/sparql/query?query=invalid HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n";
    let response = send(address, request).await;
    assert!(
        response.starts_with("HTTP/1.1 400 Bad Request"),
        "{response}"
    );
    assert!(response.contains("invalid-query"), "{response}");
    assert!(!response.contains("private backend"), "{response}");

    let request = "GET /store/sales/sparql/query?query=truncated HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n";
    let response = send(address, request).await;
    assert!(response.starts_with("HTTP/1.1 200 OK"), "{response}");
    assert!(!response.ends_with("0\r\n\r\n"), "{response}");
    backend.abort();
    assert!(backend.await.unwrap_err().is_cancelled());

    verify_catalog_offline(address).await;
    facade.kill().await.unwrap();
}

async fn verify_catalog_offline(address: &str) {
    let description =
        "GET /store/catalog/description HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n";
    let response = send(address, description).await;
    assert!(response.starts_with("HTTP/1.1 200 OK"), "{response}");
    assert!(response.contains("https://ns.legra.ai/store-facade/catalog"));

    let catalog_query = "GET /store/catalog/sparql/query?query=SELECT%20%3Fstore%20WHERE%20%7B%20%3Fstore%20%3Chttp%3A%2F%2Fwww.w3.org%2Fns%2Fsparql-service-description%23supportedLanguage%3E%20%3Chttp%3A%2F%2Fwww.w3.org%2Fns%2Fsparql-service-description%23SPARQL11Query%3E%20%7D HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n";
    let response = send(address, catalog_query).await;
    assert!(response.starts_with("HTTP/1.1 200 OK"), "{response}");
    assert!(
        response.contains("https://example.org/stores/sales"),
        "{response}"
    );
    assert!(
        response.contains("https://ns.legra.ai/store-facade/catalog"),
        "{response}"
    );
    for query in [
        "INSERT%20DATA%20%7B%7D",
        "ASK%20%7B%20SERVICE%20%3Chttp%3A%2F%2F127.0.0.1%3A1%2F%3E%20%7B%3Fs%20%3Fp%20%3Fo%7D%20%7D",
    ] {
        let request = format!(
            "GET /query?query={query} HTTP/1.1\r\nHost: localhost\r\nStore-Ref: catalog\r\nConnection: close\r\n\r\n"
        );
        let response = send(address, &request).await;
        assert!(
            response.starts_with("HTTP/1.1 400 Bad Request"),
            "{response}"
        );
    }
}

async fn send(address: &str, request: &str) -> String {
    let mut socket = TcpStream::connect(address).await.unwrap();
    socket.write_all(request.as_bytes()).await.unwrap();
    let mut response = String::new();
    socket.read_to_string(&mut response).await.unwrap();
    response
}

async fn endpoint(uri: Uri, headers: HeaderMap, body: String) -> impl IntoResponse {
    if body == "invalid" {
        return (StatusCode::BAD_REQUEST, "private backend").into_response();
    }
    let content_type = [(header::CONTENT_TYPE, "application/sparql-results+json")];
    if body == "truncated" {
        let result = stream::once(async { Ok::<_, std::io::Error>(Bytes::from_static(b"{")) })
            .chain(stream::once(async {
                tokio::time::sleep(Duration::from_millis(150)).await;
                Err(std::io::Error::other("backend failure"))
            }));
        return (content_type, Body::from_stream(result)).into_response();
    }
    if body == "ASK {} #�" {
        assert_eq!(
            headers[header::CONTENT_TYPE],
            "application/sparql-query; charset=utf-8"
        );
        return (content_type, r#"{"head":{},"boolean":true}"#).into_response();
    }
    assert_eq!(body, "ASK {}");
    assert_eq!(
        uri.query(),
        Some("default-graph-uri=https%3A%2F%2Fexample.org%2Fgraph")
    );
    (content_type, r#"{"head":{},"boolean":true}"#).into_response()
}

#[tokio::test]
async fn remote_library_client_checks_cancellation_and_transfer_deadline() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let backend = tokio::spawn(async {
        let app = Router::new().route("/sparql", post(core::future::pending::<&'static str>));
        axum::serve(listener, app).await.unwrap();
    });
    let binding: StoreBinding<SparqlHttpConfig> = toml::from_str(&format!(
        r#"
store = "https://example.org/stores/sales"
slug = "sales"
implementation = "sparql-http"
labels = [{{ language = "en", text = "Sales" }}]
config.endpoint = "http://{address}/sparql"
"#
    ))
    .unwrap();
    let query = QueryRequest::new(
        binding.store().clone(),
        QueryLanguage::try_from(SPARQL11_QUERY).unwrap(),
        QueryText::try_new("ASK {}").unwrap(),
    )
    .with_timeout(QueryTimeout::try_from_millis(50).unwrap());
    let store = SparqlHttpBinder::new().unwrap().bind(binding).unwrap();

    let cancellation = CancellationToken::new();
    cancellation.cancel();
    let cancelled = store
        .query_protocol(&query, SparqlHttpOptions::default(), cancellation)
        .await;
    assert!(matches!(cancelled, Err(FacadeError::Cancelled)));

    let timed_out = timeout(
        Duration::from_secs(5),
        store.query_protocol(
            &query,
            SparqlHttpOptions::default(),
            CancellationToken::new(),
        ),
    )
    .await
    .unwrap();
    assert!(matches!(timed_out, Err(FacadeError::Timeout)));
    backend.abort();
}
