//! The library client against a local HTTP endpoint that never answers.

use core::time::Duration;

use axum::Router;
use axum::routing::post;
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
use tokio::net::TcpListener;
use tokio::time::timeout;
use tokio_util::sync::CancellationToken;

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
