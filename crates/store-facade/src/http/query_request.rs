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
use store_facade_model::QueryText;

use super::problem::Problem;

const MAX_QUERY_BYTES: usize = 1024 * 1024;
const MAX_DATASET_GRAPHS: usize = 256;

#[derive(Default)]
pub(super) struct QueryParameters {
    query: Option<String>,
    // bounded: at most MAX_DATASET_GRAPHS in total, read from capped input.
    pub(super) default_graphs: Vec<Iri<String>>,
    pub(super) named_graphs: Vec<Iri<String>>,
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
                    .map_err(|_| Problem::new(StatusCode::PAYLOAD_TOO_LARGE, "query-too-large"))?;
                match content_type.essence_str() {
                    "application/sparql-query" => {
                        parameters.query = Some(
                            std::str::from_utf8(&bytes)
                                .map_err(|_| invalid_query_parameters())?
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
                    "unsupported-query-method",
                ));
            }
        }

        let text = parameters
            .query
            .take()
            .ok_or(Problem::new(StatusCode::BAD_REQUEST, "missing-query"))?;
        Ok((QueryText::try_new(text).map_err(Problem::from)?, parameters))
    }

    fn form(&mut self, input: &[u8], allow_query: bool) -> Result<(), Problem> {
        if input.len() > MAX_QUERY_BYTES {
            return Err(Problem::new(
                StatusCode::PAYLOAD_TOO_LARGE,
                "query-too-large",
            ));
        }
        let encoded = std::str::from_utf8(input).map_err(|_| invalid_query_parameters())?;
        for field in encoded.split('&').filter(|field| !field.is_empty()) {
            let (name, value) = field.split_once('=').unwrap_or((field, ""));
            let name = decode_form_field(name)?;
            let value = decode_form_field(value)?;
            match name.as_str() {
                "query" if allow_query && self.query.is_none() => {
                    self.query = Some(value);
                }
                "default-graph-uri" | "named-graph-uri" => {
                    if self.default_graphs.len() + self.named_graphs.len() == MAX_DATASET_GRAPHS {
                        return Err(invalid_query_parameters());
                    }
                    let graph = Iri::parse_owned(value).map_err(|_| invalid_query_parameters())?;
                    if name == "default-graph-uri" {
                        self.default_graphs.push(graph);
                    } else {
                        self.named_graphs.push(graph);
                    }
                }
                _ => return Err(invalid_query_parameters()),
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
            return Err(invalid_query_parameters());
        }
    }
    let spaces = field.replace('+', " ");
    percent_decode_str(&spaces)
        .decode_utf8()
        .map(std::borrow::Cow::into_owned)
        .map_err(|_| invalid_query_parameters())
}

fn invalid_query_parameters() -> Problem {
    Problem::new(StatusCode::BAD_REQUEST, "invalid-query-parameters")
}

fn unsupported_query_content_type() -> Problem {
    Problem::new(
        StatusCode::UNSUPPORTED_MEDIA_TYPE,
        "unsupported-query-content-type",
    )
}
