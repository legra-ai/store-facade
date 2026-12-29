use super::super::RdfFormat;
use super::super::limits::DocumentLimits;
use super::samples::read;

async fn refusal(format: RdfFormat, text: &str) -> String {
    match read(format, text.as_bytes()).await {
        Ok(quads) => panic!("{format:?} accepted {} quads", quads.len()),
        Err(error) => error.to_string(),
    }
}

#[tokio::test]
async fn a_refusal_names_the_line_and_byte() {
    for (format, text, position) in [
        (
            RdfFormat::NTriples,
            "<urn:s> <urn:p> 1 .\n",
            "line 1, byte 0:",
        ),
        (
            RdfFormat::NQuads,
            "<urn:s> <urn:p> <urn:o> .\nnonsense\n",
            "line 2, byte 26:",
        ),
        (
            RdfFormat::Turtle,
            "<urn:s> <urn:p> <urn:o> .\n<urn:s> ; .\n",
            "line 2, byte 34:",
        ),
        (RdfFormat::JsonLd, "[\n{]", "line 2, byte 3:"),
    ] {
        let message = refusal(format, text).await;
        assert!(
            message.starts_with(&format!("invalid data at {position}")),
            "{format:?}: {message}"
        );
    }
    let xml = refusal(RdfFormat::RdfXml, "<a>\n<b></a>").await;
    assert!(xml.starts_with("invalid data at line "), "{xml}");
}

#[tokio::test]
async fn remote_contexts_and_external_entities_are_refused() {
    let json = r#"{"@context": "https://example.org/context.jsonld", "name": "x"}"#;
    let message = refusal(RdfFormat::JsonLd, json).await;
    assert!(
        message.contains("remote context loading is disabled"),
        "{message}"
    );

    let xml = r#"<!DOCTYPE r [<!ENTITY x SYSTEM "file:///etc/passwd">]>
<r:RDF xmlns:r="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:e="urn:e:"><r:Description><e:p>&x;</e:p></r:Description></r:RDF>"#;
    let message = refusal(RdfFormat::RdfXml, xml).await;
    assert!(
        message.contains("nothing external is ever fetched"),
        "{message}"
    );
}

#[tokio::test]
async fn a_relative_iri_without_a_base_is_refused() {
    for (format, text) in [
        (RdfFormat::Turtle, "<s> <urn:p> <urn:o> ."),
        (RdfFormat::NTriples, "<s> <urn:p> <urn:o> ."),
    ] {
        refusal(format, text).await;
    }
}

#[tokio::test]
async fn hostile_nesting_and_tokens_meet_a_limit() {
    let depth = DocumentLimits::TRIPLE_TERM_DEPTH + 1;
    let nested = format!(
        "<urn:s> <urn:p> {}<urn:o>{} .",
        "<<( <urn:s> <urn:p> ".repeat(depth),
        " )>>".repeat(depth)
    );
    for format in [RdfFormat::NTriples, RdfFormat::Turtle] {
        refusal(format, &nested).await;
    }
    refusal(
        RdfFormat::Turtle,
        &format!("<urn:s> <urn:p> {}", "[ <urn:p> ".repeat(20_000)),
    )
    .await;
    refusal(RdfFormat::JsonLd, &"[".repeat(100_000)).await;
    let xml = format!(
        r#"<r:RDF xmlns:r="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:e="urn:e:">{}"#,
        "<r:Description><e:p>".repeat(1_000)
    );
    refusal(RdfFormat::RdfXml, &xml).await;

    let token = "x".repeat(DocumentLimits::TOKEN_BYTES.get() + 1);
    for format in [RdfFormat::NTriples, RdfFormat::Turtle] {
        refusal(format, &format!("<urn:s> <urn:p> \"{token}\" .")).await;
    }
}
