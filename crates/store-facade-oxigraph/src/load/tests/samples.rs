use oxigraph::model::dataset::CanonicalizationAlgorithm;
use oxigraph::model::{
    Dataset,
    Quad,
};
use oxrdfio::{
    JsonLdProfileSet,
    RdfFormat as ReferenceFormat,
    RdfParser,
};
use tokio::io::AsyncRead;

use super::super::RdfFormat;
use super::super::document::Document;
use super::super::error::DocumentError;

/// One document per format, with the constructs of its syntax.
pub(super) const SAMPLES: [(RdfFormat, &str); 6] = [
    (
        RdfFormat::NTriples,
        r#"# comment
<urn:s> <urn:p> <urn:o> .
_:a <urn:p> _:b . # trailing
_:b <urn:p> "tab\t quote\" \u00E9 \U0001F600 é" .
<urn:s> <urn:p> "chat"@FR-be .
<urn:s> <urn:p> "x"@ar--rtl .
<urn:s> <urn:p> "1"^^<http://www.w3.org/2001/XMLSchema#integer> .
<urn:s> <urn:says> <<( _:a <urn:p> "n" )>> .
"#,
    ),
    (
        RdfFormat::NQuads,
        "<urn:s> <urn:p> <urn:o> <urn:g> .\r\n\r\n_:a <urn:p> \"v\" _:g .\n_:a <urn:p> \"v\"^^<urn:d> .\n",
    ),
    (
        RdfFormat::Turtle,
        r#"@prefix : <http://example.org/> .
PREFIX x: <http://example.org/x#>
@base <http://example.org/base/> .
:s a x:T ; :p 1, -2.5, 3e0, true ; :q "a", 'b'@en, """long "quoted"
text""" .
<rel> :list ( 1 [ :p :o ] () ) .
[] :p _:a . _:a :p\-q x:%41 .
:s :r :o ~ :id {| :since 2020 |} .
<< :s :p2 :o2 >> :by :me .
"#,
    ),
    (
        RdfFormat::TriG,
        r#"@prefix : <http://example.org/> .
:s :p :o .
:g { :s :p _:a . _:a :q "x" }
GRAPH _:g { [ :p 1 ] :q 2 . }
:empty {}
{ :s :p2 _:a }
"#,
    ),
    (
        RdfFormat::RdfXml,
        r##"<?xml version="1.0"?>
<!DOCTYPE rdf:RDF [<!ENTITY ex "http://example.org/">]>
<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:e="http://example.org/" xml:base="http://example.org/doc">
  <e:T rdf:about="&ex;s" e:attr="v" xml:lang="EN">
    <e:p>text &amp; more</e:p>
    <e:n rdf:datatype="http://www.w3.org/2001/XMLSchema#integer">7</e:n>
    <e:o rdf:resource="#frag"/>
    <e:b rdf:nodeID="b1"/>
    <e:r rdf:parseType="Resource"><e:p>x</e:p></e:r>
    <e:c rdf:parseType="Collection"><rdf:Description rdf:about="a"/><e:T/></e:c>
  </e:T>
  <rdf:Seq rdf:ID="seq"><rdf:li>one</rdf:li><rdf:li>two</rdf:li></rdf:Seq>
</rdf:RDF>
"##,
    ),
    (
        RdfFormat::JsonLd,
        r#"{"@context": {"e": "http://example.org/", "n": {"@id": "e:n", "@type": "http://www.w3.org/2001/XMLSchema#date"}},
 "@graph": [
  {"@id": "e:s", "@type": "e:T", "e:p": ["a", 1, 2.5, true, {"@value": "b", "@language": "en"}], "n": "2020-01-01"},
  {"@id": "_:x", "e:l": {"@list": [1, {"e:q": {"@id": "_:x"}}]}},
  {"@id": "e:g", "@graph": [{"@id": "e:s", "e:p": {"@value": "r", "@language": "ar", "@direction": "rtl"}}]}
 ]}
"#,
    ),
];

/// All quads of `source`, or why it was refused.
pub(super) async fn read(
    format: RdfFormat,
    source: impl AsyncRead + Unpin,
) -> Result<Vec<Quad>, DocumentError> {
    let mut document = Document::open(format, source)?;
    let mut quads = Vec::new();
    while let Some(quad) = document.next().await? {
        quads.push(quad);
    }
    Ok(quads)
}

/// What the independent parser makes of `text`; `None` when it refuses it.
pub(super) fn reference(format: RdfFormat, text: &[u8]) -> Option<Vec<Quad>> {
    let format = match format {
        RdfFormat::NTriples => ReferenceFormat::NTriples,
        RdfFormat::NQuads => ReferenceFormat::NQuads,
        RdfFormat::Turtle => ReferenceFormat::Turtle,
        RdfFormat::TriG => ReferenceFormat::TriG,
        RdfFormat::RdfXml => ReferenceFormat::RdfXml,
        RdfFormat::JsonLd => ReferenceFormat::JsonLd {
            profile: JsonLdProfileSet::empty(),
        },
    };
    RdfParser::from_format(format)
        .for_slice(text)
        .collect::<Result<_, _>>()
        .ok()
}

/// `quads` with canonical blank nodes, in order.
pub(super) fn canonical(quads: &[Quad]) -> Vec<String> {
    let mut dataset: Dataset = quads.iter().map(Quad::as_ref).collect();
    dataset.canonicalize(CanonicalizationAlgorithm::Unstable);
    let mut lines: Vec<String> = dataset.iter().map(|quad| quad.to_string()).collect();
    lines.sort();
    lines
}
