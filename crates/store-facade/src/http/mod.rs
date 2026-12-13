//! HTTP interfaces for an embedded `StoreFacade`.

#[cfg(feature = "embedded-oxigraph")]
mod body;
mod catalog;
mod description;
mod description_format;
mod negotiation;
#[cfg(feature = "embedded-oxigraph")]
mod oxigraph;
mod problem;
mod problem_code;
mod query;
mod query_request;
mod requirements;
#[cfg(feature = "embedded-oxigraph")]
mod result_format;
mod selector;
mod store_location;
pub(crate) mod turtle;

pub use description::description_router;
#[cfg(feature = "embedded-oxigraph")]
pub use oxigraph::oxigraph_router;
pub use problem_code::ProblemCode;
pub use query::{
    catalog_router,
    sparql_router,
};
