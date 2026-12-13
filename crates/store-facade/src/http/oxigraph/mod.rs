//! The SPARQL query path over embedded Oxigraph stores.

mod encoder;
mod router;
mod terms;

pub use router::oxigraph_router;

#[cfg(test)]
mod tests;
