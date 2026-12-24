use core::error::Error;
use core::fmt::{
    self,
    Display,
};

use oxigraph::store::StorageError;
use rdf_structural_model::DocumentPosition;
use store_facade_model::FacadeError;

/// Why a document could not be read to its end.
#[derive(Debug)]
pub(super) struct DocumentError {
    reason: Box<dyn Error + Send + Sync>,
    /// Where in the document reading failed; `None` when the source failed,
    /// which says nothing about the document.
    position: Option<DocumentPosition>,
}

impl DocumentError {
    pub(super) fn new(
        reason: impl Error + Send + Sync + 'static,
        position: Option<DocumentPosition>,
    ) -> Self {
        Self {
            reason: Box::new(reason),
            position,
        }
    }
}

impl Display for DocumentError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.position {
            Some(position) => write!(formatter, "invalid data at {position}: {}", self.reason),
            None => write!(formatter, "the data could not be read: {}", self.reason),
        }
    }
}

impl From<DocumentError> for FacadeError {
    fn from(error: DocumentError) -> Self {
        Self::backend(error.to_string())
    }
}

/// Why the bulk loader stopped before it could commit.
#[derive(Debug)]
pub(super) enum LoadStop {
    /// The document ended early: it is invalid, or its reader was dropped.
    Abandoned,
    /// The store failed.
    Storage(StorageError),
}

impl From<StorageError> for LoadStop {
    fn from(error: StorageError) -> Self {
        Self::Storage(error)
    }
}
