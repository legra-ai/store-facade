//! Exercise the actual facade binary against a separate HTTP endpoint.

use core::time::Duration;
use std::path::Path;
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

#[tokio::test]
async fn remote_queries_cross_the_listener_and_preserve_results_and_errors() {
    timeout(Duration::from_secs(15), verify_remote_queries())
        .await
        .unwrap();
}

async fn verify_remote_queries() {
    let backend_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let backend_address = backend_listener.local_addr().unwrap();
    let backend = serve_backend(backend_listener);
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

    let (mut facade, address) = start_facade(&config).await;
    let address = address.as_str();

    let get = "GET /store/sales/sparql?query=ASK%20%7B%7D&default-graph-uri=https%3A%2F%2Fexample.org%2Fgraph HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n";
    let response = send(address, get).await;
    assert!(response.starts_with("HTTP/1.1 200 OK"), "{response}");
    assert!(
        response.contains("application/sparql-results+json"),
        "{response}"
    );
    assert!(response.contains(r#""boolean":true"#), "{response}");

    let form = "query=ASK%20%7B%7D&default-graph-uri=https%3A%2F%2Fexample.org%2Fgraph";
    let request = format!(
        "POST /sparql HTTP/1.1\r\nHost: localhost\r\nStore-Ref: sales\r\nContent-Type: application/x-www-form-urlencoded\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{form}",
        form.len()
    );
    assert!(send(address, &request).await.contains(r#""boolean":true"#));

    let request = "GET /store/sales/sparql?query=ASK%20%7B%7D%FF HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n";
    let response = send(address, request).await;
    assert!(
        response.starts_with("HTTP/1.1 400 Bad Request"),
        "{response}"
    );
    assert!(response.contains("invalid-query-parameters"), "{response}");

    let request = "GET /store/sales/sparql?query=ASK%20%7B%7D%20%23%EF%BF%BD HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n";
    let response = send(address, request).await;
    assert!(response.starts_with("HTTP/1.1 200 OK"), "{response}");

    let request = "GET /store/sales/sparql?query=invalid HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n";
    let response = send(address, request).await;
    assert!(
        response.starts_with("HTTP/1.1 400 Bad Request"),
        "{response}"
    );
    assert!(response.contains("invalid-query"), "{response}");
    assert!(!response.contains("private backend"), "{response}");

    let request = "GET /store/sales/sparql?query=truncated HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n";
    let response = send(address, request).await;
    assert!(response.starts_with("HTTP/1.1 200 OK"), "{response}");
    assert!(!response.ends_with("0\r\n\r\n"), "{response}");
    expect_readiness(address, true).await;
    backend.abort();
    assert!(backend.await.unwrap_err().is_cancelled());

    verify_catalog_offline(address).await;
    expect_readiness(address, false).await;
    let recovered = serve_backend(TcpListener::bind(backend_address).await.unwrap());
    expect_readiness(address, true).await;
    assert_outage_history(address).await;
    facade.kill().await.unwrap();
    let (mut restarted, address) = start_facade(&config).await;
    assert_outage_history(&address).await;
    expect_readiness(&address, true).await;
    assert_outage_history(&address).await;
    restarted.kill().await.unwrap();
    recovered.abort();
}

async fn start_facade(config: &Path) -> (tokio::process::Child, String) {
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
    let address = line
        .trim()
        .strip_prefix("Listening on ")
        .unwrap()
        .to_owned();
    (facade, address)
}

async fn assert_outage_history(address: &str) {
    let query = r"
        PREFIX sf: <https://ns.legra.ai/store-facade#>
        SELECT (COUNT(?event) AS ?total) (SUM(IF(?ready, 1, 0)) AS ?recoveries)
        WHERE {
          GRAPH <https://ns.legra.ai/store-facade/catalog/outages> {
            ?event a sf:OutageTransition ;
              sf:observedStore <https://example.org/stores/sales> ;
              sf:transitionAt ?at ;
              sf:transitionReady ?ready .
            OPTIONAL { ?event sf:transitionErrorCode ?error }
            FILTER(BOUND(?error) != ?ready)
          }
        }
    ";
    let encoded = percent_encoding::utf8_percent_encode(query, percent_encoding::NON_ALPHANUMERIC);
    let request = format!(
        "GET /store/catalog/sparql?query={encoded} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n"
    );
    let response = send(address, &request).await;
    assert!(response.starts_with("HTTP/1.1 200 OK"), "{response}");
    let (_, body) = response.split_once("\r\n\r\n").unwrap();
    let result: serde_json::Value = serde_json::from_str(body).unwrap();
    let row = &result["results"]["bindings"][0];
    assert_eq!(row["total"]["value"], "2", "{response}");
    assert_eq!(row["recoveries"]["value"], "1", "{response}");
}

fn serve_backend(listener: TcpListener) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async {
        axum::serve(listener, Router::new().route("/sparql", post(endpoint)))
            .await
            .unwrap();
    })
}

async fn expect_readiness(address: &str, ready: bool) {
    let query = format!(
        "PREFIX sf: <https://ns.legra.ai/store-facade#> ASK {{ GRAPH <https://ns.legra.ai/store-facade/catalog/readiness> {{ <https://example.org/stores/sales> sf:queryReady {ready} ; sf:lastProbeAt ?probe ; sf:lastSuccessfulProbeAt ?success . OPTIONAL {{ <https://example.org/stores/sales> sf:probeErrorCode ?error }} FILTER(BOUND(?error) != {ready}) FILTER(?probe >= ?success) }} }}"
    );
    let encoded = percent_encoding::utf8_percent_encode(&query, percent_encoding::NON_ALPHANUMERIC);
    let request = format!(
        "GET /store/catalog/sparql?query={encoded} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n"
    );
    for _ in 0..50 {
        let response = send(address, &request).await;
        assert!(response.starts_with("HTTP/1.1 200 OK"), "{response}");
        if response.contains(r#""boolean":true"#) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("catalog did not report readiness {ready}");
}

async fn verify_catalog_offline(address: &str) {
    let description =
        "GET /store/catalog/description HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n";
    let response = send(address, description).await;
    assert!(response.starts_with("HTTP/1.1 200 OK"), "{response}");
    assert!(response.contains("https://ns.legra.ai/store-facade/catalog"));

    let catalog_query = "GET /store/catalog/sparql?query=SELECT%20%3Fstore%20WHERE%20%7B%20%3Fstore%20%3Chttp%3A%2F%2Fwww.w3.org%2Fns%2Fsparql-service-description%23supportedLanguage%3E%20%3Chttp%3A%2F%2Fwww.w3.org%2Fns%2Fsparql-service-description%23SPARQL11Query%3E%20%7D HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n";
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
            "GET /sparql?query={query} HTTP/1.1\r\nHost: localhost\r\nStore-Ref: catalog\r\nConnection: close\r\n\r\n"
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
    if body == "ASK { ?subject ?predicate ?object }" {
        return (content_type, r#"{"head":{},"boolean":false}"#).into_response();
    }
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
