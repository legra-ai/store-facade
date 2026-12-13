use oxigraph::model::{
    GraphName,
    NamedNode,
    NamedOrBlankNode,
};
use oxigraph::sparql::QueryDataset as OxigraphDataset;
use store_facade_model::QueryDataset;

/// A caller's protocol dataset, applied over the query's own `FROM` clauses
/// and the store's union default graph.
pub(crate) struct CallerDataset<'a>(&'a QueryDataset);

impl<'a> CallerDataset<'a> {
    pub(crate) const fn new(dataset: &'a QueryDataset) -> Self {
        Self(dataset)
    }

    /// Replaces the evaluated dataset when the caller specified one.
    ///
    /// As the SPARQL 1.1 Protocol prescribes, a dataset with only default
    /// graphs leaves no named graph available, and one with only named
    /// graphs evaluates over an empty default graph.
    pub(crate) fn apply(&self, target: &mut OxigraphDataset) {
        if self.0.is_empty() {
            return;
        }
        // bounded: at most `DescriptionLimit::DatasetGraphs` graphs.
        let defaults = self
            .0
            .default_graphs()
            .iter()
            .map(|graph| GraphName::NamedNode(NamedNode::new_unchecked(graph.as_str())))
            .collect();
        // bounded: at most `DescriptionLimit::DatasetGraphs` graphs.
        let named = self
            .0
            .named_graphs()
            .iter()
            .map(|graph| NamedOrBlankNode::NamedNode(NamedNode::new_unchecked(graph.as_str())))
            .collect();
        target.set_default_graph(defaults);
        target.set_available_named_graphs(named);
    }
}
