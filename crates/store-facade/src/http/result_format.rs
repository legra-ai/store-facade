use super::negotiation::Accept;

/// A serialization of SPARQL solutions or of an `ASK` answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SolutionsFormat {
    /// SPARQL 1.1 Query Results JSON.
    Json,
    /// SPARQL Query Results XML.
    Xml,
    /// SPARQL 1.1 Query Results CSV.
    Csv,
    /// SPARQL 1.1 Query Results TSV.
    Tsv,
}

impl SolutionsFormat {
    /// The formats a `SELECT` result is offered in, preferred first.
    const SELECT: [(&str, Self); 4] = [
        ("application/sparql-results+json", Self::Json),
        ("application/sparql-results+xml", Self::Xml),
        ("text/csv", Self::Csv),
        ("text/tab-separated-values", Self::Tsv),
    ];
    /// CSV and TSV define no `ASK` result.
    const ASK: [(&str, Self); 2] = [
        ("application/sparql-results+json", Self::Json),
        ("application/sparql-results+xml", Self::Xml),
    ];

    /// The client's preferred format for a `SELECT` result.
    pub(super) fn for_select(accept: &Accept) -> Option<Self> {
        accept.choose(&Self::SELECT)
    }

    /// The client's preferred format for an `ASK` answer.
    pub(super) fn for_ask(accept: &Accept) -> Option<Self> {
        accept.choose(&Self::ASK)
    }

    /// The response's `Content-Type`.
    pub(super) const fn content_type(self) -> &'static str {
        match self {
            Self::Json => "application/sparql-results+json",
            Self::Xml => "application/sparql-results+xml",
            Self::Csv => "text/csv; charset=utf-8",
            Self::Tsv => "text/tab-separated-values; charset=utf-8",
        }
    }
}

/// A serialization of a `CONSTRUCT` or `DESCRIBE` result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum GraphFormat {
    /// N-Triples.
    NTriples,
    /// Turtle.
    Turtle,
}

impl GraphFormat {
    const OFFERS: [(&str, Self); 2] = [
        ("application/n-triples", Self::NTriples),
        ("text/turtle", Self::Turtle),
    ];

    /// The client's preferred graph format.
    pub(super) fn negotiate(accept: &Accept) -> Option<Self> {
        accept.choose(&Self::OFFERS)
    }

    /// The response's `Content-Type`.
    pub(super) const fn content_type(self) -> &'static str {
        match self {
            Self::NTriples => "application/n-triples",
            Self::Turtle => "text/turtle; charset=utf-8",
        }
    }
}

/// The negotiated representation of one query result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ResultFormat {
    /// Solutions or a boolean.
    Solutions(SolutionsFormat),
    /// Triples.
    Graph(GraphFormat),
}

impl ResultFormat {
    /// The response's `Content-Type`.
    pub(super) const fn content_type(self) -> &'static str {
        match self {
            Self::Solutions(format) => format.content_type(),
            Self::Graph(format) => format.content_type(),
        }
    }
}
