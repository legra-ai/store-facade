use std::sync::Arc;

use oxigraph::io::RdfFormat;
use oxigraph::store::Store;
use rdf_structural_model::LanguageTag;
use store_facade_model::vocabulary::{
    NAMED_GRAPHS,
    SPARQL11_QUERY,
};
use store_facade_model::{
    FacadeError,
    StoreDescription,
    StoreIri,
    StoreSlug,
};
use tokio::sync::{
    Mutex,
    Semaphore,
};

use crate::http::turtle;
use crate::outage_history::OutageHistory;

pub(crate) const STORE_IRI: &str = "https://ns.legra.ai/store-facade/catalog";
pub(crate) const STORE_SLUG: &str = "catalog";

pub(crate) struct Catalog {
    pub(crate) description: StoreDescription,
    pub(crate) dataset: Store,
    pub(crate) outages: Option<Mutex<OutageHistory>>,
    pub(crate) query_slots: Arc<Semaphore>,
}

impl Catalog {
    pub(crate) fn new<'a>(
        descriptions: impl IntoIterator<Item = &'a StoreDescription>,
    ) -> Result<Self, FacadeError> {
        let description = StoreDescription::builder(
            StoreIri::try_new(STORE_IRI)?,
            StoreSlug::try_new(STORE_SLUG)?,
        )
        .label(
            LanguageTag::try_new("en".to_owned()).expect("valid English tag"),
            "Store Catalog",
        )
        .capability(SPARQL11_QUERY)
        .capability(NAMED_GRAPHS)
        .build()?;
        let dataset = Store::new().map_err(|_| catalog_error())?;
        load(&dataset, &description)?;
        for entry in descriptions {
            load(&dataset, entry)?;
        }
        Ok(Self {
            description,
            dataset,
            outages: None,
            query_slots: Arc::new(Semaphore::new(4)),
        })
    }
}

fn load(dataset: &Store, description: &StoreDescription) -> Result<(), FacadeError> {
    let triples = turtle::render(description)?;
    dataset
        .load_from_reader(RdfFormat::NTriples, triples.as_bytes())
        .map_err(|_| catalog_error())
}

fn catalog_error() -> FacadeError {
    FacadeError::backend("the store catalog could not be initialized")
}
