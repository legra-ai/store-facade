use core::mem;

use oxigraph::model::{
    GraphName,
    NamedOrBlankNode,
    Quad,
    Term,
};

/// Quads that cross the channel together.
#[derive(Debug, Default)]
pub(super) struct Batch {
    // bounded: at most Self::QUADS quads, and one quad past Self::TEXT_BYTES.
    quads: Vec<Quad>,
    text_bytes: usize,
}

impl Batch {
    pub(super) const QUADS: usize = 1024;
    pub(super) const TEXT_BYTES: usize = 256 * 1024;

    pub(super) fn push(&mut self, quad: Quad) {
        if self.quads.capacity() == 0 {
            self.quads.reserve_exact(Self::QUADS);
        }
        self.text_bytes += Self::quad_bytes(&quad);
        self.quads.push(quad);
    }

    pub(super) const fn is_full(&self) -> bool {
        self.quads.len() >= Self::QUADS || self.text_bytes >= Self::TEXT_BYTES
    }

    pub(super) const fn is_empty(&self) -> bool {
        self.quads.is_empty()
    }

    /// The batch so far, leaving an empty one.
    pub(super) const fn take(&mut self) -> Self {
        mem::replace(
            self,
            Self {
                quads: Vec::new(),
                text_bytes: 0,
            },
        )
    }

    /// The bytes of the terms' text.
    pub(super) const fn text_bytes(&self) -> usize {
        self.text_bytes
    }

    pub(super) fn into_quads(self) -> std::vec::IntoIter<Quad> {
        self.quads.into_iter()
    }

    fn quad_bytes(quad: &Quad) -> usize {
        let graph = match &quad.graph_name {
            GraphName::NamedNode(node) => node.as_str().len(),
            GraphName::BlankNode(_) | GraphName::DefaultGraph => 0,
        };
        graph
            + Self::subject_bytes(&quad.subject)
            + quad.predicate.as_str().len()
            + Self::term_bytes(&quad.object)
    }

    fn subject_bytes(subject: &NamedOrBlankNode) -> usize {
        match subject {
            NamedOrBlankNode::NamedNode(node) => node.as_str().len(),
            NamedOrBlankNode::BlankNode(_) => 0,
        }
    }

    fn term_bytes(term: &Term) -> usize {
        match term {
            Term::NamedNode(node) => node.as_str().len(),
            Term::BlankNode(_) => 0,
            Term::Literal(literal) => literal.value().len() + literal.datatype().as_str().len(),
            Term::Triple(triple) => {
                Self::subject_bytes(&triple.subject)
                    + triple.predicate.as_str().len()
                    + Self::term_bytes(&triple.object)
            }
        }
    }
}
