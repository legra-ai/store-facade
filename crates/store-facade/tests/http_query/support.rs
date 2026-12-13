//! A facade over two seeded in-memory Oxigraph stores, and a client.

use axum::Router;
use axum::body::{
    Body,
    Bytes,
};
use axum::http::{
    HeaderMap,
    Request,
    StatusCode,
};
use futures_util::StreamExt;
use http_body_util::BodyExt;
use rdf_structural_model::LanguageTag;
use store_facade::StoreFacade;
use store_facade::http::oxigraph_router;
use store_facade_model::vocabulary::SPARQL11_UPDATE;
use store_facade_model::{
    ImplementationName,
    LabelText,
    QueryLanguage,
    QueryRequest,
    QueryText,
    StoreBinding,
    StoreIri,
    StoreLabel,
    StoreLabels,
    StoreSlug,
};
use store_facade_oxigraph::{
    OxigraphBinder,
    OxigraphConfig,
    OxigraphStorage,
    OxigraphStore,
};
use tokio_util::sync::CancellationToken;
use tower::ServiceExt;

pub const SALES: &str = "https://example.org/stores/sales";
pub const ARCHIVE: &str = "https://example.org/stores/archive";
pub const CATALOG: &str = "https://ns.legra.ai/store-facade/catalog";
pub const DATA: &str = "http://kasei.us/2009/09/sparql/data/";

/// The kasei.us protocol-test graphs, as named graphs of the sales store,
/// plus one default-graph triple.
const SEED: &str = r#"
PREFIX foaf: <http://xmlns.com/foaf/0.1/>
PREFIX dc: <http://purl.org/dc/elements/1.1/>
INSERT DATA {
  <https://example.org/alice> foaf:name "Alice" .
  GRAPH <http://kasei.us/2009/09/sparql/data/data1.rdf> {
    <http://kasei.us/2009/09/sparql/data/data1.rdf> a foaf:Document ; dc:title "Data 1" .
  }
  GRAPH <http://kasei.us/2009/09/sparql/data/data2.rdf> {
    <http://kasei.us/2009/09/sparql/data/data2.rdf> a foaf:Document ; dc:title "Data 2" .
  }
  GRAPH <http://kasei.us/2009/09/sparql/data/data3.rdf> {
    <http://kasei.us/2009/09/sparql/data/data3.rdf> a foaf:Document ; dc:title "Data 2" .
  }
}
"#;

fn binding(iri: &str, slug: &str) -> StoreBinding<OxigraphConfig> {
    let mut labels = StoreLabels::new();
    labels
        .insert(StoreLabel::new(
            LanguageTag::try_new("en".to_owned()).unwrap(),
            LabelText::try_new(slug).unwrap(),
        ))
        .unwrap();
    StoreBinding::try_new(
        StoreIri::try_new(iri).unwrap(),
        StoreSlug::try_new(slug).unwrap(),
        labels,
        ImplementationName::try_new(OxigraphBinder::IMPLEMENTATION).unwrap(),
        OxigraphConfig::new(OxigraphStorage::InMemory),
    )
    .unwrap()
}

pub async fn facade() -> StoreFacade<OxigraphStore> {
    let facade = StoreFacade::bind(
        &OxigraphBinder,
        [binding(SALES, "sales"), binding(ARCHIVE, "archive")],
    )
    .unwrap();
    let seed = QueryRequest::new(
        StoreIri::try_new(SALES).unwrap(),
        QueryLanguage::try_from(SPARQL11_UPDATE).unwrap(),
        QueryText::try_new(SEED).unwrap(),
    );
    let mut applied = facade.query(seed, CancellationToken::new()).await.unwrap();
    while let Some(item) = applied.next().await {
        item.unwrap();
    }
    facade
}

pub async fn router() -> Router {
    oxigraph_router(facade().await)
}

/// A response read to its end.
pub struct Reply {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub body: String,
    pub trailers: Option<HeaderMap>,
}

impl Reply {
    pub fn content_type(&self) -> &str {
        self.headers
            .get("content-type")
            .map_or("", |value| value.to_str().unwrap())
    }

    /// The problem document's `code`.
    pub fn code(&self) -> String {
        assert_eq!(
            self.content_type(),
            "application/problem+json",
            "{}",
            self.body
        );
        let document: serde_json::Map<String, serde_json::Value> =
            serde_json::from_str(&self.body).unwrap();
        document["code"].as_str().unwrap().to_owned()
    }
}

pub async fn send(router: &Router, request: Request<Body>) -> Reply {
    let response = router.clone().oneshot(request).await.unwrap();
    let (parts, mut body) = response.into_parts();
    // bounded: test responses are small.
    let mut bytes = Vec::new();
    let mut trailers = None;
    while let Some(frame) = body.frame().await {
        match frame.unwrap().into_data() {
            Ok(data) => bytes.extend_from_slice(&data),
            Err(frame) => trailers = frame.into_trailers().ok(),
        }
    }
    Reply {
        status: parts.status,
        headers: parts.headers,
        body: String::from_utf8(Bytes::from(bytes).to_vec()).unwrap(),
        trailers,
    }
}

/// Percent-encodes `text` for a query string or form body.
pub fn encode(text: &str) -> String {
    text.bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
                char::from(byte).to_string()
            } else {
                format!("%{byte:02X}")
            }
        })
        .collect()
}
