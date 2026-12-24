use futures_core::Stream;
use futures_util::StreamExt;
use rdf_line_codec::LineWriter;
use rdf_turtle_codec::{
    RdfVersion,
    TurtleWriter,
};
use sparql_results::bounded::{
    SparqlResult,
    write_srj,
    write_srx,
};
use sparql_results::{
    CsvWriter,
    ResultHead,
    SrjWriter,
    SrxWriter,
    TsvWriter,
};
use store_facade_model::FacadeError;
use store_facade_oxigraph::ResultItem;
use store_facade_oxigraph::model::Variable;
use tokio_util::sync::CancellationToken;

use super::super::body::{
    ChunkWriter,
    FrameSender,
};
use super::super::graph_triple::{
    GraphTriple,
    STATEMENT_BYTES,
    TRIPLE_TERM_DEPTH,
    UnwritableTerm,
};
use super::super::problem_code::ProblemCode;
use super::super::result_format::{
    GraphFormat,
    ResultFormat,
    SolutionsFormat,
};
use super::terms::SolutionRow;

/// Why encoding stopped before the end of the result.
enum Stop {
    /// The client went away; nobody is left to tell.
    Gone,
    /// The store failed, or its result could not be written.
    Failed(ProblemCode),
}

impl From<FacadeError> for Stop {
    fn from(error: FacadeError) -> Self {
        Self::Failed(error.code().into())
    }
}

impl From<sparql_results::SparqlResultsError> for Stop {
    fn from(_: sparql_results::SparqlResultsError) -> Self {
        Self::Failed(ProblemCode::MALFORMED_RESULT)
    }
}

impl From<rdf_line_codec::WriteError> for Stop {
    fn from(_: rdf_line_codec::WriteError) -> Self {
        Self::Failed(ProblemCode::MALFORMED_RESULT)
    }
}

impl From<rdf_turtle_codec::WriteError> for Stop {
    fn from(_: rdf_turtle_codec::WriteError) -> Self {
        Self::Failed(ProblemCode::MALFORMED_RESULT)
    }
}

impl From<UnwritableTerm> for Stop {
    fn from(_: UnwritableTerm) -> Self {
        Self::Failed(ProblemCode::MALFORMED_RESULT)
    }
}

/// Writes one result, whose opening item has been read, into a response
/// body. Each write waits for room in the body's bounded channel, so the
/// store is read no faster than the client reads.
pub(in super::super) struct ResultEncoder<St> {
    opening: ResultItem,
    stream: St,
    format: ResultFormat,
    cancellation: CancellationToken,
}

impl<St> ResultEncoder<St>
where
    St: Stream<Item = Result<ResultItem, FacadeError>> + Unpin + Send,
{
    pub(in super::super) const fn new(
        opening: ResultItem,
        stream: St,
        format: ResultFormat,
        cancellation: CancellationToken,
    ) -> Self {
        Self {
            opening,
            stream,
            format,
            cancellation,
        }
    }

    /// Encodes to the end of the result, ending the body with a
    /// `Sparql-Error` trailer on failure. A client that goes away cancels
    /// the query at once, even while the store is computing.
    pub(in super::super) async fn run(self, sender: FrameSender) {
        let Self {
            opening,
            mut stream,
            format,
            cancellation,
        } = self;
        let writer = sender.writer();
        let outcome = tokio::select! {
            biased;
            () = sender.closed() => Err(Stop::Gone),
            outcome = Self::encode(opening, &mut stream, format, writer) => outcome,
        };
        cancellation.cancel();
        drop(stream);
        if let Err(Stop::Failed(code)) = outcome {
            sender.fail(code).await;
        }
    }

    async fn encode(
        opening: ResultItem,
        stream: &mut St,
        format: ResultFormat,
        writer: ChunkWriter,
    ) -> Result<(), Stop> {
        match (opening, format) {
            (ResultItem::Variables(variables), ResultFormat::Solutions(format)) => {
                Self::solutions(&variables, stream, format, writer).await
            }
            (ResultItem::Boolean(answer), ResultFormat::Solutions(format)) => {
                Self::boolean(answer, format, writer).await
            }
            (ResultItem::Graph, ResultFormat::Graph(format)) => {
                Self::graph(stream, format, writer).await
            }
            _ => Err(Stop::Failed(ProblemCode::MALFORMED_RESULT)),
        }
    }

    async fn solutions(
        variables: &[Variable],
        stream: &mut St,
        format: SolutionsFormat,
        writer: ChunkWriter,
    ) -> Result<(), Stop> {
        // bounded: the projection of one query.
        let names = variables
            .iter()
            .map(|variable| variable.as_str().to_owned())
            .collect();
        let head =
            ResultHead::select(names).map_err(|_| Stop::Failed(ProblemCode::MALFORMED_RESULT))?;
        let mut rows = RowWriter::start(format, writer, &head).await?;
        while let Some(item) = stream.next().await {
            let ResultItem::Solution(solution) = item? else {
                return Err(Stop::Failed(ProblemCode::MALFORMED_RESULT));
            };
            rows.write(&SolutionRow::of(&solution)).await?;
        }
        rows.finish().await
    }

    async fn boolean(
        answer: bool,
        format: SolutionsFormat,
        writer: ChunkWriter,
    ) -> Result<(), Stop> {
        let result = SparqlResult::Ask {
            head: ResultHead::select(Vec::new())
                .map_err(|_| Stop::Failed(ProblemCode::MALFORMED_RESULT))?,
            result: answer,
        };
        match format {
            SolutionsFormat::Json => write_srj(writer, &result).await.map(drop)?,
            SolutionsFormat::Xml => write_srx(writer, &result).await.map(drop)?,
            SolutionsFormat::Csv | SolutionsFormat::Tsv => {
                return Err(Stop::Failed(ProblemCode::MALFORMED_RESULT));
            }
        }
        Ok(())
    }

    async fn graph(stream: &mut St, format: GraphFormat, writer: ChunkWriter) -> Result<(), Stop> {
        let mut triples = TripleWriter::start(format, writer);
        while let Some(item) = stream.next().await {
            let ResultItem::Triple(triple) = item? else {
                return Err(Stop::Failed(ProblemCode::MALFORMED_RESULT));
            };
            triples.write(&GraphTriple::try_new(&triple)?).await?;
        }
        triples.finish().await
    }
}

