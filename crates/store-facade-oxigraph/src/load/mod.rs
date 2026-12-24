//! Loading RDF documents: a codec reads the source, a bounded channel carries
//! the quads, and Oxigraph's bulk loader stores them.

mod batch;
mod document;
mod error;
mod feed;
mod format;
mod limits;
mod quads;
mod task;

pub use format::RdfFormat;
pub(crate) use task::LoadTask;

#[cfg(test)]
mod tests;
