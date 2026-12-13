//! Start the actual service binary and exercise its HTTP listener.

use core::time::Duration;
use std::process::Stdio;

use tokio::io::{
    AsyncBufReadExt,
    AsyncReadExt,
    AsyncWriteExt,
    BufReader,
};
use tokio::net::TcpStream;
use tokio::process::Command;
use tokio::time::timeout;

const CONFIG: &str = r#"
listen = "127.0.0.1:0"

[[stores]]
store = "https://example.org/stores/sales"
slug = "sales"
implementation = "oxigraph"
labels = [{ language = "en", text = "Sales" }]
config.storage = { kind = "in-memory" }
"#;

#[tokio::test]
async fn starts_and_serves_descriptions_over_tcp() {
    timeout(Duration::from_secs(10), async {
        let directory = tempfile::tempdir().unwrap();
        let config = directory.path().join("stores.toml");
        tokio::fs::write(&config, CONFIG).await.unwrap();
        let mut child = Command::new(env!("CARGO_BIN_EXE_store-facade-with-oxigraph"))
            .arg(config)
            .stdout(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        let mut line = String::new();
        BufReader::new(child.stdout.take().unwrap())
            .read_line(&mut line)
            .await
            .unwrap();
        let address = line.trim().strip_prefix("Listening on ").unwrap();
        let mut stream = TcpStream::connect(address).await.unwrap();
        stream.write_all(
            b"GET /store/sales/description HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n"
        ).await.unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).await.unwrap();
        assert!(response.starts_with("HTTP/1.1 200 OK"));
        assert!(response.contains("https://example.org/stores/sales"));
        let mut stream = TcpStream::connect(address).await.unwrap();
        stream.write_all(
            b"GET /sparql?query=ASK%20%7B%20%3Chttps%3A%2F%2Fexample.org%2Fstores%2Fsales%3E%20%3Fp%20%3Fo%20%7D HTTP/1.1\r\nHost: localhost\r\nStore-Iri: https://ns.legra.ai/store-facade/catalog\r\nConnection: close\r\n\r\n"
        ).await.unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).await.unwrap();
        assert!(response.starts_with("HTTP/1.1 200 OK"), "{response}");
        assert!(response.contains(r#""boolean":true"#), "{response}");
        let response = exchange(
            address,
            "GET /store/sales/sparql?query=SELECT%20%3Fs%20%7B%20%3Fs%20%3Fp%20%3Fo%20%7D HTTP/1.1\r\nHost: localhost\r\nAccept: text/tab-separated-values\r\nTE: trailers\r\nConnection: close\r\n\r\n",
        )
        .await;
        assert!(response.starts_with("HTTP/1.1 200 OK"), "{response}");
        assert!(response.contains("trailer: sparql-error"), "{response}");
        assert!(response.contains("transfer-encoding: chunked"), "{response}");
        assert!(response.contains("?s\n"), "{response}");
        let response = exchange(
            address,
            "GET /stores/sales HTTP/1.1\r\nHost: example.org\r\nAccept: application/ld+json\r\nConnection: close\r\n\r\n",
        )
        .await;
        assert!(response.starts_with("HTTP/1.1 200 OK"), "{response}");
        assert!(response.contains("content-type: application/ld+json"), "{response}");
        let response = exchange(
            address,
            "GET /sparql?query=ASK%20%7B%7D HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
        )
        .await;
        assert!(response.starts_with("HTTP/1.1 400"), "{response}");
        assert!(response.contains("missing-store-selector"), "{response}");
        child.kill().await.unwrap();
    })
    .await
    .unwrap();
}

async fn exchange(address: &str, request: &str) -> String {
    let mut stream = TcpStream::connect(address).await.unwrap();
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).await.unwrap();
    response
}

#[tokio::test]
async fn rejects_non_loopback_and_unknown_config_fields() {
    let directory = tempfile::tempdir().unwrap();
    let config = directory.path().join("stores.toml");
    for (contents, message) in [
        (CONFIG.replace("127.0.0.1", "0.0.0.0"), "loopback"),
        (format!("unexpected = true\n{CONFIG}"), "unknown field"),
        (
            CONFIG.replace(
                "kind = \"in-memory\" }",
                "kind = \"in-memory\" }\nconfig.password = \"hunter2\"",
            ),
            "unknown field",
        ),
        (
            CONFIG.replace(
                "listen",
                "default_store = \"https://example.org/stores/missing\"\nlisten",
            ),
            "UnknownStore",
        ),
    ] {
        tokio::fs::write(&config, contents).await.unwrap();
        let result = timeout(
            Duration::from_secs(10),
            Command::new(env!("CARGO_BIN_EXE_store-facade-with-oxigraph"))
                .arg(&config)
                .kill_on_drop(true)
                .output(),
        )
        .await
        .unwrap()
        .unwrap();
        assert!(!result.status.success());
        let stderr = String::from_utf8_lossy(&result.stderr);
        assert!(stderr.contains(message), "{message}: {stderr}");
        assert_eq!(result.stdout, [] as [u8; 0]);
    }
}
