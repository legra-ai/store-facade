//! HTTP interfaces for an embedded `StoreFacade`.

mod catalog;
mod description;
mod problem;
mod query;
mod query_request;
mod selector;
pub(crate) mod turtle;

pub use description::description_router;
pub use query::{
    catalog_router,
    sparql_router,
};
