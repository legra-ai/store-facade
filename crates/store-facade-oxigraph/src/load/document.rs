use iri_rfc3987::Iri;
use oxigraph::model::{
    GraphName,
    Quad,
};
use rdf_jsonld_codec::{
    JsonLdReader,
    RdfDirection,
    ReadOptions,
};
use rdf_line_codec::{
    LineReader,
    LineSyntax,
    RdfVersion as LineVersion,
};
use rdf_structural_model::DatasetItem;
use rdf_turtle_codec::{
    RdfVersion as TurtleVersion,
    Syntax,
    TurtleReader,
};
use rdf_xml_codec::{
    Config as RdfXmlConfig,
    RdfXmlReader,
};
use tokio::io::AsyncRead;

use super::RdfFormat;
use super::error::DocumentError;
use super::limits::DocumentLimits;
use super::quads::DocumentQuads;

/// The blank-node scope of the codecs. [`DocumentQuads`] keeps the nodes of
/// different documents apart.
const SCOPE: &str = "urn:store-facade:document";

/// One RDF document, read one quad at a time from its source.
pub(super) struct Document<R: AsyncRead + Unpin> {
    reader: Reader<R>,
    quads: DocumentQuads,
}

enum Reader<R: AsyncRead + Unpin> {
    NTriples(Box<LineReader<R>>),
    NQuads(Box<LineReader<R>>),
    Turtle(Box<TurtleReader<R>>),
    RdfXml(Box<RdfXmlReader<R>>),
    JsonLd(Box<JsonLdReader<R>>),
}

impl<R: AsyncRead + Unpin> Document<R> {
    pub(super) fn open(format: RdfFormat, source: R) -> Result<Self, DocumentError> {
        let reader = match format {
            RdfFormat::NTriples => Reader::NTriples(Box::new(Self::lines(source))),
            RdfFormat::NQuads => Reader::NQuads(Box::new(Self::lines(source))),
            RdfFormat::Turtle => Reader::Turtle(Box::new(Self::turtle(source, Syntax::Turtle))),
            RdfFormat::TriG => Reader::Turtle(Box::new(Self::turtle(source, Syntax::TriG))),
            RdfFormat::RdfXml => Reader::RdfXml(Box::new(Self::rdf_xml(source))),
            RdfFormat::JsonLd => Reader::JsonLd(Box::new(Self::json_ld(source)?)),
        };
        Ok(Self {
            reader,
            quads: DocumentQuads::new(),
        })
    }

    fn lines(source: R) -> LineReader<R> {
        let syntax = LineSyntax::new(
            Iri::known(SCOPE),
            LineVersion::V12,
            DocumentLimits::TRIPLE_TERM_DEPTH,
        );
        LineReader::new(source, DocumentLimits::TOKEN_BYTES, syntax)
            .with_memory_budget(DocumentLimits::READ_AHEAD)
            .expect("the read-ahead is above the smallest budget")
    }

    fn turtle(source: R, syntax: Syntax) -> TurtleReader<R> {
        TurtleReader::new(
            source,
            syntax,
            TurtleVersion::V12,
            Iri::known(SCOPE),
            DocumentLimits::turtle(),
        )
        .with_memory_budget(DocumentLimits::READ_AHEAD)
        .expect("the read-ahead is above the smallest budget")
    }

    fn rdf_xml(source: R) -> RdfXmlReader<R> {
        let config = RdfXmlConfig::without_base(Iri::known(SCOPE), core::num::NonZeroUsize::MAX)
            .with_state_limits(DocumentLimits::TOKEN_BYTES, DocumentLimits::TOKEN_BYTES)
            .with_max_depth(DocumentLimits::XML_DEPTH)
            .with_max_id_bytes(DocumentLimits::XML_ID_BYTES)
            .with_memory_budget(DocumentLimits::READ_AHEAD)
            .expect("the read-ahead is above the smallest budget");
        RdfXmlReader::new(source, config)
    }

    /// The reader has no document loader, so it refuses remote contexts.
    fn json_ld(source: R) -> Result<JsonLdReader<R>, DocumentError> {
        let mut options = ReadOptions::new(Iri::known(SCOPE));
        options.rdf_direction = Some(RdfDirection::DirLangString);
        options.limits = DocumentLimits::json_ld();
        JsonLdReader::new(source, options).map_err(|error| DocumentError::new(error, None))
    }

    /// The next quad, or `None` at the end of a valid document.
    pub(super) async fn next(&mut self) -> Result<Option<Quad>, DocumentError> {
        let quads = &self.quads;
        match &mut self.reader {
            Reader::NTriples(reader) => match reader.next_ntriple().await {
                Ok(triple) => Ok(triple.map(|triple| Self::in_default_graph(quads, &triple))),
                Err(error) => Err(DocumentError::new(error, reader.error_position())),
            },
            Reader::NQuads(reader) => match reader.next_nquad().await {
                Ok(quad) => Ok(quad.map(|quad| quads.quad(&quad))),
                Err(error) => Err(DocumentError::new(error, reader.error_position())),
            },
            Reader::Turtle(reader) => loop {
                match reader.lend_item().await {
                    // A store has no graphs without quads.
                    Ok(Some(item)) if item.is_graph() => {}
                    Ok(item) => {
                        break Ok(item.and_then(|item| match item.item() {
                            DatasetItem::Quad(quad) => Some(quads.quad(&quad)),
                            DatasetItem::Graph(_) => None,
                        }));
                    }
                    Err(error) => {
                        break Err(DocumentError::new(error, reader.error_position()));
                    }
                }
            },
            Reader::RdfXml(reader) => match reader.lend_triple().await {
                Ok(triple) => {
                    Ok(triple.map(|triple| Self::in_default_graph(quads, &triple.triple())))
                }
                Err(error) => Err(DocumentError::new(error, reader.error_position())),
            },
            Reader::JsonLd(reader) => match reader.lend_quad().await {
                Ok(quad) => Ok(quad.map(|quad| quads.quad(&quad.quad()))),
                Err(error) => Err(DocumentError::new(error, reader.error_position())),
            },
        }
    }

    fn in_default_graph(
        quads: &DocumentQuads,
        triple: &rdf_structural_model::Triple<&str>,
    ) -> Quad {
        quads.triple(triple).in_graph(GraphName::DefaultGraph)
    }
}
