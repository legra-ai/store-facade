//! Standalone HTTP service for remote SPARQL endpoints.

mod service;

use std::error::Error;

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
        stores,
    } = ServiceConfig::from_args("usage: store-facade <config.toml>").await?;
    let mut facade = StoreFacade::bind(&SparqlHttpBinder::new()?, stores)?;
    if let Some(store) = default_store {
        facade = facade.with_default_store(store)?;
    }
    let listener = TcpListener::bind(listen).await?;
    println!("Listening on {}", listener.local_addr()?);
    axum::serve(listener, sparql_router(facade)).await?;
    Ok(())
}
