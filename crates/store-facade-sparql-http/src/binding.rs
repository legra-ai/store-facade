use bytes::Bytes;
use reqwest::{
    Client,
    Url,
};
use serde::Deserialize;
use store_facade_model::vocabulary::{
    PER_QUERY_TIMEOUT,
    SPARQL11_QUERY,
};
use store_facade_model::{
    Binder,
    CapabilitySet,
    FacadeError,
    ImplementationName,
    QueryRequest,
    QueryStore,
    StoreBinding,
    StoreDescription,
};
use tokio_util::sync::CancellationToken;

use crate::{
    SparqlHttpBody,
    SparqlHttpOptions,
};

/// Operator configuration for one remote query endpoint.
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SparqlHttpConfig {
    endpoint: Endpoint,
}

impl SparqlHttpConfig {
    /// Configures one absolute HTTP(S) endpoint without credentials, a query,
    /// or a fragment.
    ///
    /// # Errors
    ///
    /// Returns an error for an invalid endpoint URL.
    pub fn try_new(endpoint: impl Into<String>) -> Result<Self, FacadeError> {
        Ok(Self {
            endpoint: Endpoint::try_from(endpoint.into())?,
        })
    }
}

#[derive(Clone, Deserialize)]
#[serde(try_from = "String")]
pub(crate) struct Endpoint(Url);

impl Endpoint {
    pub(crate) fn url(&self) -> Url {
        self.0.clone()
    }
}

impl TryFrom<String> for Endpoint {
    type Error = FacadeError;

    fn try_from(url: String) -> Result<Self, FacadeError> {
        let invalid = || {
            FacadeError::backend(
                "the query endpoint must be an absolute HTTP(S) URL without user info, a query, or a fragment",
            )
        };
        let url = Url::parse(&url).map_err(|_| invalid())?;
        if !matches!(url.scheme(), "http" | "https")
            || url.host().is_none()
            || !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
        {
            return Err(invalid());
        }
        Ok(Self(url))
    }
}

/// Opens remote stores that share one connection pool.
pub struct SparqlHttpBinder {
    client: Client,
}

impl SparqlHttpBinder {
    /// The implementation name used by operator bindings.
    pub const IMPLEMENTATION: &str = "sparql-http";

    /// Creates the HTTP client used by the binding.
    ///
    /// # Errors
    ///
    /// Returns an error if the HTTP client cannot be constructed.
    pub fn new() -> Result<Self, FacadeError> {
        let client = Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .no_proxy()
            .build()
            .map_err(|_| {
                FacadeError::backend("the remote query client could not be initialized")
            })?;
        Ok(Self { client })
    }
}

impl Binder for SparqlHttpBinder {
    type Config = SparqlHttpConfig;
    type Store = SparqlHttpStore;

    fn implementation(&self) -> ImplementationName {
        ImplementationName::try_new(Self::IMPLEMENTATION).expect("constant implementation name")
    }

    fn bind(&self, binding: StoreBinding<Self::Config>) -> Result<Self::Store, FacadeError> {
        self.check(&binding)?;
        let capabilities = CapabilitySet::try_from_iter([
            SPARQL11_QUERY.capability(),
            PER_QUERY_TIMEOUT.capability(),
        ])?;
        let (description, configuration) = binding.into_parts(capabilities)?;
        Ok(SparqlHttpStore {
            description,
            client: self.client.clone(),
            endpoint: configuration.endpoint,
        })
    }
}

/// A remote store with a public description and a private HTTP(S) endpoint.
///
/// Its general query interface streams response bytes. Use
/// [`SparqlHttpStore::query_protocol`] to negotiate and inspect the result
/// media type.
pub struct SparqlHttpStore {
    pub(crate) description: StoreDescription,
    pub(crate) client: Client,
    pub(crate) endpoint: Endpoint,
}

impl QueryStore for SparqlHttpStore {
    type Item = Bytes;
    type Stream = SparqlHttpBody;

    fn description(&self) -> &StoreDescription {
        &self.description
    }

    async fn execute(
        &self,
        request: QueryRequest,
        cancellation: CancellationToken,
    ) -> Result<Self::Stream, FacadeError> {
        self.start_query(&request, SparqlHttpOptions::default(), cancellation)
            .await
            .map(|response| response.body)
    }
}
