/// The store-facade namespace, `https://ns.legra.ai/store-facade#` (prefix `sf`).
pub const SF: &str = "https://ns.legra.ai/store-facade#";
/// W3C SPARQL 1.1 Service Description.
pub const SD: &str = "http://www.w3.org/ns/sparql-service-description#";
/// W3C entailment regimes.
pub const ENT: &str = "http://www.w3.org/ns/entailment/";
/// RDF.
pub const RDF: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";
/// RDF Schema.
pub const RDFS: &str = "http://www.w3.org/2000/01/rdf-schema#";
/// XML Schema datatypes.
pub const XSD: &str = "http://www.w3.org/2001/XMLSchema#";

/// The vendored Logical Store Ontology in Turtle.
pub const TURTLE: &str = include_str!("store-facade.ttl");

/// The identifier of the Logical Store Ontology.
pub const ONTOLOGY_IRI: &str = "https://ns.legra.ai/store-facade";

/// SHACL Core shapes for the public store description.
pub const DESCRIPTION_SHAPES_TURTLE: &str = include_str!("store-description-shapes.ttl");
