//! Standalone HTTP service for configured logical stores.

use std::error::Error;
use std::io;
use std::net::SocketAddr;
use std::path::{
    Path,
    PathBuf,
};

use serde::Deserialize;
use store_facade::StoreFacade;
use store_facade::http::description_router;
use store_facade_model::StoreBinding;
use store_facade_oxigraph::{
    OxigraphBinder,
    OxigraphConfig,
};
use tokio::fs::File;
use tokio::io::AsyncReadExt;
use tokio::net::TcpListener;

const MAX_CONFIG_BYTES: usize = 1024 * 1024;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ServiceConfig {
    listen: SocketAddr,
    // bounded: deserialized from at most MAX_CONFIG_BYTES of operator TOML.
    // The runtime rejects more than MAX_STORES bindings before opening any.
    stores: Vec<StoreBinding<OxigraphConfig>>,
}

impl ServiceConfig {
    async fn read(path: &Path) -> Result<Self, Box<dyn Error>> {
        let file = File::open(path).await?;
        // bounded: read one extra byte to detect oversized files.
        let mut text = String::new();
        file.take(MAX_CONFIG_BYTES as u64 + 1)
            .read_to_string(&mut text)
            .await?;
        if text.len() > MAX_CONFIG_BYTES {
            return Err(
                io::Error::new(io::ErrorKind::InvalidData, "configuration exceeds 1 MiB").into(),
            );
        }
        let config: Self = toml::from_str(&text)?;
        if !config.listen.ip().is_loopback() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "listen address must be loopback",
            )
            .into());
        }
        if config.stores.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "configure at least one store",
            )
            .into());
        }
        Ok(config)
    }
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args_os().skip(1);
    let path = match (args.next(), args.next()) {
        (Some(path), None) => PathBuf::from(path),
        _ => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "usage: store-facade-with-oxigraph <config.toml>",
            )
            .into());
        }
    };
    let ServiceConfig { listen, stores } = ServiceConfig::read(&path).await?;
    let facade =
        tokio::task::spawn_blocking(move || StoreFacade::bind(&OxigraphBinder, stores)).await??;
    let listener = TcpListener::bind(listen).await?;
    println!("Listening on {}", listener.local_addr()?);
    axum::serve(listener, description_router(facade)).await?;
    Ok(())
}
