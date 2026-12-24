use std::sync::Arc;

use oxigraph::model::{
    GraphName,
    Literal,
    NamedNode,
    Quad,
    Term,
};
use oxigraph::store::Store;
use rdf_structural_model::{
    self as model,
    LanguageTag,
    LiteralFacets,
};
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
    // bounded: one configured description with capped labels and capabilities.
    let quads = description
        .triples()
        .map(|triple| catalog_quad(&triple))
        .collect::<Result<Vec<_>, _>>()?;
    dataset.extend(quads).map_err(|_| catalog_error())
}

/// A description's triple in the store's terms. A description has no blank
/// nodes, triple terms or directional labels.
fn catalog_quad(triple: &model::Triple) -> Result<Quad, FacadeError> {
    let model::Subject::Iri(subject) = triple.subject() else {
        return Err(catalog_error());
    };
    let object: Term = match triple.object() {
        model::Term::Iri(iri) => NamedNode::new_unchecked(iri.as_str()).into(),
        model::Term::Literal(literal) => {
            let metadata = literal.metadata();
            match metadata.facets() {
                LiteralFacets::None => Literal::new_typed_literal(
                    literal.lexical(),
                    NamedNode::new_unchecked(metadata.datatype().as_str()),
                ),
                // Oxigraph keeps language tags in lower case.
                LiteralFacets::Language(tag) => Literal::new_language_tagged_literal_unchecked(
                    literal.lexical(),
                    tag.as_str().to_ascii_lowercase(),
                ),
                LiteralFacets::Directional { .. } => return Err(catalog_error()),
            }
            .into()
        }
        _ => return Err(catalog_error()),
    };
    Ok(Quad::new(
        NamedNode::new_unchecked(subject.as_str()),
        NamedNode::new_unchecked(triple.predicate().as_str()),
        object,
        GraphName::DefaultGraph,
    ))
}

fn catalog_error() -> FacadeError {
    FacadeError::backend("the store catalog could not be initialized")
}
