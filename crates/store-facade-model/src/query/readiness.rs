use core::future::Future;

use tokio_util::sync::CancellationToken;

use crate::{
    FacadeError,
    QueryStore,
    QueryTimeout,
};

/// A backend-specific check that the read-only query path is ready.
///
/// A successful probe confirms that a lightweight query reached successful
/// completion. It does not establish write readiness, health of other stores,
/// or support for optional capabilities.
pub trait QueryReadiness: QueryStore {
    /// Runs the binding's read-only probe within the supplied time budget.
    ///
    /// # Errors
    ///
    /// Returns a typed cancellation, timeout, or execution error when the
    /// probe cannot establish readiness.
    fn probe_query(
        &self,
        timeout: QueryTimeout,
        cancellation: CancellationToken,
    ) -> impl Future<Output = Result<(), FacadeError>> + Send;
}
