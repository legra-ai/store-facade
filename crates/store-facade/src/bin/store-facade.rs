//! Standalone HTTP service for remote SPARQL endpoints.

mod service;

use std::error::Error;
use std::sync::Arc;

use service::ServiceConfig;
use store_facade::StoreFacade;
use store_facade::http::sparql_router;
use store_facade_sparql_http::SparqlHttpBinder;
use tokio::net::TcpListener;

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn Error>> {
    let ServiceConfig {
        listen,
        default_store,
        catalog_history,
        stores,
    } = ServiceConfig::from_args("usage: store-facade <config.toml>").await?;
    let mut facade = StoreFacade::bind(&SparqlHttpBinder::new()?, stores)?;
    if let Some(store) = default_store {
        facade = facade.with_default_store(store)?;
    }
    let facade = facade.with_outage_history(catalog_history).await?;
    let listener = TcpListener::bind(listen).await?;
    println!("Listening on {}", listener.local_addr()?);
    let facade = Arc::new(facade);
    tokio::select! {
        result = axum::serve(listener, sparql_router(Arc::clone(&facade))) => result?,
        result = facade.monitor_readiness() => result?,
    }
    Ok(())
}
