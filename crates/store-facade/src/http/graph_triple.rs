use core::num::NonZeroUsize;

use iri_rfc3987::Iri;
use oxigraph::model::{
    BaseDirection,
    Literal,
    NamedOrBlankNode,
    Term,
    Triple,
};
use rdf_line_codec::{
    LineEncoder,
    RdfVersion,
};
use rdf_structural_model::{
    self as model,
    BlankNodeId,
    LanguageTag,
};

/// The blank-node scope of a result. The store's own labels are written.
const SCOPE: &str = "urn:store-facade:result";

/// The deepest triple term a result may have.
pub(super) const TRIPLE_TERM_DEPTH: usize = 64;

/// The longest statement: none, because the store already holds the triple
/// in memory when it is written.
pub(super) const STATEMENT_BYTES: NonZeroUsize = NonZeroUsize::MAX;

/// A term of the store that RDF syntax cannot express.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct UnwritableTerm;

/// A triple of the store, borrowed for one of the RDF writers.
pub(super) struct GraphTriple<'a> {
    triple: &'a Triple,
    /// The object, copied when it is a triple term; every other triple is
    /// written from the store's own text.
    nested: Option<model::Term>,
}

impl<'a> GraphTriple<'a> {
    pub(super) fn try_new(triple: &'a Triple) -> Result<Self, UnwritableTerm> {
        let nested = match &triple.object {
            Term::Triple(object) => Some(Self::nested_term(object, TRIPLE_TERM_DEPTH)?),
            Term::NamedNode(_) | Term::BlankNode(_) | Term::Literal(_) => None,
        };
        Ok(Self { triple, nested })
    }

    /// The scope that the writers must be given.
    pub(super) fn scope() -> Iri<String> {
        Iri::known(SCOPE)
    }

    /// An encoder of N-Triples lines.
    pub(super) fn line_encoder() -> LineEncoder {
        LineEncoder::preserving_blank_node_labels(
            RdfVersion::V12,
            STATEMENT_BYTES,
            TRIPLE_TERM_DEPTH,
            Self::scope(),
        )
    }

    fn nested_term(triple: &Triple, depth: usize) -> Result<model::Term, UnwritableTerm> {
        let depth = depth.checked_sub(1).ok_or(UnwritableTerm)?;
        let subject = match &triple.subject {
            NamedOrBlankNode::NamedNode(node) => model::Subject::Iri(Self::iri(node.as_str())?),
            NamedOrBlankNode::BlankNode(node) => {
                model::Subject::BlankNode(Self::blank(node.as_str())?)
            }
        };
        let object = match &triple.object {
            Term::NamedNode(node) => model::Term::iri(Self::iri(node.as_str())?),
            Term::BlankNode(node) => model::Term::BlankNode(Self::blank(node.as_str())?),
            Term::Literal(literal) => model::Term::literal(Self::literal(literal)?),
            Term::Triple(nested) => Self::nested_term(nested, depth)?,
        };
        Ok(model::Term::triple(model::Triple::new(
            subject,
            Self::iri(triple.predicate.as_str())?,
            object,
        )))
    }

    fn iri(text: &str) -> Result<Iri<String>, UnwritableTerm> {
        Iri::parse_owned(text.to_owned()).map_err(|_| UnwritableTerm)
    }

    fn blank(label: &str) -> Result<BlankNodeId, UnwritableTerm> {
        BlankNodeId::try_new(Self::scope(), label.to_owned()).map_err(|_| UnwritableTerm)
    }

    fn literal(literal: &Literal) -> Result<model::Literal, UnwritableTerm> {
        let Some(language) = literal.language() else {
            return model::Literal::typed(literal.value(), Self::iri(literal.datatype().as_str())?)
                .map_err(|_| UnwritableTerm);
        };
        let language = LanguageTag::try_new(language.to_owned()).map_err(|_| UnwritableTerm)?;
        Ok(match literal.direction() {
            None => model::Literal::language_tagged(literal.value(), language),
            Some(direction) => {
                model::Literal::directional(literal.value(), language, Self::direction(direction))
            }
        })
    }

    const fn direction(direction: BaseDirection) -> model::BaseDirection {
        match direction {
            BaseDirection::Ltr => model::BaseDirection::Ltr,
            BaseDirection::Rtl => model::BaseDirection::Rtl,
        }
    }
}

/// Views a [`GraphTriple`] for one codec. Each codec has view types of its
/// own with the same shape. The store validated the text when it took the
/// terms, so the views need no second check.
macro_rules! triple_view {
    ($method:ident, $codec:ident) => {
        impl GraphTriple<'_> {
            pub(super) fn $method(&self) -> Result<$codec::TripleView<'_>, UnwritableTerm> {
                use $codec::{
                    BlankNodeView,
                    IriView,
                    LanguageView,
                    LiteralView,
                    ObjectView,
                    SubjectView,
                    TripleView,
                };

                let blank = |label| {
                    BlankNodeView::try_new(IriView::new_unchecked(SCOPE), label)
                        .map_err(|_| UnwritableTerm)
                };
                let subject = match &self.triple.subject {
                    NamedOrBlankNode::NamedNode(node) => {
                        SubjectView::Iri(IriView::new_unchecked(node.as_str()))
                    }
                    NamedOrBlankNode::BlankNode(node) => {
                        SubjectView::BlankNode(blank(node.as_str())?)
                    }
                };
                let object = match (&self.nested, &self.triple.object) {
                    (Some(nested), _) => ObjectView::from(nested),
                    (None, Term::NamedNode(node)) => {
                        ObjectView::Iri(IriView::new_unchecked(node.as_str()))
                    }
                    (None, Term::BlankNode(node)) => ObjectView::BlankNode(blank(node.as_str())?),
                    (None, Term::Literal(literal)) => {
                        let lexical = literal.value();
                        let language = literal.language().map(LanguageView::new_unchecked);
                        ObjectView::Literal(match (language, literal.direction()) {
                            (Some(language), Some(direction)) => LiteralView::directional(
                                lexical,
                                language,
                                Self::direction(direction),
                            ),
                            (Some(language), None) => {
                                LiteralView::language_tagged(lexical, language)
                            }
                            (None, _) => LiteralView::typed(
                                lexical,
                                IriView::new_unchecked(literal.datatype().as_str()),
                            )
                            .map_err(|_| UnwritableTerm)?,
                        })
                    }
                    (None, Term::Triple(_)) => return Err(UnwritableTerm),
                };
                Ok(TripleView::new(
                    subject,
                    IriView::new_unchecked(self.triple.predicate.as_str()),
                    object,
                ))
            }
        }
    };
}

triple_view!(line_view, rdf_line_codec);
#[cfg(feature = "embedded-oxigraph")]
triple_view!(turtle_view, rdf_turtle_codec);
