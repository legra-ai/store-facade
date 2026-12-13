use spargebra::algebra::{
    Expression,
    GraphPattern,
};
use spargebra::term::{
    GroundTerm,
    TermPattern,
    TriplePattern,
};
use spargebra::{
    Query,
    SparqlParser,
};
use store_facade_model::vocabulary::{
    NAMED_GRAPHS,
    RDF12_TERMS,
    SPARQL11_QUERY,
    SPARQL12_QUERY,
};
use store_facade_model::{
    FacadeError,
    QueryDataset,
    QueryLanguage,
    QueryRequest,
    QueryText,
    StoreIri,
};

/// What one query needs of a store, read from its syntax.
///
/// A query that uses RDF 1.2 triple terms is a SPARQL 1.2 query and needs
/// `sf:RDF12Terms`; `FROM NAMED` and `GRAPH` patterns need `sf:NamedGraphs`.
/// The caller's dataset adds its own requirement in [`QueryRequest`].
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(in crate::http) struct QueryFeatures {
    named_graphs: bool,
    triple_terms: bool,
}

impl QueryFeatures {
    /// Parses `text` and reads its features.
    pub(in crate::http) fn read(text: &QueryText) -> Result<Self, FacadeError> {
        let query = SparqlParser::new()
            .parse_query(text.as_str())
            .map_err(|error| FacadeError::invalid_query(error.to_string()))?;
        let mut features = Self::default();
        let (dataset, pattern) = match &query {
            Query::Select {
                dataset, pattern, ..
            }
            | Query::Describe {
                dataset, pattern, ..
            }
            | Query::Ask {
                dataset, pattern, ..
            } => (dataset, pattern),
            Query::Construct {
                template,
                dataset,
                pattern,
                ..
            } => {
                for triple in template {
                    features.triple(triple);
                }
                (dataset, pattern)
            }
        };
        if dataset.as_ref().is_some_and(|dataset| {
            dataset
                .named
                .as_ref()
                .is_some_and(|named| !named.is_empty())
        }) {
            features.named_graphs = true;
        }
        features.pattern(pattern);
        Ok(features)
    }

    /// The checked request for this query.
    pub(in crate::http) fn request(
        self,
        store: StoreIri,
        text: QueryText,
        dataset: QueryDataset,
    ) -> Result<QueryRequest, FacadeError> {
        let language = if self.triple_terms {
            SPARQL12_QUERY
        } else {
            SPARQL11_QUERY
        };
        let mut request = QueryRequest::new(store, QueryLanguage::try_from(language)?, text)
            .with_dataset(dataset);
        if self.triple_terms {
            request = request.requiring(RDF12_TERMS)?;
        }
        if self.named_graphs {
            request = request.requiring(NAMED_GRAPHS)?;
        }
        Ok(request)
    }

    fn pattern(&mut self, pattern: &GraphPattern) {
        match pattern {
            GraphPattern::Bgp { patterns } => {
                for triple in patterns {
                    self.triple(triple);
                }
            }
            GraphPattern::Path {
                subject, object, ..
            } => {
                self.term(subject);
                self.term(object);
            }
            GraphPattern::Join { left, right }
            | GraphPattern::Lateral { left, right }
            | GraphPattern::Union { left, right }
            | GraphPattern::Minus { left, right } => {
                self.pattern(left);
                self.pattern(right);
            }
            GraphPattern::LeftJoin {
                left,
                right,
                expression,
            } => {
                self.pattern(left);
                self.pattern(right);
                if let Some(expression) = expression {
                    self.expression(expression);
                }
            }
            GraphPattern::Filter { expr, inner } => {
                self.expression(expr);
                self.pattern(inner);
            }
            GraphPattern::Extend {
                inner, expression, ..
            } => {
                self.expression(expression);
                self.pattern(inner);
            }
            GraphPattern::Graph { inner, .. } => {
                self.named_graphs = true;
                self.pattern(inner);
            }
            GraphPattern::Values { bindings, .. } => {
                if bindings
                    .iter()
                    .flatten()
                    .any(|term| matches!(term, Some(GroundTerm::Triple(_))))
                {
                    self.triple_terms = true;
                }
            }
            GraphPattern::OrderBy { inner, .. }
            | GraphPattern::Project { inner, .. }
            | GraphPattern::Distinct { inner }
            | GraphPattern::Reduced { inner }
            | GraphPattern::Slice { inner, .. }
            | GraphPattern::Group { inner, .. }
            | GraphPattern::Service { inner, .. } => self.pattern(inner),
        }
    }

    /// Follows `EXISTS` patterns through the boolean connectives.
    fn expression(&mut self, expression: &Expression) {
        match expression {
            Expression::Exists(pattern) => self.pattern(pattern),
            Expression::Or(left, right) | Expression::And(left, right) => {
                self.expression(left);
                self.expression(right);
            }
            Expression::Not(inner) => self.expression(inner),
            _ => {}
        }
    }

    fn triple(&mut self, triple: &TriplePattern) {
        self.term(&triple.subject);
        self.term(&triple.object);
    }

    fn term(&mut self, term: &TermPattern) {
        if matches!(term, TermPattern::Triple(_)) {
            self.triple_terms = true;
        }
    }
}
