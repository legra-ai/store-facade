//! Embedded runtime for querying logical stores through operator bindings.

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;

use store_facade_model::{
    Binder,
    CancellableStream,
    FacadeError,
    QueryReadiness,
    QueryRequest,
    QueryStore,
    QueryTimeout,
    StoreBinding,
    StoreDescription,
    StoreIri,
    StoreSlug,
};
use tokio_util::sync::CancellationToken;

mod catalog;
pub mod http;
mod outage_history;
mod readiness;

/// A typed reference supplied by a caller to select a logical store.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoreSelector<'a> {
    /// The store's canonical IRI.
    Iri(&'a StoreIri),
    /// The store's configured slug.
    Slug(&'a StoreSlug),
}

/// An embedded facade serving stores opened by one binder.
///
/// The built-in catalog is served through the HTTP routers. Construct the
/// facade at application startup, then use the Store IRI to read a
/// description or submit a query without starting an HTTP listener.
pub struct StoreFacade<S> {
    catalog: catalog::Catalog,
    // bounded: at most MAX_STORES operator-configured bindings.
    stores: BTreeMap<StoreIri, S>,
    // bounded: one slug per configured store plus the catalog.
    slugs: BTreeMap<StoreSlug, StoreIri>,
    default_store: Option<StoreIri>,
}

impl<S: QueryStore> StoreFacade<S> {
    /// Maximum number of bindings accepted by this embedded facade.
    pub const MAX_STORES: usize = 64;

    /// Opens the configured stores using their binder.
    ///
    /// # Errors
    ///
    /// Returns an error for duplicate Store IRIs or slugs, too many bindings,
    /// failures opening a store, or a binder returning a store with an
    /// unexpected IRI.
    pub fn bind<B>(
        binder: &B,
        bindings: impl IntoIterator<Item = StoreBinding<B::Config>>,
    ) -> Result<Self, FacadeError>
    where
        B: Binder<Store = S>,
    {
        // bounded: validate at most MAX_STORES entries before opening stores.
        let mut configured = BTreeMap::new();
        for binding in bindings {
            if configured.len() == Self::MAX_STORES {
                return Err(FacadeError::StoreLimitExceeded {
                    limit: Self::MAX_STORES,
                });
            }
            if binding.store().as_str() == catalog::STORE_IRI {
                return Err(FacadeError::DuplicateStore {
                    store: Box::new(binding.store().clone()),
                });
            }
            match configured.entry(binding.store().clone()) {
                Entry::Vacant(entry) => entry.insert(binding),
                Entry::Occupied(entry) => {
                    return Err(FacadeError::DuplicateStore {
                        store: Box::new(entry.key().clone()),
                    });
                }
            };
        }

        let mut stores = BTreeMap::new();
        let mut slugs = BTreeMap::new();
        for (expected, binding) in configured {
            let store = binder.bind(binding)?;
            let description = store.description();
            let actual = description.iri();
            if actual != &expected {
                return Err(FacadeError::StoreMismatch {
                    requested: Box::new(expected),
                    actual: Box::new(actual.clone()),
                });
            }
            let slug = description.slug();
            if slug.as_str() == catalog::STORE_SLUG {
                return Err(FacadeError::DuplicateStoreSlug { slug: slug.clone() });
            }
            match slugs.entry(slug.clone()) {
                Entry::Vacant(entry) => entry.insert(expected.clone()),
                Entry::Occupied(entry) => {
                    return Err(FacadeError::DuplicateStoreSlug {
                        slug: entry.key().clone(),
                    });
                }
            };
            stores.insert(expected, store);
        }
        let catalog = catalog::Catalog::new(stores.values().map(QueryStore::description))?;
        slugs.insert(
            catalog.description.slug().clone(),
            catalog.description.iri().clone(),
        );
        Ok(Self {
            catalog,
            stores,
            slugs,
            default_store: None,
        })
    }

    /// Selects `store` when a request names none.
    ///
    /// # Errors
    ///
    /// [`FacadeError::UnknownStore`] unless `store` is configured or the
    /// catalog.
    pub fn with_default_store(mut self, store: StoreIri) -> Result<Self, FacadeError> {
        self.description(&store)?;
        self.default_store = Some(store);
        Ok(self)
    }

    /// Resolves all supplied selectors to one configured Store IRI, or to
    /// the default store when none is supplied.
    ///
    /// # Errors
    ///
    /// Returns an error if no selector was supplied and no default store is
    /// set, a selector names an unknown store, or two selectors resolve to
    /// different stores.
    pub fn resolve_store(&self, selectors: &[StoreSelector<'_>]) -> Result<&StoreIri, FacadeError> {
        let Some((first, rest)) = selectors.split_first() else {
            return self
                .default_store
                .as_ref()
                .ok_or(FacadeError::MissingStoreSelector);
        };
        let selected = self.resolve_selector(*first)?;
        for selector in rest {
            if self.resolve_selector(*selector)? != selected {
                return Err(FacadeError::ConflictingStoreSelectors);
            }
        }
        Ok(selected)
    }

    fn resolve_selector(&self, selector: StoreSelector<'_>) -> Result<&StoreIri, FacadeError> {
        match selector {
            StoreSelector::Iri(iri) => Ok(self.description(iri)?.iri()),
            StoreSelector::Slug(slug) => self.resolve_slug(slug),
        }
    }

    /// Resolves a configured slug to its canonical Store IRI.
    ///
    /// # Errors
    ///
    /// [`FacadeError::UnknownStoreSlug`] if no binding exposes the slug.
    pub fn resolve_slug(&self, slug: &StoreSlug) -> Result<&StoreIri, FacadeError> {
        self.slugs
            .get(slug)
            .ok_or_else(|| FacadeError::UnknownStoreSlug { slug: slug.clone() })
    }

    /// The Store IRIs served, the catalog's included.
    pub fn store_iris(&self) -> impl Iterator<Item = &StoreIri> + Clone {
        core::iter::once(self.catalog.description.iri()).chain(self.stores.keys())
    }

    /// Reads the public description for the specified Store IRI.
    ///
    /// # Errors
    ///
    /// [`FacadeError::UnknownStore`] if no binding serves the IRI.
    pub fn description(&self, store: &StoreIri) -> Result<&StoreDescription, FacadeError> {
        if store == self.catalog.description.iri() {
            return Ok(&self.catalog.description);
        }
        Ok(self.store(store)?.description())
    }

    /// Checks and starts a query, preserving the backend's fallible stream.
    ///
    /// # Errors
    ///
    /// Returns [`FacadeError::UnknownStore`] if no binding serves the IRI, or
    /// an error specified by [`QueryStore::query`].
    pub async fn query(
        &self,
        request: QueryRequest,
        cancellation: CancellationToken,
    ) -> Result<CancellableStream<S::Stream>, FacadeError> {
        self.store(request.store())?
            .query(request, cancellation)
            .await
    }

    fn store(&self, iri: &StoreIri) -> Result<&S, FacadeError> {
        self.stores
            .get(iri)
            .ok_or_else(|| FacadeError::UnknownStore {
                store: Box::new(iri.clone()),
            })
    }
}

impl<S: QueryReadiness> StoreFacade<S> {
    /// Probes the configured store's read-only query path.
    ///
    /// # Errors
    ///
    /// Returns [`FacadeError::UnknownStore`] if the IRI has no binding, or the
    /// binding's probe error when readiness could not be established.
    pub async fn probe_query(
        &self,
        store: &StoreIri,
        timeout: QueryTimeout,
        cancellation: CancellationToken,
    ) -> Result<(), FacadeError> {
        self.store(store)?.probe_query(timeout, cancellation).await
    }
}
