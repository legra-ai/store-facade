use oxrdfio::{
    JsonLdProfileSet,
    RdfFormat,
    RdfParser,
    RdfSerializer,
};
use store_facade_model::{
    FacadeError,
    StoreDescription,
};

use super::negotiation::Accept;
use super::turtle;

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
    pub(super) fn render(self, description: &StoreDescription) -> Result<String, FacadeError> {
        let triples = turtle::render(description)?;
        match self {
            Self::Turtle => Ok(triples),
            Self::JsonLd => Self::json_ld(&triples),
        }
    }

    fn json_ld(triples: &str) -> Result<String, FacadeError> {
        let failed = || FacadeError::backend("the store description could not be written");
        let format = RdfFormat::JsonLd {
            profile: JsonLdProfileSet::empty(),
        };
        // bounded: one description of capped labels and capabilities.
        let mut serializer = RdfSerializer::from_format(format).for_writer(Vec::new());
        for quad in RdfParser::from_format(RdfFormat::NTriples).for_slice(triples.as_bytes()) {
            serializer
                .serialize_quad(&quad.map_err(|_| failed())?)
                .map_err(|_| failed())?;
        }
        let bytes = serializer.finish().map_err(|_| failed())?;
        String::from_utf8(bytes).map_err(|_| failed())
    }
}
