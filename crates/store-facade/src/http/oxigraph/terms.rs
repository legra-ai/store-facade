use sparql_results::{
    BaseDirection,
    ResultRow,
    ResultValue,
};
use store_facade_oxigraph::QuerySolution;
use store_facade_oxigraph::model::vocab::{
    rdf,
    xsd,
};
use store_facade_oxigraph::model::{
    BaseDirection as RdfDirection,
    Literal,
    Term,
};

/// One solution as a `sparql-results` row.
pub(super) struct SolutionRow;

impl SolutionRow {
    pub(super) fn of(solution: &QuerySolution) -> ResultRow {
        ResultRow {
            // bounded: one binding per projected variable.
            bindings: solution
                .iter()
                .map(|(variable, term)| (variable.as_str().to_owned(), Self::value(term)))
                .collect(),
        }
    }

    fn value(term: &Term) -> ResultValue {
        match term {
            Term::NamedNode(node) => ResultValue::Uri(node.as_str().to_owned()),
            Term::BlankNode(node) => ResultValue::BNode(node.as_str().to_owned()),
            Term::Literal(literal) => Self::literal(literal),
            Term::Triple(triple) => ResultValue::Triple {
                subject: Box::new(Self::value(&triple.subject.clone().into())),
                predicate: Box::new(ResultValue::Uri(triple.predicate.as_str().to_owned())),
                object: Box::new(Self::value(&triple.object)),
            },
        }
    }

    fn literal(literal: &Literal) -> ResultValue {
        let datatype = literal.datatype();
        let plain = datatype == xsd::STRING
            || datatype == rdf::LANG_STRING
            || datatype == rdf::DIR_LANG_STRING;
        ResultValue::Literal {
            value: literal.value().to_owned(),
            lang: literal.language().map(str::to_owned),
            datatype: (!plain).then(|| datatype.as_str().to_owned()),
            dir: literal.direction().map(|direction| match direction {
                RdfDirection::Ltr => BaseDirection::Ltr,
                RdfDirection::Rtl => BaseDirection::Rtl,
            }),
        }
    }
}
