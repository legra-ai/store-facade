use std::sync::Arc;

use oxigraph::model::{
    Triple,
    Variable,
};
use oxigraph::sparql::QuerySolution;

/// One streamed result of an Oxigraph store.
///
/// A `SELECT` result opens with [`ResultItem::Variables`] and a `CONSTRUCT`
/// or `DESCRIBE` result with [`ResultItem::Graph`], so a consumer knows the
/// result form, and a `SELECT` result's projection, before the first value
/// arrives and even when none does.
#[derive(Debug)]
pub enum ResultItem {
    /// Opens a `SELECT` result: the projected variables, in order.
    Variables(Arc<[Variable]>),
    /// A `SELECT` solution.
    Solution(QuerySolution),
    /// The answer of an `ASK` query.
    Boolean(bool),
    /// Opens a `CONSTRUCT` or `DESCRIBE` result.
    Graph,
    /// A `CONSTRUCT` or `DESCRIBE` triple.
    Triple(Triple),
}