/// The streaming writer of one graph format.
enum TripleWriter {
    NTriples(Box<LineWriter<ChunkWriter>>),
    Turtle(Box<TurtleWriter<ChunkWriter>>),
}

impl TripleWriter {
    fn start(format: GraphFormat, writer: ChunkWriter) -> Self {
        match format {
            GraphFormat::NTriples => Self::NTriples(Box::new(LineWriter::with_encoder(
                writer,
                GraphTriple::line_encoder(),
            ))),
            GraphFormat::Turtle => Self::Turtle(Box::new(
                TurtleWriter::new(
                    writer,
                    GraphTriple::scope(),
                    RdfVersion::V12,
                    STATEMENT_BYTES,
                )
                .with_triple_nesting_limit(TRIPLE_TERM_DEPTH)
                .without_version_announcement()
                .preserving_blank_node_labels(),
            )),
        }
    }

    async fn write(&mut self, triple: &GraphTriple<'_>) -> Result<(), Stop> {
        match self {
            Self::NTriples(writer) => {
                writer.stage_ntriple(triple.line_view()?)?;
                writer.write_staged().await?;
            }
            Self::Turtle(writer) => writer.write_triple(triple.turtle_view()?).await?,
        }
        Ok(())
    }

    async fn finish(self) -> Result<(), Stop> {
        match self {
            Self::NTriples(mut writer) => writer.flush().await?,
            Self::Turtle(writer) => writer.finish().await.map(drop)?,
        }
        Ok(())
    }
}

/// The streaming writer of one tabular format.
enum RowWriter {
    Json(SrjWriter<ChunkWriter>),
    Xml(SrxWriter<ChunkWriter>),
    Csv(CsvWriter<ChunkWriter>),
    Tsv(TsvWriter<ChunkWriter>),
}

impl RowWriter {
    async fn start(
        format: SolutionsFormat,
        writer: ChunkWriter,
        head: &ResultHead,
    ) -> Result<Self, Stop> {
        Ok(match format {
            SolutionsFormat::Json => Self::Json(SrjWriter::start_select(writer, head).await?),
            SolutionsFormat::Xml => Self::Xml(SrxWriter::start_select(writer, head).await?),
            SolutionsFormat::Csv => Self::Csv(CsvWriter::start_select(writer, head).await?),
            SolutionsFormat::Tsv => Self::Tsv(TsvWriter::start_select(writer, head).await?),
        })
    }

    async fn write(&mut self, row: &sparql_results::ResultRow) -> Result<(), Stop> {
        match self {
            Self::Json(writer) => writer.write_row(row).await?,
            Self::Xml(writer) => writer.write_row(row).await?,
            Self::Csv(writer) => writer.write_row(row).await?,
            Self::Tsv(writer) => writer.write_row(row).await?,
        }
        Ok(())
    }

    async fn finish(self) -> Result<(), Stop> {
        match self {
            Self::Json(writer) => writer.finish().await.map(drop)?,
            Self::Xml(writer) => writer.finish().await.map(drop)?,
            Self::Csv(writer) => writer.finish().await.map(drop)?,
            Self::Tsv(writer) => writer.finish().await.map(drop)?,
        }
        Ok(())
    }
}
