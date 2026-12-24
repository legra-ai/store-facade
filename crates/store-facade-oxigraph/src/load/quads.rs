use core::hash::BuildHasher;
use std::hash::RandomState;

use oxigraph::model::{
    BaseDirection,
    BlankNode,
    GraphName,
    Literal,
    NamedNode,
    NamedOrBlankNode,
    Quad,
    Term,
    Triple,
};
use rdf_structural_model::{
    self as model,
    BlankNodeId,
    LiteralFacets,
};

/// Turns the statements of one document into quads of the store.
///
/// Blank nodes get identifiers of their own in every load, so documents never
/// share one. An identifier is a keyed hash of the document's label: nothing
/// is remembered per node, however many the document has.
pub(super) struct DocumentQuads {
    high: RandomState,
    low: RandomState,
}

impl DocumentQuads {
    pub(super) fn new() -> Self {
        Self {
            high: RandomState::new(),
            low: RandomState::new(),
        }
    }

    pub(super) fn quad(&self, quad: &model::Quad<&str>) -> Quad {
        let graph = match quad.graph() {
            model::GraphName::Default => GraphName::DefaultGraph,
            model::GraphName::Iri(iri) => Self::named(iri.as_str()).into(),
            model::GraphName::BlankNode(node) => self.blank(node).into(),
            model::GraphName::Extension(never) => match *never {},
        };
        self.triple(quad.triple()).in_graph(graph)
    }

    pub(super) fn triple(&self, triple: &model::Triple<&str>) -> Triple {
        let subject: NamedOrBlankNode = match triple.subject() {
            model::Subject::Iri(iri) => Self::named(iri.as_str()).into(),
            model::Subject::BlankNode(node) => self.blank(node).into(),
            model::Subject::Extension(never) => match *never {},
        };
        Triple::new(
            subject,
            Self::named(triple.predicate().as_str()),
            self.term(triple.object()),
        )
    }

    fn term(&self, term: &model::Term<&str>) -> Term {
        match term {
            model::Term::Iri(iri) => Self::named(iri.as_str()).into(),
            model::Term::BlankNode(node) => self.blank(node).into(),
            model::Term::Literal(literal) => Self::literal(literal).into(),
            model::Term::Triple(triple) => self.triple(triple).into(),
            model::Term::Extension(never) => match *never {},
        }
    }

    /// The codec has validated the IRI.
    fn named(iri: &str) -> NamedNode {
        NamedNode::new_unchecked(iri)
    }

    fn blank(&self, node: &BlankNodeId<&str>) -> BlankNode {
        /// Makes the first hexadecimal digit a letter, so that the identifier
        /// is a valid label in every syntax, `rdf:nodeID` included.
        const LETTER: u128 = 0xA << 124;
        let label = node.label();
        let hash =
            u128::from(self.high.hash_one(label)) << 64 | u128::from(self.low.hash_one(label));
        BlankNode::new_from_unique_id(hash | LETTER)
    }

    /// Oxigraph keeps language tags in lower case.
    fn literal(literal: &model::Literal<&str>) -> Literal {
        let lexical = literal.lexical();
        let metadata = literal.metadata();
        match metadata.facets() {
            LiteralFacets::None => {
                Literal::new_typed_literal(lexical, Self::named(metadata.datatype().as_str()))
            }
            LiteralFacets::Language(language) => Literal::new_language_tagged_literal_unchecked(
                lexical,
                language.as_str().to_ascii_lowercase(),
            ),
            LiteralFacets::Directional {
                language,
                direction,
            } => Literal::new_directional_language_tagged_literal_unchecked(
                lexical,
                language.as_str().to_ascii_lowercase(),
                match direction {
                    model::BaseDirection::Ltr => BaseDirection::Ltr,
                    model::BaseDirection::Rtl => BaseDirection::Rtl,
                },
            ),
        }
    }
}
