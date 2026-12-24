use std::collections::BTreeSet;

use oxigraph::model::{
    NamedOrBlankNode,
    Quad,
};
use tokio::io::AsyncReadExt;

use super::super::RdfFormat;
use super::samples::{
    SAMPLES,
    canonical,
    read,
    reference,
};

#[tokio::test]
async fn every_format_reads_as_the_independent_parser_does() {
    for (format, text) in SAMPLES {
        let expected = reference(format, text.as_bytes())
            .unwrap_or_else(|| panic!("{format:?}: the reference refuses the sample"));
        let quads = read(format, text.as_bytes())
            .await
            .unwrap_or_else(|error| panic!("{format:?}: {error}"));
        assert_eq!(canonical(&quads), canonical(&expected), "{format:?}");
    }
}

/// Delivering a document in two reads, divided anywhere, changes nothing.
#[tokio::test]
async fn a_division_at_any_byte_changes_nothing() {
    for (format, text) in SAMPLES {
        let bytes = text.as_bytes();
        let whole = canonical(&read(format, bytes).await.expect("valid"));
        for cut in 0..=bytes.len() {
            let (head, tail) = bytes.split_at(cut);
            let divided = read(format, head.chain(tail))
                .await
                .unwrap_or_else(|error| panic!("{format:?} divided at {cut}: {error}"));
            assert_eq!(canonical(&divided), whole, "{format:?} divided at {cut}");
        }
    }
}

/// A document that ends anywhere is accepted or refused as the independent
/// parser judges it, and a refusal says where, within the document.
#[tokio::test]
async fn a_document_cut_at_any_byte_is_judged_alike() {
    let mut differences = Vec::new();
    for (format, text) in SAMPLES {
        for cut in 0..text.len() {
            let head = &text.as_bytes()[..cut];
            // The reference takes RDF/XML that ends inside its root element for
            // a whole document. That is not well-formed XML.
            let expected = reference(format, head)
                .filter(|_| format != RdfFormat::RdfXml || text[..cut].contains("</rdf:RDF>"));
            match (read(format, head).await, expected) {
                (Ok(quads), Some(expected)) => assert_eq!(
                    canonical(&quads),
                    canonical(&expected),
                    "{format:?} cut at {cut}"
                ),
                (Err(error), None) => {
                    let message = error.to_string();
                    let position = message
                        .strip_prefix("invalid data at line ")
                        .unwrap_or_else(|| panic!("{format:?} cut at {cut}: {message}"));
                    let byte: usize = position
                        .split_once("byte ")
                        .and_then(|(_, rest)| rest.split_once(':'))
                        .and_then(|(byte, _)| byte.parse().ok())
                        .unwrap_or_else(|| panic!("{format:?} cut at {cut}: {message}"));
                    assert!(byte <= cut, "{format:?} cut at {cut}: {message}");
                }
                (ours, theirs) => differences.push(format!(
                    "{format:?} cut at {cut}: {:?}, reference accepts: {}",
                    ours.map(|quads| quads.len()),
                    theirs.is_some()
                )),
            }
        }
    }
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}

fn blank_subjects(quads: &[Quad]) -> BTreeSet<String> {
    quads
        .iter()
        .filter_map(|quad| match &quad.subject {
            NamedOrBlankNode::BlankNode(node) => Some(node.as_str().to_owned()),
            NamedOrBlankNode::NamedNode(_) => None,
        })
        .collect()
}

#[tokio::test]
async fn blank_nodes_are_separate_per_document_and_valid_labels() {
    for (format, text) in SAMPLES {
        let first = blank_subjects(&read(format, text.as_bytes()).await.expect("valid"));
        let second = blank_subjects(&read(format, text.as_bytes()).await.expect("valid"));
        assert!(!first.is_empty(), "{format:?}");
        assert_eq!(first.len(), second.len(), "{format:?}");
        assert!(first.is_disjoint(&second), "{format:?}");
        assert!(
            first
                .iter()
                .all(|label| label.starts_with(|first: char| first.is_ascii_alphabetic())),
            "{format:?}: {first:?}"
        );
    }
}

#[tokio::test]
async fn one_label_is_one_node_within_a_document() {
    let text = "_:a <urn:p> _:a .\n_:a <urn:q> _:b .\n";
    let quads = read(RdfFormat::NTriples, text.as_bytes())
        .await
        .expect("valid");
    assert_eq!(blank_subjects(&quads).len(), 1);
    assert_eq!(quads[0].subject, quads[1].subject);
    assert_ne!(
        quads[0].object, quads[1].object,
        "different labels are different nodes"
    );
}
