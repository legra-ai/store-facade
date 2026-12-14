use std::error::Error;
use std::io;
use std::net::SocketAddr;
use std::path::{
    Path,
    PathBuf,
};

use serde::Deserialize;
use serde::de::DeserializeOwned;
use store_facade_model::{
    StoreBinding,
    StoreIri,
};
use tokio::fs::File;
use tokio::io::AsyncReadExt;

const MAX_CONFIG_BYTES: usize = 1024 * 1024;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ServiceConfig<C> {
    pub(crate) listen: SocketAddr,
    #[serde(skip)]
    pub(crate) catalog_history: PathBuf,
    /// The store a query that selects none goes to.
    #[serde(default)]
    pub(crate) default_store: Option<StoreIri>,
    // bounded: deserialized from at most MAX_CONFIG_BYTES of operator TOML.
    // The runtime rejects more than MAX_STORES bindings before opening any.
    pub(crate) stores: Vec<StoreBinding<C>>,
}

impl<C: DeserializeOwned> ServiceConfig<C> {
    pub(crate) async fn from_args(usage: &'static str) -> Result<Self, Box<dyn Error>> {
        let mut args = std::env::args_os().skip(1);
        let path = match (args.next(), args.next()) {
            (Some(path), None) => PathBuf::from(path),
            _ => return Err(io::Error::new(io::ErrorKind::InvalidInput, usage).into()),
        };
        Self::read(&path).await
    }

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
        let mut config: Self = toml::from_str(&text)?;
        let mut history_path = path.as_os_str().to_owned();
        history_path.push(".catalog-outages.json");
        config.catalog_history = history_path.into();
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
