use core::num::NonZeroUsize;

use iri_rfc3987::Iri;
use rdf_jsonld_codec::{
    JsonLdWriter,
    WriteOptions,
};
use rdf_line_codec::{
    LineEncoder,
    RdfVersion,
};
use rdf_structural_model::{
    GraphName,
    Quad,
};
use store_facade_model::{
    FacadeError,
    StoreDescription,
};

use super::negotiation::Accept;

/// A representation of a store description.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum DescriptionFormat {
    /// Turtle, written as N-Triples lines.
    Turtle,
    /// JSON-LD 1.1, expanded.
    JsonLd,
}

impl DescriptionFormat {
    const OFFERS: [(&str, Self); 3] = [
        ("text/turtle", Self::Turtle),
        ("application/ld+json", Self::JsonLd),
        ("application/n-triples", Self::Turtle),
    ];

    pub(super) fn negotiate(accept: &Accept) -> Option<Self> {
        accept.choose(&Self::OFFERS)
    }

    pub(super) const fn content_type(self) -> &'static str {
        match self {
            Self::Turtle => "text/turtle; charset=utf-8",
            Self::JsonLd => "application/ld+json",
        }
    }

    /// Writes `description`, which is small by construction.
    pub(super) async fn render(
        self,
        description: &StoreDescription,
    ) -> Result<Vec<u8>, FacadeError> {
        match self {
            Self::Turtle => Self::lines(description),
            Self::JsonLd => Self::json_ld(description).await,
        }
    }

    fn lines(description: &StoreDescription) -> Result<Vec<u8>, FacadeError> {
        let encoder = LineEncoder::new(RdfVersion::V12, NonZeroUsize::MAX, 0);
        // bounded: one description of capped labels and capabilities.
        let mut lines = Vec::new();
        for triple in description.triples() {
            encoder
                .encode_ntriple(&triple, &mut lines)
                .map_err(|_| Self::failed())?;
        }
        Ok(lines)
    }

    async fn json_ld(description: &StoreDescription) -> Result<Vec<u8>, FacadeError> {
        let options = WriteOptions {
            // A description has no blank nodes to scope.
            scope: Iri::known("urn:store-facade:description"),
            max_item_bytes: usize::MAX,
            use_rdf_type: true,
            use_native_types: false,
            rdf_direction: None,
        };
        // bounded: one description of capped labels and capabilities.
        let mut writer = JsonLdWriter::new(Vec::new(), options).grouping_subjects();
        for triple in description.triples() {
            let quad = Quad::new(triple, GraphName::Default);
            writer.write_quad(&quad).await.map_err(|_| Self::failed())?;
        }
        writer.finish().await.map_err(|_| Self::failed())
    }

    fn failed() -> FacadeError {
        FacadeError::backend("the store description could not be written")
    }
}
