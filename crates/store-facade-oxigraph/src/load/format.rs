/// An RDF syntax that [`OxigraphStore::load`](crate::OxigraphStore::load)
/// reads, in its RDF 1.2 version where it has one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RdfFormat {
    /// N-Triples.
    NTriples,
    /// N-Quads.
    NQuads,
    /// Turtle.
    Turtle,
    /// `TriG`.
    TriG,
    /// RDF/XML.
    RdfXml,
    /// JSON-LD 1.1. A document that refers to a remote context is refused.
    JsonLd,
}
