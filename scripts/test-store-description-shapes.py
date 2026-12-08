"""Validate the Store Facade SHACL profile against public RDF descriptions."""

from pathlib import Path
import sys

from pyshacl import validate
from rdflib import Graph, Literal, Namespace, RDF, RDFS, URIRef

VOCABULARY = (
    Path(__file__).resolve().parents[1]
    / "crates/store-facade-model/src/vocabulary"
)
SF = Namespace("https://ns.legra.ai/store-facade#")
SD = Namespace("http://www.w3.org/ns/sparql-service-description#")
STORE = URIRef("https://example.org/stores/sales")


def check(shapes, graph, expected, name):
    conforms, _, report = validate(graph, shacl_graph=shapes)
    if conforms != expected:
        raise AssertionError(f"{name}: unexpected SHACL result\n{report}")


def main():
    shapes = Graph().parse(VOCABULARY / "store-description-shapes.ttl")
    ontology = Graph().parse(VOCABULARY / "store-facade.ttl")
    owl = Namespace("http://www.w3.org/2002/07/owl#")
    ontology_iri = URIRef("https://ns.legra.ai/store-facade")
    if (ontology_iri, RDF.type, owl.Ontology) not in ontology:
        raise AssertionError("missing the Store Facade ontology declaration")

    for term, kind in {
        SF.Store: owl.Class,
        SF.CapabilityAssertion: owl.Class,
        SF.CapabilityState: owl.Class,
        SF.slug: owl.DatatypeProperty,
        SF.capabilityAssertion: owl.ObjectProperty,
        SF.capability: owl.ObjectProperty,
        SF.role: owl.ObjectProperty,
        SF.state: owl.ObjectProperty,
    }.items():
        if (term, RDF.type, kind) not in ontology:
            raise AssertionError(f"missing explicit OWL term type for {term}")
        if (term, RDFS.isDefinedBy, ontology_iri) not in ontology:
            raise AssertionError(f"missing ontology membership for {term}")

    for graph in (ontology, shapes):
        local_terms = {
            term
            for term in graph.subjects(RDF.type)
            if isinstance(term, URIRef) and term.startswith(str(SF))
        }
        for term in sorted(local_terms):
            for predicate in (RDFS.label, RDFS.comment):
                if not any(
                    isinstance(value, Literal)
                    and value.language == "en"
                    and str(value).strip()
                    for value in graph.objects(term, predicate)
                ):
                    raise AssertionError(f"{term} needs an English {predicate}")

    description = Graph()
    description.add((STORE, RDF.type, SF.Store))
    description.add((STORE, SF.slug, Literal("sales-eu")))
    description.add((STORE, RDFS.label, Literal("Sales", lang="en")))
    description.add((STORE, SD.supportedLanguage, SD.SPARQL11Query))
    check(shapes, description, True, "store with an enabled capability")

    assertion = URIRef("urn:store-facade:assertion:" + "a" * 64 + ":" + "b" * 64)
    with_assertion = Graph()
    with_assertion += description
    with_assertion.add((STORE, SF.capabilityAssertion, assertion))
    with_assertion.add((assertion, RDF.type, SF.CapabilityAssertion))
    with_assertion.add((assertion, SF.role, SD.feature))
    with_assertion.add((assertion, SF.capability, SF.FullTextSearch))
    with_assertion.add((assertion, SF.state, SF.Disabled))
    check(shapes, with_assertion, True, "store with a disabled capability")
    with_assertion.add((assertion, SF.state, SF.Enabled))
    check(shapes, with_assertion, False, "conflicting assertion states")
    with_assertion.remove((assertion, SF.state, None))
    check(shapes, with_assertion, False, "missing assertion state")
    with_assertion.add((assertion, SF.state, SF.OtherState))
    check(shapes, with_assertion, False, "undefined assertion state")

    replacements = [
        (RDF.type, None, "missing type"),
        (RDF.type, SF.OtherType, "incorrect type"),
        (SF.slug, None, "missing slug"),
        (SF.slug, Literal("sales--eu"), "double hyphen"),
        (SF.slug, Literal("sales-"), "trailing hyphen"),
        (SF.slug, Literal("sales\n"), "trailing newline"),
        (SF.slug, Literal("1sales"), "invalid start"),
        (SF.slug, Literal("s" * 64), "slug length"),
        (RDFS.label, None, "missing label"),
        (RDFS.label, Literal("Sales"), "untagged label"),
        (RDFS.label, Literal("  ", lang="en"), "blank label"),
        (SD.supportedLanguage, Literal("SPARQL"), "literal capability"),
    ]
    for predicate, value, name in replacements:
        invalid = Graph()
        invalid += description
        invalid.remove((STORE, predicate, None))
        if value is not None:
            invalid.add((STORE, predicate, value))
        check(shapes, invalid, False, name)

    for predicate, value, name in [
        (RDF.type, SF.OtherType, "extra type"),
        (SF.slug, Literal("other"), "duplicate slug"),
        (RDFS.label, Literal("Other", lang="en"), "duplicate label language"),
        (SF.internalEndpoint, Literal("private"), "private binding field"),
    ]:
        invalid = Graph()
        invalid += description
        invalid.add((STORE, predicate, value))
        check(shapes, invalid, False, name)

    for path in sys.argv[1:]:
        check(shapes, Graph().parse(path, format="turtle"), True, path)


if __name__ == "__main__":
    main()
