use axum::body::{
    Body,
    to_bytes,
};
use axum::http::{
    HeaderMap,
    Method,
    StatusCode,
    Uri,
    header,
};
use iri_rfc3987::Iri;
use percent_encoding::percent_decode_str;
use store_facade_model::{
    QueryDataset,
    QueryText,
    StoreIri,
};

use super::problem::Problem;
use super::problem_code::ProblemCode;

const MAX_QUERY_BYTES: usize = 1024 * 1024;

/// The SPARQL 1.1 Protocol parameters of one query request, plus the
/// facade's `store` selector.
#[derive(Default)]
pub(super) struct QueryParameters {
    query: Option<String>,
    /// The `default-graph-uri` and `named-graph-uri` graphs.
    pub(super) dataset: QueryDataset,
    /// The `store` parameter: a Store IRI.
    pub(super) store: Option<StoreIri>,
}

impl QueryParameters {
    pub(super) async fn read(
        method: &Method,
        uri: &Uri,
        headers: &HeaderMap,
        body: Body,
    ) -> Result<(QueryText, Self), Problem> {
        let mut parameters = Self::default();
        if let Some(query) = uri.query() {
            parameters.form(query.as_bytes(), *method == Method::GET)?;
        }

        match *method {
            Method::GET => {}
            Method::POST => {
                let content_type = headers
                    .get(header::CONTENT_TYPE)
                    .and_then(|value| value.to_str().ok())
                    .and_then(|value| value.parse::<mime::Mime>().ok())
                    .ok_or_else(unsupported_query_content_type)?;
                if content_type
                    .get_param(mime::CHARSET)
                    .is_some_and(|value| value != mime::UTF_8)
                {
                    return Err(unsupported_query_content_type());
                }
                let bytes = to_bytes(body, MAX_QUERY_BYTES)
                    .await
                    .map_err(|_| too_large())?;
                match content_type.essence_str() {
                    "application/sparql-query" => {
                        parameters.query = Some(
                            std::str::from_utf8(&bytes)
                                .map_err(|_| Problem::invalid_query_parameters())?
                                .to_owned(),
                        );
                    }
                    "application/x-www-form-urlencoded" => parameters.form(&bytes, true)?,
                    _ => return Err(unsupported_query_content_type()),
                }
            }
            _ => {
                return Err(Problem::new(
                    StatusCode::METHOD_NOT_ALLOWED,
                    ProblemCode::UNSUPPORTED_QUERY_METHOD,
                ));
            }
        }

        let text = parameters.query.take().ok_or(Problem::new(
            StatusCode::BAD_REQUEST,
            ProblemCode::MISSING_QUERY,
        ))?;
        Ok((QueryText::try_new(text).map_err(Problem::from)?, parameters))
    }

    fn form(&mut self, input: &[u8], allow_query: bool) -> Result<(), Problem> {
        if input.len() > MAX_QUERY_BYTES {
            return Err(too_large());
        }
        let encoded =
            std::str::from_utf8(input).map_err(|_| Problem::invalid_query_parameters())?;
        for field in encoded.split('&').filter(|field| !field.is_empty()) {
            let (name, value) = field.split_once('=').unwrap_or((field, ""));
            let name = decode_form_field(name)?;
            let value = decode_form_field(value)?;
            match name.as_str() {
                "query" if allow_query && self.query.is_none() => {
                    self.query = Some(value);
                }
                "default-graph-uri" | "named-graph-uri" => {
                    let graph =
                        Iri::parse_owned(value).map_err(|_| Problem::invalid_query_parameters())?;
                    let dataset = core::mem::take(&mut self.dataset);
                    self.dataset = if name == "default-graph-uri" {
                        dataset.with_default_graph(graph)
                    } else {
                        dataset.with_named_graph(graph)
                    }
                    .map_err(|_| Problem::invalid_query_parameters())?;
                }
                "store" if self.store.is_none() => {
                    self.store =
                        Some(StoreIri::try_new(value).map_err(|_| Problem::invalid_selector())?);
                }
                "store" => return Err(Problem::invalid_selector()),
                _ => return Err(Problem::invalid_query_parameters()),
            }
        }
        Ok(())
    }
}

// The caller has checked the total encoded request size. Decode UTF-8
// without substitution so the backend receives the exact query text.
fn decode_form_field(field: &str) -> Result<String, Problem> {
    let bytes = field.as_bytes();
    for (offset, byte) in bytes.iter().enumerate() {
        if *byte == b'%'
            && !bytes
                .get(offset + 1..offset + 3)
                .is_some_and(|digits| digits.iter().all(u8::is_ascii_hexdigit))
        {
            return Err(Problem::invalid_query_parameters());
        }
    }
    let spaces = field.replace('+', " ");
    percent_decode_str(&spaces)
        .decode_utf8()
        .map(std::borrow::Cow::into_owned)
        .map_err(|_| Problem::invalid_query_parameters())
}

const fn too_large() -> Problem {
    Problem::new(StatusCode::PAYLOAD_TOO_LARGE, ProblemCode::QUERY_TOO_LARGE)
}

const fn unsupported_query_content_type() -> Problem {
    Problem::new(
        StatusCode::UNSUPPORTED_MEDIA_TYPE,
        ProblemCode::UNSUPPORTED_QUERY_CONTENT_TYPE,
    )
}
