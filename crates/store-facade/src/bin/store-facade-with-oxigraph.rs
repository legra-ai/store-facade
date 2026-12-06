//! Standalone HTTP service for locally embedded Oxigraph stores.

mod service;

use std::error::Error;

use service::ServiceConfig;
use store_facade::StoreFacade;
use store_facade::http::description_router;
use store_facade_oxigraph::OxigraphBinder;
use tokio::net::TcpListener;

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn Error>> {
    let ServiceConfig { listen, stores } =
        ServiceConfig::from_args("usage: store-facade-with-oxigraph <config.toml>").await?;
    let facade =
        tokio::task::spawn_blocking(move || StoreFacade::bind(&OxigraphBinder, stores)).await??;
    let listener = TcpListener::bind(listen).await?;
    println!("Listening on {}", listener.local_addr()?);
    axum::serve(listener, description_router(facade)).await?;
    Ok(())
}
