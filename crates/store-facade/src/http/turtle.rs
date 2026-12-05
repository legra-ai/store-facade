use core::fmt::Write;

use oxrdf::{
    LiteralRef,
    NamedNodeRef,
    TermRef,
};
use rdf_structural_model::{
    LiteralFacets,
    Subject,
    Term,
};
use store_facade_model::{
    FacadeError,
    StoreDescription,
};

pub(super) fn render(description: &StoreDescription) -> Result<String, FacadeError> {
    // bounded: one configured StoreDescription with capped labels and
    // capabilities. This buffers one description and does not read from the
    // store's dataset.
    let mut output = String::new();
    for triple in description.triples() {
        let Subject::Iri(subject) = triple.subject() else {
            return Err(invalid_description());
        };
        let subject = NamedNodeRef::new_unchecked(subject.as_str());
        let predicate = NamedNodeRef::new_unchecked(triple.predicate().as_str());
        let object = match triple.object() {
            Term::Iri(iri) => TermRef::NamedNode(NamedNodeRef::new_unchecked(iri.as_str())),
            Term::Literal(literal) => {
                let metadata = literal.metadata();
                let value = match metadata.facets() {
                    LiteralFacets::None => LiteralRef::new_typed_literal(
                        literal.lexical(),
                        NamedNodeRef::new_unchecked(metadata.datatype().as_str()),
                    ),
                    LiteralFacets::Language(tag) => {
                        LiteralRef::new_language_tagged_literal_unchecked(
                            literal.lexical(),
                            tag.as_str(),
                        )
                    }
                    LiteralFacets::Directional { .. } => return Err(invalid_description()),
                };
                TermRef::Literal(value)
            }
            _ => return Err(invalid_description()),
        };
        writeln!(output, "{subject} {predicate} {object} .").map_err(|_| invalid_description())?;
    }
    Ok(output)
}

fn invalid_description() -> FacadeError {
    FacadeError::backend("the store description could not be written")
}
