//! Embedded runtime for querying a logical store through its operator binding.

use store_facade_model::{
    Binder,
    CancellableStream,
    FacadeError,
    QueryRequest,
    QueryStore,
    StoreBinding,
    StoreDescription,
    StoreIri,
};
use tokio_util::sync::CancellationToken;

/// An embedded facade serving one configured logical store.
///
/// Construct it at application startup, then use the Store IRI to read its
/// description and submit queries without starting an HTTP listener.
pub struct StoreFacade<S> {
    store: S,
}

impl<S: QueryStore> StoreFacade<S> {
    /// Opens the configured store using its binder.
    ///
    /// # Errors
    ///
    /// Returns the binder's error if opening fails, or
    /// [`FacadeError::StoreMismatch`] if the binder opened the wrong store.
    pub fn bind<B>(binder: &B, binding: StoreBinding<B::Config>) -> Result<Self, FacadeError>
    where
        B: Binder<Store = S>,
    {
        let expected = binding.store().clone();
        let facade = Self {
            store: binder.bind(binding)?,
        };
        facade.description(&expected)?;
        Ok(facade)
    }

    /// Reads the public description for the specified Store IRI.
    ///
    /// # Errors
    ///
    /// [`FacadeError::StoreMismatch`] if this facade serves a different store.
    pub fn description(&self, store: &StoreIri) -> Result<&StoreDescription, FacadeError> {
        let description = self.store.description();
        if description.iri() != store {
            return Err(FacadeError::StoreMismatch {
                requested: Box::new(store.clone()),
                actual: Box::new(description.iri().clone()),
            });
        }
        Ok(description)
    }

    /// Checks and starts a query, preserving the backend's fallible stream.
    ///
    /// # Errors
    ///
    /// Returns a request-validation, cancellation or execution error as
    /// specified by [`QueryStore::query`].
    pub async fn query(
        &self,
        request: QueryRequest,
        cancellation: CancellationToken,
    ) -> Result<CancellableStream<S::Stream>, FacadeError> {
        self.store.query(request, cancellation).await
    }
}
