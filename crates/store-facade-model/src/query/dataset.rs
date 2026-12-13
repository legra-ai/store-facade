use iri_rfc3987::Iri;
use serde::{
    Deserialize,
    Serialize,
};

use crate::{
    DescriptionLimit,
    FacadeError,
};

/// The RDF dataset a caller specifies for one SPARQL query, as the
/// `default-graph-uri` and `named-graph-uri` parameters of the SPARQL 1.1
/// Protocol do.
///
/// An empty dataset leaves the query's own `FROM` and `FROM NAMED` clauses,
/// or the store's default dataset, in force. A non-empty one replaces them.
/// It holds at most [`DescriptionLimit::DatasetGraphs`] graph IRIs in total.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "DatasetWire", into = "DatasetWire")]
pub struct QueryDataset {
    // bounded: together with `named_graphs`, at most
    // `DescriptionLimit::DatasetGraphs` IRIs.
    default_graphs: Vec<Iri<String>>,
    named_graphs: Vec<Iri<String>>,
}

impl QueryDataset {
    /// The empty dataset.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            default_graphs: Vec::new(),
            named_graphs: Vec::new(),
        }
    }

    /// Adds `graph` to the default graph, which is the merge of every
    /// default graph IRI.
    ///
    /// # Errors
    ///
    /// [`FacadeError::LimitExceeded`] past [`DescriptionLimit::DatasetGraphs`].
    pub fn with_default_graph(mut self, graph: Iri<String>) -> Result<Self, FacadeError> {
        self.check_room()?;
        self.default_graphs.push(graph);
        Ok(self)
    }

    /// Adds `graph` as a named graph.
    ///
    /// # Errors
    ///
    /// [`FacadeError::LimitExceeded`] past [`DescriptionLimit::DatasetGraphs`].
    pub fn with_named_graph(mut self, graph: Iri<String>) -> Result<Self, FacadeError> {
        self.check_room()?;
        self.named_graphs.push(graph);
        Ok(self)
    }

    /// The graphs merged into the default graph, in the caller's order.
    #[must_use]
    pub fn default_graphs(&self) -> &[Iri<String>] {
        &self.default_graphs
    }

    /// The named graphs, in the caller's order.
    #[must_use]
    pub fn named_graphs(&self) -> &[Iri<String>] {
        &self.named_graphs
    }

    /// Whether the caller specified no graph at all.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.default_graphs.is_empty() && self.named_graphs.is_empty()
    }

    fn check_room(&self) -> Result<(), FacadeError> {
        if self.default_graphs.len() + self.named_graphs.len()
            >= DescriptionLimit::DatasetGraphs.max()
        {
            return Err(FacadeError::LimitExceeded {
                limit: DescriptionLimit::DatasetGraphs,
            });
        }
        Ok(())
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct DatasetWire {
    // bounded: checked against `DescriptionLimit::DatasetGraphs` on
    // conversion; the enclosing document bounds the input.
    #[serde(default)]
    default_graphs: Vec<Iri<String>>,
    #[serde(default)]
    named_graphs: Vec<Iri<String>>,
}

impl TryFrom<DatasetWire> for QueryDataset {
    type Error = FacadeError;

    fn try_from(wire: DatasetWire) -> Result<Self, FacadeError> {
        let defaults = wire.default_graphs.into_iter().map(|graph| (true, graph));
        let named = wire.named_graphs.into_iter().map(|graph| (false, graph));
        defaults
            .chain(named)
            .try_fold(Self::new(), |dataset, (default, graph)| {
                if default {
                    dataset.with_default_graph(graph)
                } else {
                    dataset.with_named_graph(graph)
                }
            })
    }
}

impl From<QueryDataset> for DatasetWire {
    fn from(dataset: QueryDataset) -> Self {
        Self {
            default_graphs: dataset.default_graphs,
            named_graphs: dataset.named_graphs,
        }
    }
}
